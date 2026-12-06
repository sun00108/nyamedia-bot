//! 媒体上传子模块入口。
//!
//! 本文件将用户投稿上传拆分为业务服务层与 HTTP 接口层。
//!
//! 导出模块：
//! - `service`: 上传任务创建、上传会话校验与完成状态落库逻辑。
//! - `http`: `/api/media/upload-*` 路由配置、Bearer 鉴权及 OneDrive 会话签发整合。

pub mod http;
pub mod service;
