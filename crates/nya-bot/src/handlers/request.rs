//! Telegram Bot 媒体求片流程与求片清单导出处理器模块。
//!
//! 本文件负责多步骤求片交互状态机（数据源选择 -> 媒体类型选择 -> ID 输入与元数据预览 -> 确认入库）
//! 以及管理员专用的 `/requestlist` CSV 导出功能。
//!
//! 提供的函数：
//! - `request_start(bot, dialogue, msg)`: 处理 `/request` 命令，展示数据源内联按钮（TMDB / BGM.TV）。
//! - `request_media_type(bot, dialogue, q)`: 处理数据源回调，展示媒体类型选择按钮（电影 / 电视剧）。
//! - `request_media_id(bot, dialogue, data_source, q)`: 处理媒体类型回调，引导用户输入数字 ID。
//! - `request_confirmation(bot, dialogue, msg, data)`: 校验 ID、调用刮削接口预览标题简介并请求用户确认。
//! - `handle_request_confirmation(bot, dialogue, q, tuple)`: 处理确认/取消回调，写入 `media_requests` 与 `media` 表。
//! - `request_list(bot, msg)`: 处理 `/requestlist` 命令，校验管理员权限并导出所有求片记录为 CSV 文件。

use diesel::prelude::*;
use nya_core::{
    auth,
    clients::scraper,
    establish_connection,
    models::{media_request_status, MediaRequest, NewMediaRequest},
    schema::media_requests,
};
use teloxide::prelude::*;
use teloxide::types::{
    ChatKind, InlineKeyboardButton, InlineKeyboardMarkup, MediaKind, MessageKind,
};

use crate::state::{HandlerResult, MyDialogue, State};

pub async fn request_start(bot: Bot, dialogue: MyDialogue, msg: Message) -> HandlerResult {
    match msg.chat.kind {
        ChatKind::Public(_) => {
            let reply = bot.send_message(msg.chat.id, "请在私聊中使用此命令。").await?;
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            bot.delete_message(msg.chat.id, msg.id).await?;
            bot.delete_message(msg.chat.id, reply.id).await?;
        }
        _ => {
            let data_sources =
                ["TMDB", "BGM.TV"].map(|product| InlineKeyboardButton::callback(product, product));
            bot.send_message(msg.chat.id, "请选择您的数据来源")
                .reply_markup(InlineKeyboardMarkup::new([data_sources]))
                .await?;
            dialogue.update(State::WaitingRequestDatasource).await?;
        }
    }
    Ok(())
}

pub async fn request_media_type(
    bot: Bot,
    dialogue: MyDialogue,
    q: CallbackQuery,
) -> HandlerResult {
    if let Some(media_source) = &q.data {
        match media_source.as_str() {
            "TMDB" | "BGM.TV" => {
                let media_types = ["电影", "电视剧"]
                    .map(|product| InlineKeyboardButton::callback(product, product));
                bot.send_message(dialogue.chat_id(), "请选择您要请求的媒体类型")
                    .reply_markup(InlineKeyboardMarkup::new([media_types]))
                    .await?;
                let media_source = media_source.clone();
                dialogue
                    .update(State::WaitingRequestMediaType {
                        data_source: media_source,
                    })
                    .await?;
            }
            _ => {
                let error_reply = bot
                    .send_message(dialogue.chat_id(), "无效的数据来源，请重新选择。")
                    .await?;
                tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                bot.delete_message(dialogue.chat_id(), error_reply.id)
                    .await?;
            }
        }
    }
    Ok(())
}

pub async fn request_media_id(
    bot: Bot,
    dialogue: MyDialogue,
    data_source: String,
    q: CallbackQuery,
) -> HandlerResult {
    if let Some(media_type) = &q.data {
        match media_type.as_str() {
            "电影" | "电视剧" => {
                let media_type = media_type.clone();
                bot.send_message(
                    dialogue.chat_id(),
                    format!("请输入您要从 {} 请求的 {} ID: ", data_source, media_type),
                )
                .await?;
                dialogue
                    .update(State::WaitingRequestMediaID {
                        data_source,
                        media_type,
                    })
                    .await?;
            }
            _ => {
                bot.send_message(dialogue.chat_id(), "无效的媒体类型，请重新选择。")
                    .await?;
                return Ok(());
            }
        }
    }
    Ok(())
}

