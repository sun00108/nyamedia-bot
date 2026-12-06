//! 数据库子模块汇总入口。
//!
//! 本文件负责组织并导出 SQLite 数据库连接管理、ORM 模型定义与表结构定义。
//!
//! 导出模块：
//! - `database`: 数据库连接建立、日志初始化、自动备份与 Diesel 迁移执行。
//! - `models`: Diesel ORM 对应的查询/插入/更新结构体及状态枚举常量。
//! - `schema`: Diesel CLI 生成的数据库表结构与关联关系定义。

pub mod database;
pub mod models;
pub mod schema;
