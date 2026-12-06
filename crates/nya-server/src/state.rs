//! HTTP 服务共享应用状态定义模块。
//!
//! 本文件定义了挂载到 Actix-web `app_data` 中的共享状态结构体，供 Webhook 推送与
//! 请求状态变更通知复用 Telegram Bot 实例及防重复推送缓存。
//!
//! 提供的结构体：
//! - `WebhookData`: 包含 `Teloxide::Bot` 实例、通知群聊 ID 列表及已推送剧集 ID 去重列表。

use std::sync::Mutex;
use teloxide::Bot;

pub struct WebhookData {
    pub bot: Bot,
    pub chat_list: Vec<i64>,
    pub series_ids: Mutex<Vec<String>>,
}
