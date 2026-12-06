//! 外部媒体服务客户端汇总模块。
//!
//! 本文件集中导出与外部媒体系统交互的客户端模块，避免 API 调用分散在 Bot 与 Web 业务代码中。
//!
//! 导出模块：
//! - `emby`: Emby 媒体服务器用户管理 API（注册、重置密码、删除用户）。
//! - `scraper`: TMDB 与 Bangumi 媒体元数据刮削及数据库保存逻辑。

pub mod emby;
pub mod scraper;
