//! WebUI 媒体求片管理与用户校验 HTTP API 模块。
//!
//! 本文件提供前端管理界面所需的查询、状态变更、用户注册校验以及批量元数据刮削接口。
//!
//! 提供的函数与路由：
//! - `configure(cfg)`: 注册 `/api/check_user/{telegram_id}`、`/api/media`、`/api/pending`、
//!   `/api/archived`、`/api/update-request` 与 `/api/batch-scrape` 路由。
//! - `check_user_registration(path)`: 查询指定 Telegram ID 是否已注册及是否为管理员。
//! - `get_media_list()`: 返回所有已刮削的媒体标题与海报列表。
//! - `get_pending_requests()`: 查询状态为「已提交」的求片列表并左连接媒体信息。
//! - `get_archived_requests()`: 查询状态为「已入库」的求片列表并连接媒体信息。
//! - `update_request(payload, data)`: 更新求片状态并通过 Telegram Bot 通知提交用户。
//! - `batch_scrape_media()`: 批量为尚未刮削的求片记录调用 TMDB/BGM 接口补全媒体信息。

use actix_web::{web, HttpResponse, Responder};
use chrono::Utc;
use diesel::prelude::*;
use nya_core::{
    clients::scraper,
    database,
    models::{media_request_status, Media, MediaRequest, TelegramUser},
    schema::{media, media_requests, telegram_users},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use teloxide::prelude::*;

use crate::state::WebhookData;

#[derive(Debug, Serialize, Deserialize)]
struct UpdateRequestPayload {
    request_id: i32,
    new_status: i32,
}

#[derive(Debug, Serialize)]
struct ApiResponse {
    success: bool,
    message: String,
}

#[derive(Serialize)]
struct UserCheckResponse {
    registered: bool,
    telegram_username: Option<String>,
    database_username: Option<String>,
    admin: Option<bool>,
}

#[derive(Serialize)]
struct MediaListResponse {
    id: i32,
    title: String,
    poster: Option<String>,
}

#[derive(Serialize)]
struct MediaRequestWithMedia {
    id: i32,
    source: String,
    media_id: String,
    status: i32,
    created_at: String,
    title: Option<String>,
    poster: Option<String>,
}

#[derive(Serialize)]
struct BatchScrapeResult {
    total_processed: usize,
    successful: usize,
    failed: usize,
    errors: Vec<String>,
}

/// 注册求片管理与用户校验 HTTP 路由
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::resource("/api/check_user/{telegram_id}").route(web::get().to(check_user_registration)),
    )
    .service(web::resource("/api/media").route(web::get().to(get_media_list)))
    .service(web::resource("/api/pending").route(web::get().to(get_pending_requests)))
    .service(web::resource("/api/archived").route(web::get().to(get_archived_requests)))
    .service(web::resource("/api/update-request").route(web::post().to(update_request)))
    .service(web::resource("/api/batch-scrape").route(web::post().to(batch_scrape_media)));
}

async fn update_request(
    payload: web::Json<UpdateRequestPayload>,
    data: web::Data<Arc<WebhookData>>,
) -> impl Responder {
    let mut conn = match database::establish_connection() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(ApiResponse {
                success: false,
                message: "数据库连接失败".to_string(),
            });
        }
    };

    let request = match media_requests::table
        .filter(media_requests::id.eq(payload.request_id))
        .first::<MediaRequest>(&mut conn)
    {
        Ok(request) => request,
        Err(_) => {
            return HttpResponse::BadRequest().json(ApiResponse {
                success: false,
                message: "请求不存在".to_string(),
            });
        }
    };

    if request.status != media_request_status::SUBMITTED {
        return HttpResponse::BadRequest().json(ApiResponse {
            success: false,
            message: "只能操作已提交状态的请求".to_string(),
        });
    }

    let update_result = diesel::update(
        media_requests::table.filter(media_requests::id.eq(payload.request_id)),
    )
    .set((
        media_requests::status.eq(payload.new_status),
        media_requests::updated_at.eq(Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()),
    ))
    .execute(&mut conn);

    if update_result.is_err() {
        return HttpResponse::InternalServerError().json(ApiResponse {
            success: false,
            message: "状态更新失败".to_string(),
        });
    }

    let status_text = match payload.new_status {
        media_request_status::ARCHIVED => "已入库",
        media_request_status::INVALID => "不符合规范",
        media_request_status::CANCELLED => "已取消",
        _ => "未知状态",
    };

    let notification_message = format!(
        "您的媒体请求状态已更新：\n\n📁 来源：{}\n🎬 媒体ID：{}\n📊 状态：{}\n\n{}",
        request.source,
        request.media_id,
        status_text,
        match payload.new_status {
            media_request_status::ARCHIVED =>
                "恭喜！您的请求已成功入库，现在可以在媒体库中找到相关内容。",
            media_request_status::INVALID =>
                "抱歉，您的请求不符合我们的规范要求，请检查后重新提交。",
            media_request_status::CANCELLED => "您的请求已被取消。如有疑问，请联系管理员。",
            _ => "",
        }
    );

    let chat_id = ChatId(request.request_user);
    if data
        .bot
        .send_message(chat_id, notification_message)
        .await
        .is_err()
    {
        log::warn!(
            "Failed to send notification to user {}",
            request.request_user
        );
    }

    HttpResponse::Ok().json(ApiResponse {
        success: true,
        message: format!("请求状态已更新为：{}", status_text),
    })
}

