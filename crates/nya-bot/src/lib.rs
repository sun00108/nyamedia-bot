//! `nya-bot` Telegram Bot 交互服务库入口。
//!
//! 本 crate 负责驱动 Teloxide Telegram Bot，承载群聊与私聊指令、Emby 账户注册/删号/改密、
//! 以及基于对话状态机的媒体求片交互流程。
//!
//! 导出的模块与函数：
//! - `state`: 对话状态机枚举（`State`）、命令枚举（`Command`）与类型别名。
//! - `handlers`: 各功能指令与回调处理器及 dptree 路由装配（`schema()`）。
//! - `bot_start()`: 初始化 Telegram Bot 实例并启动事件分发循环。

pub mod handlers;
pub mod state;

use teloxide::{dispatching::dialogue::InMemStorage, prelude::*};

use crate::handlers::schema;
use crate::state::State;

/// 启动 Telegram Bot 主循环
pub async fn bot_start() {
    log::info!("Starting bot...");
    let bot = Bot::from_env();
    Dispatcher::builder(bot, schema())
        .dependencies(dptree::deps![InMemStorage::<State>::new()])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;
}
