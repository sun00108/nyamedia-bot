//! 独立 HTTP / Emby Webhook 服务启动入口（`webhook` 二进制）。
//!
//! 本文件提供不启动 Telegram Bot 轮询、仅运行 Actix-web HTTP 服务的独立入口，
//! 启动前同样会自动执行日志初始化与带备份的数据库迁移。
//!
//! 提供的函数：
//! - `main()`: 加载配置、执行数据库迁移并启动 `nya_server::run_server()`。

use dotenvy::dotenv;
use nya_core::database;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv().expect(".env file not found");
    database::init_logger();

    match database::run_migrations_with_backup() {
        Ok(()) => log::info!("数据库迁移成功"),
        Err(e) => {
            log::error!("数据库迁移失败: {}", e);
            std::process::exit(1);
        }
    }

    nya_server::run_server().await
}