async fn get_pending_requests() -> impl Responder {
    let mut conn = match database::establish_connection() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "数据库连接失败"
            }));
        }
    };

    let pending_requests_result = media_requests::table
        .left_join(media::table.on(media::media_request_id.eq(media_requests::id)))
        .filter(media_requests::status.eq(media_request_status::SUBMITTED))
        .select((
            media_requests::id,
            media_requests::source,
            media_requests::media_id,
            media_requests::status,
            media_requests::created_at,
            media::title.nullable(),
            media::poster.nullable(),
        ))
        .load::<(i32, String, String, i32, String, Option<String>, Option<String>)>(&mut conn);

    match pending_requests_result {
        Ok(requests) => {
            let response: Vec<MediaRequestWithMedia> = requests
                .into_iter()
                .map(
                    |(id, source, media_id, status, created_at, title, poster)| {
                        MediaRequestWithMedia {
                            id,
                            source,
                            media_id,
                            status,
                            created_at,
                            title,
                            poster,
                        }
                    },
                )
                .collect();

            HttpResponse::Ok().json(response)
        }
        Err(_) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "数据库查询失败"
        })),
    }
}

async fn get_archived_requests() -> impl Responder {
    let mut conn = match database::establish_connection() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "数据库连接失败"
            }));
        }
    };

    let archived_requests_result = media_requests::table
        .inner_join(media::table.on(media::media_request_id.eq(media_requests::id)))
        .filter(media_requests::status.eq(media_request_status::ARCHIVED))
        .select((
            media_requests::id,
            media_requests::source,
            media_requests::media_id,
            media_requests::status,
            media_requests::created_at,
            media::title,
            media::poster.nullable(),
        ))
        .load::<(i32, String, String, i32, String, String, Option<String>)>(&mut conn);

    match archived_requests_result {
        Ok(requests) => {
            let response: Vec<MediaRequestWithMedia> = requests
                .into_iter()
                .map(
                    |(id, source, media_id, status, created_at, title, poster)| {
                        MediaRequestWithMedia {
                            id,
                            source,
                            media_id,
                            status,
                            created_at,
                            title: Some(title),
                            poster,
                        }
                    },
                )
                .collect();

            HttpResponse::Ok().json(response)
        }
        Err(_) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "数据库查询失败"
        })),
    }
}

async fn batch_scrape_media() -> impl Responder {
    let mut conn = match database::establish_connection() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "数据库连接失败"
            }));
        }
    };

    let unscraped_requests_result = media_requests::table
        .left_join(media::table.on(media::media_request_id.eq(media_requests::id)))
        .filter(media::id.is_null())
        .select((
            media_requests::id,
            media_requests::source,
            media_requests::media_id,
        ))
        .load::<(i32, String, String)>(&mut conn);

    let unscraped_requests = match unscraped_requests_result {
        Ok(requests) => requests,
        Err(_) => {
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "查询未刮削媒体失败"
            }));
        }
    };

    let total_processed = unscraped_requests.len();
    let mut successful = 0;
    let mut failed = 0;
    let mut errors = Vec::new();

    for (request_id, source, media_id) in unscraped_requests {
        let (api_source, api_media_type) = match source.as_str() {
            "TMDB/MV" => ("tmdb", "movie"),
            "TMDB/TV" => ("tmdb", "tv"),
            "BGM.TV" => ("bgm", "subject"),
            _ => {
                let error_msg = format!("请求ID {}: 不支持的媒体源: {}", request_id, source);
                errors.push(error_msg);
                failed += 1;
                continue;
            }
        };

        match scraper::scrape_media_info(api_source, api_media_type, &media_id).await {
            Ok(media_info) => match scraper::save_media_to_db(&mut conn, request_id, &media_info) {
                Ok(_) => {
                    successful += 1;
                    log::info!("成功刮削请求ID {}: {} {}", request_id, source, media_id);
                }
                Err(e) => {
                    let error_msg = format!("请求ID {}: 保存失败: {:?}", request_id, e);
                    errors.push(error_msg);
                    failed += 1;
                    log::warn!("请求ID {} 保存失败: {:?}", request_id, e);
                }
            },
            Err(e) => {
                let error_msg = format!("请求ID {}: 刮削失败: {}", request_id, e);
                errors.push(error_msg);
                failed += 1;
                log::warn!("请求ID {} 刮削失败: {}", request_id, e);
            }
        }

        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
    }

    let result = BatchScrapeResult {
        total_processed,
        successful,
        failed,
        errors,
    };

    log::info!(
        "批量刮削完成: 总计={}, 成功={}, 失败={}",
        total_processed,
        successful,
        failed
    );

    HttpResponse::Ok().json(result)
}

async fn get_media_list() -> impl Responder {
    let mut conn = match database::establish_connection() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "数据库连接失败"
            }));
        }
    };

    match media::table.load::<Media>(&mut conn) {
        Ok(media_list) => {
            let response: Vec<MediaListResponse> = media_list
                .into_iter()
                .map(|m| MediaListResponse {
                    id: m.id,
                    title: m.title,
                    poster: m.poster,
                })
                .collect();

            HttpResponse::Ok().json(response)
        }
        Err(_) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "数据库查询失败"
        })),
    }
}

async fn check_user_registration(path: web::Path<i64>) -> impl Responder {
    let telegram_id = path.into_inner();

    let mut conn = match database::establish_connection() {
        Ok(conn) => conn,
        Err(_) => {
            return HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "数据库连接失败"
            }));
        }
    };

    match telegram_users::table
        .filter(telegram_users::telegram_id.eq(telegram_id))
        .first::<TelegramUser>(&mut conn)
    {
        Ok(user) => HttpResponse::Ok().json(UserCheckResponse {
            registered: true,
            telegram_username: None,
            database_username: Some(user.username),
            admin: Some(user.admin),
        }),
        Err(diesel::result::Error::NotFound) => HttpResponse::Ok().json(UserCheckResponse {
            registered: false,
            telegram_username: None,
            database_username: None,
            admin: None,
        }),
        Err(_) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": "数据库查询失败"
        })),
    }
}
