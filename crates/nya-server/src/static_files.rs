//! 嵌入式前端静态资源托管与 SPA Fallback 模块。
//!
//! 本文件通过 `include_dir!` 将工作区根目录 `static/` 编译进二进制文件，
//! 为 React WebUI 提供首页、静态资产（JS/CSS/图片）缓存响应以及前端路由兜底。
//!
//! 提供的函数：
//! - `configure_static_routes(cfg)`: 注册 `/`、`/assets/{filename:.*}` 及 SPA 默认兜底路由。
//! - `serve_asset_direct(path)`: 直接返回 `assets/` 目录下的静态文件并附带长缓存响应头。

use actix_web::{web, HttpRequest, HttpResponse, Responder, Result};
use include_dir::{include_dir, Dir};

static STATIC_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../static");

/// 注册嵌入式静态资源与 SPA 路由
pub fn configure_static_routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/", web::get().to(serve_index))
        .route("/assets/{filename:.*}", web::get().to(serve_asset))
        .default_service(web::route().to(spa_handler));
}

async fn serve_index() -> Result<impl Responder> {
    serve_embedded_file("index.html").await
}

/// 直接服务资产文件（根路径下）
pub async fn serve_asset_direct(path: web::Path<String>) -> Result<impl Responder> {
    let filename = path.into_inner();
    let file_path = format!("assets/{}", filename);

    if let Some(file) = STATIC_DIR.get_file(&file_path) {
        let content = file.contents();
        let content_type = get_content_type(&file_path);

        Ok(HttpResponse::Ok()
            .content_type(content_type)
            .insert_header(("cache-control", "public, max-age=31536000"))
            .body(content.to_vec()))
    } else {
        Ok(HttpResponse::NotFound().body("File not found"))
    }
}

async fn serve_asset(path: web::Path<String>) -> Result<impl Responder> {
    serve_asset_direct(path).await
}

fn get_content_type(path: &str) -> &'static str {
    if path.ends_with(".js") {
        "application/javascript"
    } else if path.ends_with(".css") {
        "text/css"
    } else if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
        "image/jpeg"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else {
        "application/octet-stream"
    }
}

async fn serve_embedded_file(file_path: &str) -> Result<impl Responder> {
    if let Some(file) = STATIC_DIR.get_file(file_path) {
        let content = std::str::from_utf8(file.contents())
            .map_err(|_| actix_web::error::ErrorInternalServerError("Invalid UTF-8"))?;
        Ok(HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(content.to_string()))
    } else {
        let placeholder = r#"
<!DOCTYPE html>
<html lang="zh-CN">
<head>
    <title>Nyamedia Bot</title>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <style>
        body {
            font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
            display: flex;
            justify-content: center;
            align-items: center;
            min-height: 100vh;
            margin: 0;
            background-color: #f5f5f5;
        }
        .container {
            text-align: center;
            padding: 40px;
            background: white;
            border-radius: 12px;
            box-shadow: 0 4px 12px rgba(0,0,0,0.1);
            max-width: 500px;
        }
        h1 { color: #333; margin-bottom: 16px; }
        p { color: #666; margin-bottom: 12px; }
        a { color: #007aff; text-decoration: none; }
        a:hover { text-decoration: underline; }
    </style>
</head>
<body>
    <div class="container">
        <h1>Nyamedia Bot</h1>
        <p>前端文件未嵌入到二进制中。请确保编译时静态文件存在。</p>
        <p>API服务正在运行中。</p>
        <p><a href="/requests">查看媒体请求</a></p>
    </div>
</body>
</html>
        "#;
        Ok(HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(placeholder))
    }
}

async fn spa_handler(_req: HttpRequest) -> Result<impl Responder> {
    serve_embedded_file("index.html").await
}
