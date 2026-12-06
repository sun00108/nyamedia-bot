//! `namenya` 电影快速归纳整理命令行入口。
//!
//! 本文件作为 `namenya` 可执行程序的入口，负责加载 `.env` 环境变量、解析命令行参数
//! （源目录、可选输出目录、`--dry-run` 预览模式、TMDB Token/API Key），
//! 并调用 `nya_folderwatch::namenya::run_namenya` 执行电影批量重命名、按语言分类与杂项文件清理。
//!
//! 提供的函数：
//! - `main()`: 异步命令行主入口。
//! - `parse_cli_args(args)`: 解析 CLI 参数并构造 `NamenyaOptions`。
//! - `print_usage()`: 打印命令行使用帮助信息。

use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process;

use nya_folderwatch::namenya::{run_namenya, NamenyaOptions, TmdbAuth};

fn print_usage() {
    println!(
        r#"namenya - 快速电影格式化重命名与语言归纳工具

用法:
  namenya <源目录> [选项]

选项:
  -o, --output <目录>        输出根目录（默认与源目录相同，在其下创建 movie_CN/movie_KR/movie_JP/movie_US）
  -n, --dry-run              仅预览整理计划，不实际移动或删除文件
  --tmdb-token <TOKEN>       TMDB v4 Bearer Access Token（默认读取环境变量 TMDB_ACCESS_TOKEN）
  --tmdb-api-key <KEY>       TMDB v3 API Key（默认读取环境变量 TMDB_API_KEY）
  -h, --help                 显示本帮助信息

示例:
  namenya /data/DouBan.Top.250 --dry-run
  namenya /data/DouBan.Top.250
  TMDB_ACCESS_TOKEN=xxx namenya /data/DouBan.Top.250 -o /data/movies"#
    );
}

fn parse_cli_args(args: &[String]) -> Result<Option<NamenyaOptions>, String> {
    if args.len() <= 1 {
        return Ok(None);
    }

    let mut source_dir: Option<PathBuf> = None;
    let mut output_dir: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut tmdb_token: Option<String> = None;
    let mut tmdb_api_key: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(None),
            "-n" | "--dry-run" => {
                dry_run = true;
            }
            "-o" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err("缺少 -o/--output 的目录参数".to_string());
                }
                output_dir = Some(PathBuf::from(&args[i]));
            }
            "--tmdb-token" => {
                i += 1;
                if i >= args.len() {
                    return Err("缺少 --tmdb-token 的值".to_string());
                }
                tmdb_token = Some(args[i].clone());
            }
            "--tmdb-api-key" => {
                i += 1;
                if i >= args.len() {
                    return Err("缺少 --tmdb-api-key 的值".to_string());
                }
                tmdb_api_key = Some(args[i].clone());
            }
            arg if arg.starts_with('-') => {
                return Err(format!("未知选项: {}", arg));
            }
            positional => {
                if source_dir.is_some() {
                    return Err(format!("多余的位置参数: {}", positional));
                }
                source_dir = Some(PathBuf::from(positional));
            }
        }
        i += 1;
    }

    let Some(source_dir) = source_dir else {
        return Err("请提供源目录路径".to_string());
    };

    let output_dir = output_dir.unwrap_or_else(|| source_dir.clone());
    let tmdb_auth = if let Some(token) = tmdb_token.filter(|s| !s.trim().is_empty()) {
        TmdbAuth::BearerToken(token)
    } else if let Some(key) = tmdb_api_key.filter(|s| !s.trim().is_empty()) {
        TmdbAuth::ApiKey(key)
    } else {
        TmdbAuth::from_env()
    };

    Ok(Some(NamenyaOptions {
        source_dir,
        output_dir,
        dry_run,
        tmdb_auth,
    }))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // 自动加载当前目录或工作区中的 .env（若不存在则静默忽略）
    dotenvy::dotenv().ok();

    let args: Vec<String> = env::args().collect();
    let options = match parse_cli_args(&args) {
        Ok(Some(opts)) => opts,
        Ok(None) => {
            print_usage();
            return Ok(());
        }
        Err(err) => {
            eprintln!("参数错误: {}\n", err);
            print_usage();
            process::exit(2);
        }
    };

    run_namenya(&options).await?;
    Ok(())
}
