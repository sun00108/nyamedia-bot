//! Telegram Bot 处理器路由装配模块。
//!
//! 本文件汇总了按领域拆分的子处理器模块，并通过 `dptree` 组装完整的消息与回调查询分发树。
//!
//! 导出的模块与函数：
//! - `misc`: 通用命令与群聊反刷屏/管理辅助命令处理器。
//! - `user`: 用户注册、密码重置与删号确认处理器。
//! - `request`: 媒体求片状态机交互与管理员求片清单导出处理器。
//! - `schema()`: 构建并返回完整的 Teloxide `UpdateHandler` 分发树。

pub mod misc;
pub mod request;
pub mod user;

use teloxide::{
    dispatching::{dialogue, dialogue::InMemStorage, UpdateHandler},
    prelude::*,
};

use crate::state::{Command, State};

/// 构建 Bot 消息与回调查询的完整分发路由树
pub fn schema() -> UpdateHandler<Box<dyn std::error::Error + Send + Sync + 'static>> {
    use dptree::case;

    let command_handler = teloxide::filter_command::<Command, _>()
        .branch(case![Command::Help].endpoint(misc::help))
        .branch(case![Command::CheckIn].endpoint(misc::check_in))
        .branch(case![Command::CheckOut].endpoint(misc::check_out))
        .branch(case![Command::NyaUpload].endpoint(misc::nya_upload))
        .branch(case![Command::ChatID].endpoint(misc::chat_id))
        .branch(case![Command::Register].endpoint(user::register_start))
        .branch(case![Command::PasswordReset].endpoint(user::password_reset))
        .branch(case![Command::Request].endpoint(request::request_start))
        .branch(case![Command::DeleteUser].endpoint(user::delete_user_start))
        .branch(case![Command::Cancel].endpoint(misc::cancel))
        .branch(case![Command::RequestList].endpoint(request::request_list));

    let message_handler = Update::filter_message()
        .branch(command_handler)
        .branch(case![State::WaitingRegistrationUsername].endpoint(user::register_username))
        .branch(
            case![State::WaitingRequestMediaID {
                data_source,
                media_type
            }]
            .endpoint(request::request_confirmation),
        )
        .branch(case![State::WaitingDeleteConfirmation].endpoint(user::delete_user_confirm))
        .branch(dptree::endpoint(misc::invalid_state));

    let callback_query_handler = Update::filter_callback_query()
        .branch(case![State::WaitingRequestDatasource].endpoint(request::request_media_type))
        .branch(
            case![State::WaitingRequestMediaType { data_source }]
                .endpoint(request::request_media_id),
        )
        .branch(
            case![State::WaitingRequestConfirmation {
                data_source,
                media_type,
                media_id
            }]
            .endpoint(request::handle_request_confirmation),
        );

    dialogue::enter::<Update, InMemStorage<State>, State, _>()
        .branch(message_handler)
        .branch(callback_query_handler)
}
