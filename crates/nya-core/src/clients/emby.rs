//! Emby 媒体服务器 API 客户端模块。
//!
//! 本文件统一封装了对 Emby Server 的用户生命周期管理请求（依赖环境变量 `EMBY_URL`、
//! `EMBY_TOKEN`、`EMBY_COPY_FROM_USER_ID`）。
//!
//! 提供的函数：
//! - `register_user(username)`: 在 Emby 中创建新用户并复制模板用户策略，返回新用户的 Emby ID。
//! - `reset_password(user_id)`: 将指定 Emby 用户的密码重置为空。
//! - `delete_user(user_id)`: 从 Emby 服务器永久删除指定用户。

use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::env;

#[derive(Serialize)]
struct EmbyRegisterPayload {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "CopyFromUserId")]
    copy_from_user_id: String,
    #[serde(rename = "UserCopyOptions")]
    user_copy_options: Vec<String>,
}

#[derive(Deserialize)]
struct EmbyUserDto {
    #[serde(rename = "Id")]
    id: String,
}

/// 在 Emby 创建新用户并返回 Emby User ID
pub async fn register_user(username: String) -> Result<String, String> {
    let client = Client::new();
    let emby_url = env::var("EMBY_URL").expect("EMBY_URL must be set");
    let copy_from_user_id =
        env::var("EMBY_COPY_FROM_USER_ID").expect("EMBY_COPY_FROM_USER_ID must be set");
    let emby_token = env::var("EMBY_TOKEN").expect("EMBY_TOKEN must be set");

    let user = EmbyRegisterPayload {
        name: username,
        copy_from_user_id,
        user_copy_options: vec!["UserPolicy".to_string()],
    };

    let res = client
        .post(format!("{}/Users/New", emby_url))
        .json(&user)
        .header("X-Emby-Token", emby_token)
        .send()
        .await
        .map_err(|_| "请联系管理员。[Error: Emby API]".to_string())?;

    if res.status().is_success() {
        let user_dto: EmbyUserDto = res
            .json()
            .await
            .map_err(|_| "请联系管理员。[Error: Parsing JSON]".to_string())?;
        Ok(user_dto.id)
    } else {
        let error_message = res
            .text()
            .await
            .map_err(|_| "请联系管理员。[Error: res.text]".to_string())?;
        Err(error_message)
    }
}

/// 将指定 Emby 用户的密码重置为空
pub async fn reset_password(user_id: &str) -> Result<(), String> {
    let client = Client::new();
    let emby_url = env::var("EMBY_URL").expect("EMBY_URL must be set");
    let emby_token = env::var("EMBY_TOKEN").expect("EMBY_TOKEN must be set");

    let password_payload = serde_json::json!({
        "ResetPassword": true
    });

    let res = client
        .post(format!("{}/Users/{}/Password", emby_url, user_id))
        .json(&password_payload)
        .header("X-Emby-Token", emby_token)
        .send()
        .await
        .map_err(|_| "请联系管理员。[Error: Emby API]".to_string())?;

    if res.status().is_success() {
        Ok(())
    } else {
        let error_message = res
            .text()
            .await
            .map_err(|_| "请联系管理员。[Error: res.text]".to_string())?;
        Err(error_message)
    }
}

/// 删除指定 Emby 用户
pub async fn delete_user(user_id: &str) -> Result<(), String> {
    let client = Client::new();
    let emby_url = env::var("EMBY_URL").expect("EMBY_URL must be set");
    let emby_token = env::var("EMBY_TOKEN").expect("EMBY_TOKEN must be set");

    let res = client
        .delete(format!("{}/Users/{}", emby_url, user_id))
        .header("X-Emby-Token", emby_token)
        .send()
        .await
        .map_err(|_| "请联系管理员。[Error: Emby API]".to_string())?;

    if res.status().is_success() {
        Ok(())
    } else {
        let error_message = res
            .text()
            .await
            .map_err(|_| "请联系管理员。[Error: res.text]".to_string())?;
        Err(error_message)
    }
}
