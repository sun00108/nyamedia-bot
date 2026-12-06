//! OneDrive HTTP 代理接口模块。
//!
//! 本文件将 `nya_onedrive::OnedriveService` 暴露为受 CLI Bearer Token 保护的 Actix-web 接口。
//!
//! 提供的函数与路由：
//! - `configure(cfg)`: 注册 `GET /api/onedrive/status` 与 `POST /api/onedrive/upload-sessions`。
//! - `get_status`: 校验 `upload:read` 权限并返回 OneDrive 连接状态。
//! - `create_upload_session`: 校验 `upload:create` 权限并直接签发 OneDrive 分片上传会话。

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use nya_onedrive::{OnedriveError, OnedriveService};
use serde::{Deserialize, Serialize};

use crate::cli_auth::{middleware, service::ServiceError};

#[derive(Debug, Deserialize)]
struct CreateUploadSessionRequest {
    path: String,
    file_name: Option<String>,
    file_size: u64,
    conflict_behavior: Option<String>,
}

#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: String,
}

/// 注册 `/api/onedrive/*` 路由
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/onedrive")
            .route("/status", web::get().to(get_status))
            .route("/upload-sessions", web::post().to(create_upload_session)),
    );
}

async fn get_status(service: web::Data<OnedriveService>, req: HttpRequest) -> impl Responder {
    if let Err(err) = middleware::verify_bearer_token(&req, &["upload:read"]) {
        return map_cli_auth_error(err);
    }

    match service.status().await {
        Ok(result) => HttpResponse::Ok().json(result),
        Err(err) => map_onedrive_error(err),
    }
}

async fn create_upload_session(
    service: web::Data<OnedriveService>,
    req: HttpRequest,
    payload: web::Json<CreateUploadSessionRequest>,
) -> impl Responder {
    if let Err(err) = middleware::verify_bearer_token(&req, &["upload:create"]) {
        return map_cli_auth_error(err);
    }

    let conflict_behavior = payload.conflict_behavior.as_deref().unwrap_or("replace");

    match service
        .create_upload_session(
            &payload.path,
            payload.file_name.as_deref(),
            payload.file_size,
            conflict_behavior,
        )
        .await
    {
        Ok(result) => HttpResponse::Ok().json(result),
        Err(err) => map_onedrive_error(err),
    }
}

fn map_cli_auth_error(err: ServiceError) -> HttpResponse {
    match err {
        ServiceError::Unauthorized(message) => {
            HttpResponse::Unauthorized().json(ErrorResponse { error: message })
        }
        ServiceError::BadRequest(message) => {
            HttpResponse::BadRequest().json(ErrorResponse { error: message })
        }
        ServiceError::InvalidClientId => HttpResponse::BadRequest().json(ErrorResponse {
            error: "client_id 不被允许".to_string(),
        }),
        ServiceError::Conflict(message) => {
            HttpResponse::Conflict().json(ErrorResponse { error: message })
        }
        ServiceError::Config(message) | ServiceError::Internal(message) => {
            HttpResponse::InternalServerError().json(ErrorResponse { error: message })
        }
    }
}

fn map_onedrive_error(err: OnedriveError) -> HttpResponse {
    match err {
        OnedriveError::BadRequest(message) => {
            HttpResponse::BadRequest().json(ErrorResponse { error: message })
        }
        OnedriveError::Unauthorized(message) => {
            HttpResponse::Unauthorized().json(ErrorResponse { error: message })
        }
        OnedriveError::Forbidden(message) => {
            HttpResponse::Forbidden().json(ErrorResponse { error: message })
        }
        OnedriveError::Conflict(message) => {
            HttpResponse::Conflict().json(ErrorResponse { error: message })
        }
        OnedriveError::Upstream(message) => {
            HttpResponse::BadGateway().json(ErrorResponse { error: message })
        }
        OnedriveError::Config(message) | OnedriveError::Internal(message) => {
            HttpResponse::InternalServerError().json(ErrorResponse { error: message })
        }
    }
}
