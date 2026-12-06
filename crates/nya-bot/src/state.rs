//! Telegram Bot 对话状态机与指令定义模块。
//!
//! 本文件集中定义了 Bot 使用的对话状态、支持的斜杠命令以及处理器共享类型别名。
//!
//! 提供的类型：
//! - `MyDialogue`: 基于内存存储（`InMemStorage<State>`）的 Teloxide 对话句柄类型别名。
//! - `HandlerResult`: Bot 处理器统一返回结果类型别名。
//! - `State`: 用户对话状态枚举（初始、等待注册用户名、等待求片数据源/类型/ID/确认、等待删号确认）。
//! - `Command`: Bot 支持的所有斜杠命令枚举（`/help`、`/register`、`/request`、`/requestlist` 等）。

use teloxide::{
    dispatching::dialogue::{Dialogue, InMemStorage},
    utils::command::BotCommands,
};

pub type MyDialogue = Dialogue<State, InMemStorage<State>>;
pub type HandlerResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Start,
    WaitingRegistrationUsername,
    WaitingRequestDatasource,
    WaitingRequestMediaType {
        data_source: String,
    },
    WaitingRequestMediaID {
        data_source: String,
        media_type: String,
    },
    WaitingRequestConfirmation {
        data_source: String,
        media_type: String,
        media_id: String,
    },
    WaitingDeleteConfirmation,
}

#[derive(BotCommands, Clone)]
#[command(rename_rule = "lowercase")]
pub enum Command {
    /// Display this text.
    Help,
    /// NOOOOOO Check In,
    CheckIn,
    /// NOOOOOO Check Out,
    CheckOut,
    /// Start the purchase procedure.
    Start,
    /// Check the Chat ID,
    ChatID,
    /// Register a new user.
    Register,
    /// Request a password reset.
    PasswordReset,
    /// Delete user account
    DeleteUser,
    /// Request a new media,
    Request,
    /// Cancel the operation.
    Cancel,
    /// List all media requests.
    RequestList,
    /// Delete /nyaupload command message immediately.
    NyaUpload,
}
