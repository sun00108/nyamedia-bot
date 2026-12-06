//! Telegram Bot 用户账户管理处理器模块（注册、密码重置、注销）。
//!
//! 本文件处理用户与 Emby 账户相关的交互指令，调用 `nya_core::clients::emby` 与 `nya_core::auth`
//! 同步维护 Emby 服务器与本地 SQLite 用户表。
//!
//! 提供的函数：
//! - `register_start(bot, dialogue, msg)`: 处理 `/register` 命令，检查是否已注册并引导输入用户名。
//! - `register_username(bot, dialogue, msg)`: 接收用户名，调用 Emby API 注册并写入本地数据库。
//! - `password_reset(bot, dialogue, msg)`: 处理 `/passwordreset` 命令，将用户的 Emby 密码重置为空。
//! - `delete_user_start(bot, dialogue, msg)`: 处理 `/deleteuser` 命令，发送注销警告并进入确认状态。
//! - `delete_user_confirm(bot, dialogue, msg)`: 校验 `confirm` 文本，依次删除 Emby 账户与本地用户记录。

use nya_core::{auth, clients::emby};
use teloxide::prelude::*;
use teloxide::types::{ChatKind, MediaKind, MessageKind};

use crate::state::{HandlerResult, MyDialogue, State};

pub async fn register_start(bot: Bot, dialogue: MyDialogue, msg: Message) -> HandlerResult {
    match msg.chat.kind {
        ChatKind::Public(_) => {
            let reply = bot.send_message(msg.chat.id, "请在私聊中使用此命令。").await?;
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            bot.delete_message(msg.chat.id, msg.id).await?;
            bot.delete_message(msg.chat.id, reply.id).await?;
        }
        _ => {
            if auth::check_registered(msg.chat.id.0) {
                let username = auth::get_username(msg.chat.id.0);
                bot.send_message(msg.chat.id, format!("您已经注册过了。用户名：{}", username))
                    .await?;
            } else {
                bot.send_message(msg.chat.id, "请输入您的用户名：").await?;
                dialogue.update(State::WaitingRegistrationUsername).await?;
            }
        }
    }
    Ok(())
}

pub async fn register_username(bot: Bot, dialogue: MyDialogue, msg: Message) -> HandlerResult {
    if let MessageKind::Common(common) = msg.kind {
        match common.media_kind {
            MediaKind::Text(text) => {
                if text.text.starts_with('/') {
                    bot.send_message(msg.chat.id, "用户名不能以 / 开头，请重新输入。")
                        .await?;
                    return Ok(());
                }
                match emby::register_user(text.text.clone()).await {
                    Ok(emby_user_id) => {
                        auth::register(msg.chat.id.0, text.text, emby_user_id);
                        bot.send_message(msg.chat.id, "注册成功。默认密码为空，请登录后自行修改。")
                            .await?;
                    }
                    Err(e) => {
                        bot.send_message(
                            msg.chat.id,
                            format!("注册失败。\n{}\n请重新使用 /register 开始注册流程。", e),
                        )
                        .await?;
                    }
                }
                dialogue.exit().await?;
            }
            _ => {
                bot.send_message(msg.chat.id, "无效的用户名，请重新输入。")
                    .await?;
            }
        }
    }
    Ok(())
}

pub async fn password_reset(bot: Bot, _dialogue: MyDialogue, msg: Message) -> HandlerResult {
    match msg.chat.kind {
        ChatKind::Public(_) => {
            let reply = bot.send_message(msg.chat.id, "请在私聊中使用此命令。").await?;
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            bot.delete_message(msg.chat.id, msg.id).await?;
            bot.delete_message(msg.chat.id, reply.id).await?;
        }
        _ => {
            if !auth::check_registered(msg.chat.id.0) {
                bot.send_message(msg.chat.id, "您还没有注册，无法使用该命令。")
                    .await?;
                return Ok(());
            }
            let emby_user_id = auth::get_emby_id(msg.chat.id.0);
            match emby::reset_password(&emby_user_id).await {
                Ok(_) => {
                    bot.send_message(msg.chat.id, "密码重置成功，现在密码为空。")
                        .await?;
                }
                Err(e) => {
                    bot.send_message(msg.chat.id, format!("密码重置失败。\n{}\n请联系管理员。", e))
                        .await?;
                }
            }
        }
    }
    Ok(())
}

pub async fn delete_user_start(bot: Bot, dialogue: MyDialogue, msg: Message) -> HandlerResult {
    match msg.chat.kind {
        ChatKind::Public(_) => {
            let reply = bot.send_message(msg.chat.id, "请在私聊中使用此命令。").await?;
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            bot.delete_message(msg.chat.id, msg.id).await?;
            bot.delete_message(msg.chat.id, reply.id).await?;
        }
        _ => {
            if !auth::check_registered(msg.chat.id.0) {
                bot.send_message(msg.chat.id, "您还没有注册，无法删除账户。")
                    .await?;
                return Ok(());
            }

            bot.send_message(
                msg.chat.id,
                "⚠️ 警告：此操作将永久删除您的账户，所有数据将被清除且无法恢复。\n\n如果您确定要删除账户，请回复 \"confirm\" 确认。回复其他任何内容将取消此操作。",
            )
            .await?;

            dialogue.update(State::WaitingDeleteConfirmation).await?;
        }
    }
    Ok(())
}

pub async fn delete_user_confirm(bot: Bot, dialogue: MyDialogue, msg: Message) -> HandlerResult {
    if let MessageKind::Common(common) = msg.kind {
        match common.media_kind {
            MediaKind::Text(text) => {
                if text.text.to_lowercase() == "confirm" {
                    let emby_user_id = auth::get_emby_id(msg.chat.id.0);

                    match emby::delete_user(&emby_user_id).await {
                        Ok(_) => match auth::delete_user(msg.chat.id.0) {
                            Ok(_) => {
                                bot.send_message(msg.chat.id, "您的账户已成功删除。").await?;
                            }
                            Err(e) => {
                                bot.send_message(
                                    msg.chat.id,
                                    format!("数据库删除失败: {}。但您的Emby账户已删除。", e),
                                )
                                .await?;
                            }
                        },
                        Err(e) => {
                            bot.send_message(
                                msg.chat.id,
                                format!("删除失败: {}。请联系管理员。", e),
                            )
                            .await?;
                        }
                    }
                } else {
                    bot.send_message(msg.chat.id, "操作已取消。您的账户未被删除。")
                        .await?;
                }
                dialogue.exit().await?;
            }
            _ => {
                bot.send_message(msg.chat.id, "无效的输入，操作已取消。")
                    .await?;
                dialogue.exit().await?;
            }
        }
    }
    Ok(())
}