pub async fn request_confirmation(
    bot: Bot,
    dialogue: MyDialogue,
    msg: Message,
    data: (String, String),
) -> HandlerResult {
    if let MessageKind::Common(common) = msg.kind {
        match common.media_kind {
            MediaKind::Text(text) => {
                if text.text.chars().any(|c| !c.is_ascii_digit()) {
                    bot.send_message(msg.chat.id, "媒体ID应为纯数字，请重新输入。")
                        .await?;
                    return Ok(());
                }

                let loading_msg = bot.send_message(msg.chat.id, "正在获取媒体信息...").await?;

                let (api_source, api_media_type) = match data.0.as_str() {
                    "TMDB" => {
                        let media_type = match data.1.as_str() {
                            "电影" => "movie",
                            "电视剧" => "tv",
                            _ => {
                                bot.edit_message_text(
                                    msg.chat.id,
                                    loading_msg.id,
                                    "未知的媒体类型，请重新开始。",
                                )
                                .await?;
                                return Ok(());
                            }
                        };
                        ("tmdb", media_type)
                    }
                    "BGM.TV" => ("bgm", "subject"),
                    _ => {
                        bot.edit_message_text(
                            msg.chat.id,
                            loading_msg.id,
                            "未知的数据源，请重新开始。",
                        )
                        .await?;
                        return Ok(());
                    }
                };

                match scraper::scrape_media_info(api_source, api_media_type, &text.text).await {
                    Ok(media_info) => {
                        bot.delete_message(msg.chat.id, loading_msg.id).await.ok();

                        let media_link = match data.0.as_str() {
                            "TMDB" => match data.1.as_str() {
                                "电影" => format!("https://www.themoviedb.org/movie/{}", text.text),
                                "电视剧" => format!("https://www.themoviedb.org/tv/{}", text.text),
                                _ => format!(
                                    "https://www.themoviedb.org/{}/{}",
                                    api_media_type, text.text
                                ),
                            },
                            "BGM.TV" => format!("https://bgm.tv/subject/{}", text.text),
                            _ => format!("{}/{}", data.0, text.text),
                        };

                        let keyboard = InlineKeyboardMarkup::new(vec![
                            vec![InlineKeyboardButton::callback("确认", "confirm")],
                            vec![InlineKeyboardButton::callback("取消", "cancel")],
                        ]);

                        let confirmation_text = format!(
                            "您要请求的媒体信息：\n\n📺 标题：{}\n🔗 链接：{}\n📝 简介：{}\n\n请确认是否提交请求：",
                            media_info.title,
                            media_link,
                            if media_info.summary.is_empty() {
                                "暂无简介"
                            } else {
                                &media_info.summary
                            }
                        );

                        bot.send_message(msg.chat.id, confirmation_text)
                            .reply_markup(keyboard)
                            .await?;

                        dialogue
                            .update(State::WaitingRequestConfirmation {
                                data_source: data.0,
                                media_type: data.1,
                                media_id: text.text,
                            })
                            .await?;
                    }
                    Err(error) => {
                        bot.edit_message_text(
                            msg.chat.id,
                            loading_msg.id,
                            format!(
                                "获取媒体信息失败：{}\n\n请检查媒体ID是否正确，或稍后重试。",
                                error
                            ),
                        )
                        .await?;
                        dialogue.exit().await?;
                    }
                }
            }
            _ => {
                bot.send_message(msg.chat.id, "无效的ID，ID应为纯数字，请重新输入。")
                    .await?;
            }
        }
    }
    Ok(())
}

