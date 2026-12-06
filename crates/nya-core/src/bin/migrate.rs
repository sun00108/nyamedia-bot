//! 独立数据库迁移与备份命令行工具（`migrate`）。
//!
//! 本文件提供运维侧直接操作 SQLite 迁移与备份的 CLI 入口，仅依赖 `nya-core`，
//! 无需编译 Web 服务、前端或 Telegram Bot。
//!
//! 提供的函数：
//! - `main()`: 解析子命令（`status` / `run` / `run-with-backup` / `backup`）并调用 `nya_core::database`。
//! - `print_usage()`: 打印命令行帮助信息。

use dotenvy::dotenv;
use nya_core::database;
use std::env;

fn main() {
    dotenv().expect(".env file not found");
    database::init_logger();

    let args: Vec<String> = env::args().collect();

    if args.len() > 1 {
        match args[1].as_str() {
            "status" => match database::get_migration_status() {
                Ok(migrations) => {
                    println!("已应用的迁移:");
                    for migration in migrations {
                        println!("  - {}", migration);
                    }
                }
                Err(e) => {
                    eprintln!("获取迁移状态失败: {}", e);
                    std::process::exit(1);
                }
            },
            "run" => match database::run_migrations() {
                Ok(()) => println!("迁移执行成功"),
                Err(e) => {
                    eprintln!("迁移执行失败: {}", e);
                    std::process::exit(1);
                }
            },
            "run-with-backup" => match database::run_migrations_with_backup() {
                Ok(()) => println!("迁移执行成功（已创建备份）"),
                Err(e) => {
                    eprintln!("迁移执行失败: {}", e);
                    std::process::exit(1);
                }
            },
            "backup" => match database::backup_database() {
                Ok(backup_path) => println!("数据库备份成功: {}", backup_path),
                Err(e) => {
                    eprintln!("数据库备份失败: {}", e);
                    std::process::exit(1);
                }
            },
            _ => {
                print_usage();
                std::process::exit(1);
            }
        }
    } else {
        print_usage();
    }
}

fn print_usage() {
    println!("用法: migrate <command>");
    println!();
    println!("命令:");
    println!("  status           - 显示已应用的迁移状态");
    println!("  run              - 运行待处理的迁移");
    println!("  run-with-backup  - 运行迁移前先备份数据库");
    println!("  backup           - 仅备份数据库");
}
