//! `nya-core` 共享核心库入口。
//!
//! 本文件汇总并导出系统各服务共享的基础设施模块，包括数据库访问、用户权限管理
//! 以及 Emby / TMDB / Bangumi 等外部 API 客户端。
//!
//! 导出的模块与函数：
//! - `db`: SQLite 连接管理、迁移工具、ORM 模型与表 Schema。
//! - `auth`: Telegram 用户注册状态、管理员权限与 Emby ID 查询。
//! - `clients`: Emby 账户管理客户端与 TMDB/BGM 媒体信息刮削客户端。
//! - `establish_connection()`: 建立 SQLite 数据库连接的便捷包装函数。

pub mod auth;
pub mod clients;
pub mod db;

pub use db::database;
pub use db::models;
pub use db::schema;

/// 建立 SQLite 数据库连接（失败时 panic，供上层快速获取连接使用）
pub fn establish_connection() -> diesel::SqliteConnection {
    database::establish_connection().expect("Failed to establish database connection")
}