pub async fn handle_request_confirmation(
    bot: Bot,
    dialogue: MyDialogue,
    q: CallbackQuery,
    (data_source, media_type, media_id): (String, String, String),
) -> HandlerResult {
    if let Some(choice) = q.data {
        match choice.as_str() {
            "confirm" => {
                let request_user_id = dialogue.chat_id().0;
                let mut conn = establish_connection();

                let actual_source = match data_source.as_str() {
                    "TMDB" => match media_type.as_str() {
                        "电影" => "TMDB/MV".to_string(),
                        "电视剧" => "TMDB/TV".to_string(),
                        _ => data_source.clone(),
                    },
                    "BGM.TV" => data_source.clone(),
                    _ => data_source.clone(),
                };

                let existing_request = media_requests::table
                    .filter(media_requests::source.eq(&actual_source))
                    .filter(media_requests::media_id.eq(&media_id))
                    .select(MediaRequest::as_select())
                    .first(&mut conn)
                    .optional()?;

                if existing_request.is_some() {
                    bot.send_message(
                        dialogue.chat_id(),
                        "该媒体资源已经有人提交过请求了，请勿重复提交。",
                    )
                    .await?;
                    dialogue.exit().await?;
                    return Ok(());
                }

                let new_request = NewMediaRequest {
                    source: actual_source,
                    media_id: media_id.clone(),
                    request_user: request_user_id,
                    status: media_request_status::SUBMITTED,
                };

                diesel::insert_into(media_requests::table)
                    .values(&new_request)
                    .execute(&mut conn)?;

                let inserted_request: MediaRequest = media_requests::table
                    .filter(media_requests::source.eq(&new_request.source))
                    .filter(media_requests::media_id.eq(&new_request.media_id))
                    .filter(media_requests::request_user.eq(&new_request.request_user))
                    .order(media_requests::created_at.desc())
                    .first(&mut conn)?;

                let (api_source, api_media_type) = match data_source.as_str() {
                    "TMDB" => {
                        let media_type_api = match media_type.as_str() {
                            "电影" => "movie",
                            "电视剧" => "tv",
                            _ => "movie",
                        };
                        ("tmdb", media_type_api)
                    }
                    "BGM.TV" => ("bgm", "subject"),
                    _ => ("unknown", "unknown"),
                };

                if let Ok(media_info) =
                    scraper::scrape_media_info(api_source, api_media_type, &media_id).await
                {
                    if let Err(e) =
                        scraper::save_media_to_db(&mut conn, inserted_request.id, &media_info)
                    {
                        log::warn!("Failed to save media info to database: {:?}", e);
                    }
                }

                bot.send_message(
                    dialogue.chat_id(),
                    "请求已提交成功！我们会尽快处理您的请求。",
                )
                .await?;
                dialogue.exit().await?;
            }
            "cancel" => {
                bot.send_message(dialogue.chat_id(), "请求已取消。请重新开始请求流程。")
                    .await?;
                dialogue.update(State::Start).await?;
                request_start(bot, dialogue, q.message.unwrap()).await?;
            }
            _ => {
                bot.send_message(dialogue.chat_id(), "未知的选择，请重新开始请求流程。")
                    .await?;
                dialogue.update(State::Start).await?;
                request_start(bot, dialogue, q.message.unwrap()).await?;
            }
        }
    }
    Ok(())
}

pub async fn request_list(bot: Bot, msg: Message) -> HandlerResult {
    if let MessageKind::Common(common) = msg.kind {
        if let Some(user) = common.from {
            let is_admin = auth::check_admin(user.id.0 as i64);
            if !is_admin {
                bot.send_message(msg.chat.id, "抱歉，您没有权限使用这个命令。")
                    .await?;
                return Ok(());
            }

            let mut conn = establish_connection();
            let requests = media_requests::table.load::<MediaRequest>(&mut conn)?;

            if requests.is_empty() {
                bot.send_message(msg.chat.id, "当前没有任何媒体请求。")
                    .await?;
                return Ok(());
            }

            let mut csv_content =
                "ID,Source,Media ID,Request User,Status,Created At,Updated At\n".to_string();
            for request in &requests {
                let status_text = match request.status {
                    0 => "已提交",
                    1 => "已入库",
                    2 => "被取消",
                    3 => "不符合规范",
                    _ => "未知状态",
                };
                csv_content.push_str(&format!(
                    "{},{},{},{},{},{},{}\n",
                    request.id,
                    request.source,
                    request.media_id,
                    request.request_user,
                    status_text,
                    request.created_at,
                    request.updated_at
                ));
            }

            let file_name = format!(
                "media_requests_{}.csv",
                chrono::Utc::now().format("%Y%m%d_%H%M%S")
            );
            let temp_file_path = format!("/tmp/{}", file_name);

            std::fs::write(&temp_file_path, csv_content)?;

            let file = teloxide::types::InputFile::file(&temp_file_path);
            bot.send_document(msg.chat.id, file)
                .caption(format!("所有媒体请求列表 (共 {} 条记录)", requests.len()))
                .await?;

            std::fs::remove_file(&temp_file_path).ok();
        }
    }
    Ok(())
}
