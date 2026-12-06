//! Emby Webhook 回调接收与 Telegram 入库通知模块。
//!
//! 本文件负责接收 Emby 服务器推送的 JSON Webhook 事件（如 `library.new`），
//! 对同一剧集进行去重后，通过 Telegram Bot 向配置的群聊发送新剧集入库通知。
//!
//! 提供的函数：
//! - `configure(cfg)`: 向 Actix-web 注册 `POST /webhook` 路由。
//! - `handle_webhook(payload, data)`: 解析 Emby Webhook 事件并触发群聊消息推送。

use actix_web::{web, HttpResponse, Responder};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use teloxide::prelude::*;

use crate::state::WebhookData;

#[derive(Debug, Serialize, Deserialize)]
struct WebhookPayload {
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "Description")]
    description: String,
    #[serde(rename = "Date")]
    date: String,
    #[serde(rename = "Event")]
    event: String,
    #[serde(rename = "Item")]
    item: Option<Item>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Item {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "IndexNumber")]
    index_number: u16,
    #[serde(rename = "ProductionYear")]
    production_year: u16,
    #[serde(rename = "SeriesName")]
    series_name: String,
    #[serde(rename = "SeriesId")]
    series_id: String,
    #[serde(rename = "SeasonName")]
    season_name: String,
}

/// 注册 Emby Webhook 路由
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(web::resource("/webhook").route(web::post().to(handle_webhook)));
}

async fn handle_webhook(
    payload: web::Json<WebhookPayload>,
    data: web::Data<Arc<WebhookData>>,
) -> impl Responder {
    if payload.event.as_str() == "library.new" {
        if let Some(item) = &payload.item {
            let mut series_ids = data.series_ids.lock().unwrap();
            if !series_ids.contains(&item.series_id) {
                series_ids.push(item.series_id.clone());
                for chat_id in &data.chat_list {
                    let receipt = ChatId(*chat_id);
                    data.bot
                        .send_message(
                            receipt,
                            format!(
                                "新剧集入库: {} ({})\n{} - 第 {} 集 - {}",
                                item.series_name,
                                item.production_year,
                                item.season_name,
                                item.index_number,
                                item.name
                            ),
                        )
                        .await
                        .ok();
                }
            }
        }
    }
    HttpResponse::Ok()
}
