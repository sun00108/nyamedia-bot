//! `nya-folderwatch` 媒体目录监控与自动归档库入口。
//!
//! 本 crate 对应 `nyasubworker`（FolderWatch / FolderGuard）与 `namenya`（快速电影归纳整理）工具，
//! 仅依赖 `nya-parser` 与轻量级 HTTP/TOML 依赖，无需编译数据库、Web 前端或 Telegram Bot。
//!
//! 导出的模块：
//! - `config`: `Config` 与 `ArchiveRule` 配置模型以及 TOML 配置文件加载与保存。
//! - `organizer`: 目录双层扫描、文件名解析、TMDB 中文名匹配及媒体文件自动重命名归档。
//! - `namenya`: 电影快速格式化重命名、TMDB 原语言分类（`movie_CN`/`movie_KR`/`movie_JP`/`movie_US`）及杂项文件清理。

pub mod config;
pub mod namenya;
pub mod organizer;
