//! 主服务组合启动入口（`bot` 二进制：Telegram Bot + HTTP/Webhook/WebUI 服务）。
//!
//! 本文件负责加载 `.env` 环境变量、初始化日志、执行带自动备份的数据库迁移，
//! 随后在后台任务启动 `nya_bot::bot_start()` 并在主线程运行 `nya_server::run_server()`。
//!
//! 提供的函数：
//! - `main()`: 组合启动数据库迁移、Telegram Bot 与 Actix-web HTTP 服务。

use dotenvy::dotenv;
use nya_core::database;

#[actix_web::main]
async fn main() {
    dotenv().expect(".env file not found");
    database::init_logger();

    log::info!("Starting Nyamedia Group Bot...");

    match database::run_migrations_with_backup() {
        Ok(()) => log::info!("数据库迁移成功"),
        Err(e) => {
            log::error!("数据库迁移失败: {}", e);
            std::process::exit(1);
        }
    }

    actix_rt::spawn(async move {
        nya_bot::bot_start().await;
    });

    nya_server::run_server()
        .await
        .expect("Failed to start Emby Webhook Server.");
}
