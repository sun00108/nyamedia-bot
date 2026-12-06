//! `nya-onedrive` OneDrive OAuth 授权与 Microsoft Graph 上传服务库入口。
//!
//! 本 crate 独立于数据库、Web 框架与 Telegram Bot，既供 `nya-server` 调用以签发
//! OneDrive 上传会话，也提供独立的 `odlogin` 命令行登录工具。
//!
//! 导出的模块与类型：
//! - `service`: OneDrive 配置加载、OAuth 授权与刷新、Session 持久化及上传会话创建服务。
//! - `OnedriveConfig` / `OnedriveSession` / `OnedriveService` / `OnedriveError` / `UploadSessionResult` / `OnedriveStatus`。

pub mod service;

pub use service::{
    OnedriveConfig, OnedriveError, OnedriveService, OnedriveSession, OnedriveStatus,
    UploadSessionResult,
};
