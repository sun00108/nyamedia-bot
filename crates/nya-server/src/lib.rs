//! `nya-server` Actix-web HTTP 服务库入口。
//!
//! 本 crate 汇总并装配系统所有 HTTP 能力，包括 Emby Webhook 接收、WebUI 求片管理 API、
//! CLI 登录鉴权、媒体上传与 OneDrive 代理接口以及嵌入式 SPA 静态资源托管。
//!
//! 导出的模块与函数：
//! - `state`: HTTP 服务共享状态 `WebhookData`。
//! - `emby_webhook`: Emby Webhook 回调路由（`/webhook`）。
//! - `requests_api`: 求片列表、用户检查、状态更新与批量刮削 API。
//! - `media_upload`: 媒体上传任务业务层与 HTTP 路由层（`/api/media/upload-*`）。
//! - `cli_auth`: CLI 登录挑战、JWT Token 签发、Bearer 中间件与 HTTP 路由（`/api/cli/login/*`）。
//! - `onedrive_http`: OneDrive 状态查询与上传会话 HTTP 路由（`/api/onedrive/*`）。
//! - `static_files`: 嵌入式前端静态文件服务与 SPA fallback。
//! - `run_server()`: 初始化共享状态与 OneDrive 服务，绑定监听地址并启动 Actix-web HTTP Server。

pub mod cli_auth;
pub mod emby_webhook;
pub mod media_upload;
pub mod onedrive_http;
pub mod requests_api;
pub mod state;
pub mod static_files;

use actix_web::{web, App, HttpServer};
use nya_onedrive::OnedriveService;
use std::env;
use std::sync::{Arc, Mutex};
use teloxide::Bot;

use crate::state::WebhookData;

/// 启动 Actix-web HTTP 服务（挂载 Webhook、API、CLI 鉴权、OneDrive 与 WebUI）
pub async fn run_server() -> std::io::Result<()> {
    println!("Starting Emby Webhook Server...");

    let chat_list = match env::var("WEBHOOK_NOTIFY_CHAT") {
        Ok(chat_list) => chat_list
            .split(',')
            .filter_map(|x| x.trim().parse::<i64>().ok())
            .collect::<Vec<i64>>(),
        Err(_) => Vec::new(),
    };

    let data = Arc::new(WebhookData {
        bot: Bot::from_env(),
        chat_list,
        series_ids: Mutex::new(Vec::new()),
    });

    let onedrive_service = OnedriveService::from_env()
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, format!("{:?}", err)))?;

    let bind_address = env::var("WEBHOOK_BIND_ADDRESS").expect("WEBHOOK_BIND_ADDRESS must be set");
    let bind_port = env::var("WEBHOOK_BIND_PORT").expect("WEBHOOK_BIND_PORT must be set");

    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(data.clone()))
            .app_data(web::Data::new(onedrive_service.clone()))
            .configure(emby_webhook::configure)
            .configure(requests_api::configure)
            .configure(media_upload::http::configure)
            .service(
                web::resource("/assets/{filename:.*}")
                    .route(web::get().to(static_files::serve_asset_direct)),
            )
            .configure(cli_auth::http::configure)
            .configure(onedrive_http::configure)
            .configure(static_files::configure_static_routes)
    })
    .bind(format!("{}:{}", bind_address, bind_port))?
    .run()
    .await
}
