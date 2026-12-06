//! Diesel 数据库表结构（Schema）定义文件。
//!
//! 本文件由 Diesel CLI 根据 `migrations/` 自动生成，声明了 SQLite 中各表的字段、
//! 主键及表间外键关联关系。
//!
//! 包含的表定义：
//! - `cli_login_challenges`: CLI 登录挑战表。
//! - `media_upload_requests`: 媒体上传请求表。
//! - `media`: 刮削媒体元数据表。
//! - `media_requests`: 用户求片请求表。
//! - `telegram_users`: Telegram 与 Emby 用户映射表。

// @generated automatically by Diesel CLI.

diesel::table! {
    cli_login_challenges (id) {
        id -> Integer,
        state -> Text,
        client_id -> Text,
        status -> Text,
        source -> Nullable<Text>,
        telegram_user_id -> Nullable<BigInt>,
        telegram_username -> Nullable<Text>,
        authorization_code_jti -> Nullable<Text>,
        request_ip -> Nullable<Text>,
        completed_ip -> Nullable<Text>,
        user_agent -> Nullable<Text>,
        created_at -> Text,
        completed_at -> Nullable<Text>,
        expires_at -> Text,
        consumed_at -> Nullable<Text>,
    }
}

diesel::table! {
    media_upload_requests (id) {
        id -> Integer,
        media_request_id -> Integer,
        request_user -> BigInt,
        request_code -> Text,
        media_title -> Text,
        season -> Nullable<Integer>,
        episode -> Nullable<Integer>,
        target_path -> Text,
        status -> Text,
        uploaded_file_name -> Nullable<Text>,
        created_at -> Text,
        completed_at -> Nullable<Text>,
    }
}

diesel::table! {
    media (id) {
        id -> Integer,
        media_request_id -> Integer,
        title -> Text,
        summary -> Nullable<Text>,
        poster -> Nullable<Text>,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    media_requests (id) {
        id -> Integer,
        source -> Text,
        media_id -> Text,
        request_user -> BigInt,
        status -> Integer,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::table! {
    telegram_users (id) {
        id -> Integer,
        telegram_id -> BigInt,
        username -> Text,
        admin -> Bool,
        emby_user_id -> Nullable<Text>,
    }
}

diesel::joinable!(media -> media_requests (media_request_id));
diesel::joinable!(media_upload_requests -> media_requests (media_request_id));

diesel::allow_tables_to_appear_in_same_query!(
    cli_login_challenges,
    media,
    media_upload_requests,
    media_requests,
    telegram_users,
);
