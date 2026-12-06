//! 媒体上传 HTTP 路由层模块。
//!
//! 本文件提供 CLI 客户端用于申请上传码、获取 OneDrive 上传会话以及上报上传完成的
//! HTTP 端点，并统一进行 CLI Bearer Token 鉴权与错误状态码映射。
//!
//! 提供的函数与路由：
//! - `configure(cfg)`: 注册 `POST /api/media/upload-requests`、`POST /api/media/upload-sessions`、
//!   `POST /api/media/upload-completions`。
//! - `create_media_upload_request`: 鉴权并创建新的上传请求码与目标路径。
//! - `create_media_upload_session`: 鉴权并向 OneDrive 申请文件分片上传 URL。
//! - `complete_media_upload`: 鉴权并标记上传请求为已完成。

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use nya_onedrive::{OnedriveError, OnedriveService};
use serde::Deserialize;

use crate::cli_auth::{middleware, service::ServiceError};

use super::service::{
    self, CompleteMediaUploadInput, CreateMediaUploadRequestInput, CreateMediaUploadSessionInput,
    CreateMediaUploadSessionResult, MediaUploadError,
};

#[derive(Debug, Deserialize)]
struct CreateMediaUploadRequestPayload {
    request_id: i32,
    season: Option<i32>,
    episode: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct CreateMediaUploadSessionPayload {
    request_code: String,
    file_name: String,
    file_size: u64,
    conflict_behavior: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CompleteMediaUploadPayload {
    request_code: String,
    file_name: String,
}

/// 注册媒体上传相关 HTTP 路由
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::resource("/api/media/upload-requests")
            .route(web::post().to(create_media_upload_request)),
    )
    .service(
        web::resource("/api/media/upload-sessions")
            .route(web::post().to(create_media_upload_session)),
    )
    .service(
        web::resource("/api/media/upload-completions")
            .route(web::post().to(complete_media_upload)),
    );
}

async fn create_media_upload_request(
    req: HttpRequest,
    payload: web::Json<CreateMediaUploadRequestPayload>,
) -> impl Responder {
    let claims = match middleware::verify_bearer_token(&req, &["upload:create"]) {
        Ok(claims) => claims,
        Err(err) => return map_auth_error(err),
    };

    match service::create_upload_request(
        claims.telegram_user_id,
        CreateMediaUploadRequestInput {
            request_id: payload.request_id,
            season: payload.season,
            episode: payload.episode,
        },
    ) {
        Ok(result) => HttpResponse::Ok().json(result),
        Err(err) => map_upload_error(err),
    }
}

async fn create_media_upload_session(
    onedrive_service: web::Data<OnedriveService>,
    req: HttpRequest,
    payload: web::Json<CreateMediaUploadSessionPayload>,
) -> impl Responder {
    if let Err(err) = middleware::verify_bearer_token(&req, &["upload:create"]) {
        return map_auth_error(err);
    }

    let (upload_request, session_input) = match service::get_upload_request_for_session(
        CreateMediaUploadSessionInput {
            request_code: payload.request_code.clone(),
            file_name: payload.file_name.clone(),
            file_size: payload.file_size,
            conflict_behavior: payload.conflict_behavior.clone(),
        },
    ) {
        Ok(result) => result,
        Err(err) => return map_upload_error(err),
    };

    let target_path = format!("{}{}", upload_request.target_path, session_input.file_name);
    let conflict_behavior = session_input
        .conflict_behavior
        .as_deref()
        .unwrap_or("replace");

    match onedrive_service
        .create_upload_session(
            &target_path,
            Some(&session_input.file_name),
            session_input.file_size,
            conflict_behavior,
        )
        .await
    {
        Ok(result) => HttpResponse::Ok().json(CreateMediaUploadSessionResult {
            upload_url: result.upload_url,
            expiration_date_time: result.expiration_date_time,
            path: target_path,
        }),
        Err(OnedriveError::BadRequest(message)) => {
            HttpResponse::BadRequest().json(serde_json::json!({ "error": message }))
        }
        Err(OnedriveError::Forbidden(message)) => {
            HttpResponse::Forbidden().json(serde_json::json!({ "error": message }))
        }
        Err(OnedriveError::Unauthorized(message)) => {
            HttpResponse::Unauthorized().json(serde_json::json!({ "error": message }))
        }
        Err(OnedriveError::Conflict(message)) => {
            HttpResponse::Conflict().json(serde_json::json!({ "error": message }))
        }
        Err(OnedriveError::Upstream(message)) => {
            HttpResponse::BadGateway().json(serde_json::json!({ "error": message }))
        }
        Err(OnedriveError::Config(message)) | Err(OnedriveError::Internal(message)) => {
            HttpResponse::InternalServerError().json(serde_json::json!({ "error": message }))
        }
    }
}

async fn complete_media_upload(
    req: HttpRequest,
    payload: web::Json<CompleteMediaUploadPayload>,
) -> impl Responder {
    if let Err(err) = middleware::verify_bearer_token(&req, &["upload:create"]) {
        return map_auth_error(err);
    }

    match service::complete_upload_request(CompleteMediaUploadInput {
        request_code: payload.request_code.clone(),
        file_name: payload.file_name.clone(),
    }) {
        Ok(result) => HttpResponse::Ok().json(result),
        Err(err) => map_upload_error(err),
    }
}

fn map_auth_error(err: ServiceError) -> HttpResponse {
    match err {
        ServiceError::Unauthorized(message) => {
            HttpResponse::Unauthorized().json(serde_json::json!({ "error": message }))
        }
        ServiceError::BadRequest(message) => {
            HttpResponse::BadRequest().json(serde_json::json!({ "error": message }))
        }
        ServiceError::InvalidClientId => {
            HttpResponse::BadRequest().json(serde_json::json!({ "error": "client_id 不被允许" }))
        }
        ServiceError::Conflict(message) => {
            HttpResponse::Conflict().json(serde_json::json!({ "error": message }))
        }
        ServiceError::Config(message) | ServiceError::Internal(message) => {
            HttpResponse::InternalServerError().json(serde_json::json!({ "error": message }))
        }
    }
}

fn map_upload_error(err: MediaUploadError) -> HttpResponse {
    match err {
        MediaUploadError::BadRequest(message) => {
            HttpResponse::BadRequest().json(serde_json::json!({ "error": message }))
        }
        MediaUploadError::Conflict(message) => {
            HttpResponse::Conflict().json(serde_json::json!({ "error": message }))
        }
        MediaUploadError::Internal(message) => {
            HttpResponse::InternalServerError().json(serde_json::json!({ "error": message }))
        }
    }
}
