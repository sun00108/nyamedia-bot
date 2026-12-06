//! Telegram 用户鉴权与数据访问模块。
//!
//! 本文件封装了对 `telegram_users` 表的增删查操作，供 Bot 和服务端验证用户身份与管理员权限。
//!
//! 提供的函数：
//! - `check_admin(tg_id)`: 检查指定 Telegram ID 是否为管理员。
//! - `check_registered(tg_id)`: 检查指定 Telegram ID 是否已完成注册。
//! - `register(telegram_id, username, emby_user_id)`: 将新注册的 Telegram 与 Emby 账户写入数据库。
//! - `delete_user(tg_id)`: 从数据库删除指定 Telegram 用户记录。
//! - `get_emby_id(tg_id)`: 查询指定 Telegram 用户绑定的 Emby 用户 ID。
//! - `get_username(tg_id)`: 查询指定 Telegram 用户注册时填写的用户名。

use crate::establish_connection;
use crate::models::{NewTelegramUser, TelegramUser};
use diesel::prelude::*;

pub fn check_admin(tg_id: i64) -> bool {
    use crate::schema::telegram_users::dsl::*;
    let conn = &mut establish_connection();
    let results = telegram_users
        .filter(telegram_id.eq(tg_id))
        .limit(1)
        .load::<TelegramUser>(conn)
        .expect("Error loading users");
    if !results.is_empty() {
        return results[0].admin;
    }
    false
}

pub fn check_registered(tg_id: i64) -> bool {
    use crate::schema::telegram_users::dsl::*;
    let conn = &mut establish_connection();
    let results = telegram_users
        .filter(telegram_id.eq(tg_id))
        .limit(1)
        .load::<TelegramUser>(conn)
        .expect("Error loading users");
    !results.is_empty()
}

pub fn register(telegram_id: i64, username: String, emby_user_id: String) {
    use crate::schema::telegram_users;
    let conn = &mut establish_connection();
    let new_user = NewTelegramUser {
        telegram_id,
        username,
        emby_user_id,
    };
    diesel::insert_into(telegram_users::table)
        .values(&new_user)
        .execute(conn)
        .expect("Error registering user");
}

pub fn delete_user(tg_id: i64) -> Result<(), String> {
    use crate::schema::telegram_users::dsl::*;
    let conn = &mut establish_connection();
    let deleted = diesel::delete(telegram_users.filter(telegram_id.eq(tg_id)))
        .execute(conn)
        .map_err(|_| "数据库操作失败，请联系管理员。".to_string())?;

    if deleted > 0 {
        Ok(())
    } else {
        Err("找不到用户记录，可能已经被删除。".to_string())
    }
}

pub fn get_emby_id(tg_id: i64) -> String {
    use crate::schema::telegram_users::dsl::*;
    let conn = &mut establish_connection();
    let results = telegram_users
        .filter(telegram_id.eq(tg_id))
        .limit(1)
        .load::<TelegramUser>(conn)
        .expect("Error loading users");
    if !results.is_empty() {
        return results[0].emby_user_id.clone().unwrap_or_default();
    }
    String::new()
}

pub fn get_username(tg_id: i64) -> String {
    use crate::schema::telegram_users::dsl::*;
    let conn = &mut establish_connection();
    let results = telegram_users
        .filter(telegram_id.eq(tg_id))
        .limit(1)
        .load::<TelegramUser>(conn)
        .expect("Error loading users");
    if !results.is_empty() {
        return results[0].username.clone();
    }
    String::new()
}
