//! SQLite 数据库连接、自动备份与迁移管理模块。
//!
//! 本文件封装了基于 Diesel 的 SQLite 连接建立、嵌入式迁移脚本执行、迁移前自动备份以及全局日志初始化。
//!
//! 提供的主要类型与函数：
//! - `DatabaseError`: 数据库连接、IO、环境变量与迁移错误枚举。
//! - `init_logger()`: 线程安全的全局日志初始化函数（仅初始化一次）。
//! - `establish_connection()`: 从环境变量 `DATABASE_URL` 建立 SQLite 连接。
//! - `backup_database()`: 在同目录下生成带时间戳的 SQLite 数据库备份文件。
//! - `run_migrations_with_backup()`: 先尝试备份数据库，再执行所有待处理的 Diesel 迁移。
//! - `run_migrations()`: 直接执行所有待处理的 Diesel 迁移（不备份）。
//! - `get_migration_status()`: 查询当前数据库已应用的迁移版本列表。

use chrono::Utc;
use diesel::{Connection, ConnectionError, SqliteConnection};
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};
use dotenvy::dotenv;
use std::env;
use std::fs;
use std::path::Path;
use std::sync::Once;

/// 嵌入工作区根目录下的 Diesel 迁移文件
pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("../../migrations");

static INIT_LOGGER: Once = Once::new();

/// 安全的日志初始化函数，避免重复初始化
pub fn init_logger() {
    INIT_LOGGER.call_once(|| {
        pretty_env_logger::init();
    });
}

/// 数据库备份和迁移错误类型
#[derive(Debug)]
pub enum DatabaseError {
    IoError(std::io::Error),
    DieselError(diesel::result::Error),
    MigrationError(Box<dyn std::error::Error + Send + Sync>),
    EnvironmentError(String),
}

impl std::fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DatabaseError::IoError(e) => write!(f, "IO错误: {}", e),
            DatabaseError::DieselError(e) => write!(f, "数据库错误: {}", e),
            DatabaseError::MigrationError(e) => write!(f, "迁移错误: {}", e),
            DatabaseError::EnvironmentError(e) => write!(f, "环境变量错误: {}", e),
        }
    }
}

impl std::error::Error for DatabaseError {}

impl From<std::io::Error> for DatabaseError {
    fn from(err: std::io::Error) -> Self {
        DatabaseError::IoError(err)
    }
}

impl From<diesel::result::Error> for DatabaseError {
    fn from(err: diesel::result::Error) -> Self {
        DatabaseError::DieselError(err)
    }
}

/// 建立数据库连接
pub fn establish_connection() -> Result<SqliteConnection, DatabaseError> {
    dotenv().ok();

    let database_url = env::var("DATABASE_URL")
        .map_err(|_| DatabaseError::EnvironmentError("DATABASE_URL must be set".to_string()))?;

    SqliteConnection::establish(&database_url).map_err(|e: ConnectionError| {
        DatabaseError::DieselError(diesel::result::Error::DatabaseError(
            diesel::result::DatabaseErrorKind::UnableToSendCommand,
            Box::new(e.to_string()),
        ))
    })
}

/// 创建数据库备份
pub fn backup_database() -> Result<String, DatabaseError> {
    dotenv().ok();

    let database_url = env::var("DATABASE_URL")
        .map_err(|_| DatabaseError::EnvironmentError("DATABASE_URL must be set".to_string()))?;

    let database_path = Path::new(&database_url);

    if !database_path.exists() {
        log::info!("数据库文件不存在，跳过备份: {}", database_url);
        return Ok("数据库文件不存在，跳过备份".to_string());
    }

    let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
    let backup_filename = format!(
        "{}.backup.{}.sqlite3",
        database_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("database"),
        timestamp
    );

    let backup_path = database_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(backup_filename);

    fs::copy(database_path, &backup_path)?;

    let backup_path_str = backup_path.to_string_lossy().to_string();
    log::info!("数据库备份完成: {} -> {}", database_url, backup_path_str);

    Ok(backup_path_str)
}

/// 运行数据库迁移（在备份之后）
pub fn run_migrations_with_backup() -> Result<(), DatabaseError> {
    match backup_database() {
        Ok(backup_path) => {
            log::info!("数据库备份成功: {}", backup_path);
        }
        Err(e) => {
            log::warn!("数据库备份失败: {}", e);
        }
    }

    let mut connection = establish_connection()?;
    log::info!("开始运行数据库迁移...");

    connection
        .run_pending_migrations(MIGRATIONS)
        .map_err(DatabaseError::MigrationError)?;

    log::info!("数据库迁移完成");
    Ok(())
}

/// 仅运行迁移（不备份）
pub fn run_migrations() -> Result<(), DatabaseError> {
    let mut connection = establish_connection()?;
    log::info!("开始运行数据库迁移...");

    connection
        .run_pending_migrations(MIGRATIONS)
        .map_err(DatabaseError::MigrationError)?;

    log::info!("数据库迁移完成");
    Ok(())
}

/// 获取迁移状态
pub fn get_migration_status() -> Result<Vec<String>, DatabaseError> {
    let mut connection = establish_connection()?;
    let applied_migrations = connection
        .applied_migrations()
        .map_err(DatabaseError::MigrationError)?;

    Ok(applied_migrations.into_iter().map(|v| v.to_string()).collect())
}
