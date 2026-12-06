//! Telegram Bot 通用与群聊辅助命令处理器模块。
//!
//! 本文件实现帮助提示、防刷屏签到/签退清理、管理员 ChatID 查询、对话取消以及默认兜底消息处理。
//!
//! 提供的函数：
//! - `help(bot, msg)`: 处理 `/help` 命令，在群聊中提示查看群简介并自动撤回，在私聊中输出可用命令列表。
//! - `check_out(bot, msg)`: 处理 `/checkout` 命令，5 秒后自动删除消息。
//! - `nya_upload(bot, msg)`: 处理 `/nyaupload` 命令，直接删除消息。
//! - `check_in(bot, msg)`: 处理 `/checkin` 命令，执行反刷屏提示与自动删消息逻辑。
//! - `chat_id(bot, msg)`: 处理 `/chatid` 命令，仅允许管理员查询当前会话 Chat ID。
//! - `cancel(bot, dialogue, msg)`: 处理 `/cancel` 命令，终止当前对话状态机。
//! - `invalid_state(bot, msg)`: 兜底处理未匹配命令的私聊文本消息。

use chrono::Timelike;
use nya_core::auth;
use std::env;
use teloxide::prelude::*;
use teloxide::types::{ChatKind, MessageKind};

use crate::state::{HandlerResult, MyDialogue};

fn load_disabled_users() -> Vec<u64> {
    match env::var("DISABLED_USERS") {
        Ok(disabled_users) => disabled_users
            .split(',')
            .filter_map(|x| x.trim().parse::<u64>().ok())
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub async fn help(bot: Bot, msg: Message) -> HandlerResult {
    match msg.chat.kind {
        ChatKind::Public(_) => match msg.kind {
            MessageKind::Common(common) => {
                if let Some(user) = common.from {
                    let disabled_users = load_disabled_users();
                    if disabled_users.contains(&user.id.0) {
                        bot.send_message(msg.chat.id, "抱歉，您没有权限使用这个命令。")
                            .await?;
                        return Ok(());
                    } else {
                        let sent_msg = bot.send_message(msg.chat.id, "请查看群简介。").await?;
                        tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                        bot.delete_message(msg.chat.id, msg.id).await?;
                        bot.delete_message(msg.chat.id, sent_msg.id).await?;
                    }
                }
            }
            _ => {
                bot.send_message(msg.chat.id, "未知错误，请联系管理员。[Command::Help]")
                    .await?;
            }
        },
        _ => {
            bot.send_message(
                msg.chat.id,
                "可用命令：\n/help - 显示此帮助\n/register - 注册新用户\n/passwordreset - 将密码重置为空\n/request - 请求新媒体资源",
            )
            .await?;
        }
    }
    Ok(())
}

pub async fn check_out(bot: Bot, msg: Message) -> HandlerResult {
    tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
    bot.delete_message(msg.chat.id, msg.id).await?;
    Ok(())
}

pub async fn nya_upload(bot: Bot, msg: Message) -> HandlerResult {
    bot.delete_message(msg.chat.id, msg.id).await?;
    Ok(())
}

pub async fn check_in(bot: Bot, msg: Message) -> HandlerResult {
    match msg.chat.kind {
        ChatKind::Public(_) => match msg.kind {
            MessageKind::Common(common) => {
                if let Some(user) = common.from {
                    let disabled_users = load_disabled_users();
                    if disabled_users.contains(&user.id.0) {
                        let offset = chrono::FixedOffset::west_opt(5 * 3600).unwrap();
                        let toronto_time = chrono::Utc::now().with_timezone(&offset);
                        println!("Toronto Time: {}", toronto_time);
                        if toronto_time.hour() < 16 {
                            let reply = bot
                                .send_message(
                                    msg.chat.id,
                                    "抱歉，您不是我们的常旅客会员，我们无法在当地时间16:00之前为您办理登记入住。",
                                )
                                .await?;
                            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                            bot.delete_message(msg.chat.id, msg.id).await?;
                            bot.delete_message(msg.chat.id, reply.id).await?;
                            return Ok(());
                        } else {
                            let reply = bot
                                .send_message(msg.chat.id, "抱歉，本酒店今日房满。")
                                .await?;
                            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                            bot.delete_message(msg.chat.id, msg.id).await?;
                            bot.delete_message(msg.chat.id, reply.id).await?;
                        }
                        return Ok(());
                    } else {
                        bot.delete_message(msg.chat.id, msg.id).await?;
                    }
                }
            }
            _ => {
                bot.send_message(msg.chat.id, "未知错误，请联系管理员。[Command::CheckIn]")
                    .await?;
            }
        },
        _ => {
            let reply = bot.send_message(msg.chat.id, "本站无需每日签到。").await?;
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            bot.delete_message(msg.chat.id, msg.id).await?;
            bot.delete_message(msg.chat.id, reply.id).await?;
        }
    }
    Ok(())
}

pub async fn chat_id(bot: Bot, msg: Message) -> HandlerResult {
    match msg.kind {
        MessageKind::Common(common) => {
            if let Some(user) = common.from {
                let is_admin = auth::check_admin(user.id.0 as i64);
                if !is_admin {
                    let reply = bot
                        .send_message(msg.chat.id, "抱歉，您没有权限使用这个命令。")
                        .await?;
                    tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                    bot.delete_message(msg.chat.id, msg.id).await?;
                    bot.delete_message(msg.chat.id, reply.id).await?;
                    return Ok(());
                }
                bot.send_message(msg.chat.id, format!("Chat ID: {}", msg.chat.id))
                    .await?;
            }
        }
        _ => {
            bot.send_message(msg.chat.id, "未知错误，请联系管理员。[Command::ChatId]")
                .await?;
        }
    }
    Ok(())
}

pub async fn cancel(bot: Bot, dialogue: MyDialogue, msg: Message) -> HandlerResult {
    bot.send_message(msg.chat.id, "操作已取消。").await?;
    dialogue.exit().await?;
    Ok(())
}

pub async fn invalid_state(bot: Bot, msg: Message) -> HandlerResult {
    if let ChatKind::Private(_) = msg.chat.kind {
        bot.send_message(msg.chat.id, "无效的bot命令，请使用 /help 查看可用命令。")
            .await?;
    }
    Ok(())
}
