//! CLI 登录与鉴权子模块入口。
//!
//! 本文件汇总了 CLI 客户端通过 Telegram Widget 登录获取授权码并兑换 JWT Access Token
//! 的全套模块，以及保护上传 API 的 Bearer Token 校验中间件。
//!
//! 导出模块：
//! - `http`: `/api/cli/login/*` HTTP 路由层。
//! - `middleware`: 请求头 `Authorization: Bearer <token>` 与权限范围（scope）校验中间件。
//! - `service`: Challenge 生命周期管理、Telegram HMAC 验签与授权码兑换核心业务逻辑。
//! - `token`: JWT 授权码与 CLI Access Token 签发与解码工具。

pub mod http;
pub mod middleware;
pub mod service;
pub mod token;
