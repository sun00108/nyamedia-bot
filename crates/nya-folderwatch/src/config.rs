//! FolderWatch 配置文件定义与 TOML 读写模块。
//!
//! 本文件定义了媒体归档工具所需的全局配置结构体与单目录归档规则结构体，
//! 并负责从磁盘加载和持久化 TOML 配置文件。
//!
//! 提供的结构体与函数：
//! - `Config`: 全局配置（源目录 `source_dir`、TMDB API Key 及归档规则列表 `rules`）。
//! - `ArchiveRule`: 单个媒体目录的归档规则（目录名、中文名、目标目录、回退正则、媒体类型、年份）。
//! - `load_config(path)`: 读取并校验 TOML 配置文件，文件不存在时生成默认模板。
//! - `save_config(config, path)`: 将更新后的配置序列化并写回 TOML 文件。

use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fs;

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Config {
    pub source_dir: String,
    pub tmdb_api_key: String,
    #[serde(default)]
    pub rules: Vec<ArchiveRule>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct ArchiveRule {
    pub folder_name: String,
    pub chinese_name: String,
    pub target_dir: String,
    pub pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
}

/// 加载并校验 TOML 配置文件
pub fn load_config(path: &str) -> Result<Config, Box<dyn Error>> {
    let content = fs::read_to_string(path).unwrap_or_else(|_| {
        println!("Config file not found. Creating a new one.");
        String::from("source_dir = \"\"\ntmdb_api_key = \"\"\n")
    });
    let config: Config = toml::from_str(&content)?;
    if config.source_dir.is_empty() {
        return Err("source_dir cannot be empty".into());
    }
    Ok(config)
}

/// 保存配置到 TOML 文件
pub fn save_config(config: &Config, path: &str) -> Result<(), Box<dyn Error>> {
    let content = toml::to_string(config)?;
    fs::write(path, content)?;
    println!("Config saved to: {}", path);
    Ok(())
}
