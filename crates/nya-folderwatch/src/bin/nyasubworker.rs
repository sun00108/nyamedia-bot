//! FolderWatch 媒体整理命令行入口（`nyasubworker`）。
//!
//! 本文件作为 `nyasubworker` 可执行程序的入口，负责解析配置文件路径参数，
//! 依次执行配置加载、目录规则更新（含 TMDB 匹配）、配置保存与媒体文件自动归档。
//!
//! 提供的函数：
//! - `main()`: 解析命令行参数（默认 `config.toml`）并驱动 `nya_folderwatch::config` 与 `organizer`。

use std::env;
use std::error::Error;

use nya_folderwatch::config::{load_config, save_config};
use nya_folderwatch::organizer::{process_files, update_rules};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    let config_path = if args.len() > 1 {
        &args[1]
    } else {
        "config.toml"
    };

    println!("Using config file: {}", config_path);

    let mut config = load_config(config_path)?;
    update_rules(&mut config).await?;
    save_config(&config, config_path)?;
    process_files(&config)?;
    Ok(())
}
