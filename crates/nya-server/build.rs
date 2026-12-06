//! `nya-server` 前端构建脚本。
//!
//! 本构建脚本仅在编译 `nya-server`（以及依赖它的 `bot` / `webhook`）时执行，
//! 负责在 `../../web` 目录中自动安装依赖并构建 React WebUI 静态资源到 `../../static`。
//! 设置环境变量 `SKIP_FRONTEND_BUILD=1` 可跳过前端构建。
//!
//! 提供的函数：
//! - `main()`: 检查环境变量与 Node.js 环境，执行 `npm install` 和 `npm run build` 并透传 `VITE_*` 环境变量。

use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    let web_dir = Path::new("../../web");
    println!("cargo:rerun-if-changed=../../web/");

    if env::var("SKIP_FRONTEND_BUILD").is_ok() {
        println!("cargo:warning=SKIP_FRONTEND_BUILD is set, skipping frontend build");
        return;
    }

    if !web_dir.exists() {
        println!("cargo:warning=web directory not found, skipping frontend build");
        return;
    }

    if !web_dir.join("package.json").exists() {
        println!("cargo:warning=web/package.json not found, skipping frontend build");
        return;
    }

    let node_check = Command::new("node").args(["--version"]).output();
    if node_check.is_err() {
        println!(
            "cargo:warning=Node.js not found, skipping frontend build. Please install Node.js to build the web frontend."
        );
        return;
    }

    println!("cargo:warning=Installing frontend dependencies...");
    let npm_install = Command::new("npm")
        .args(["install"])
        .current_dir(web_dir)
        .output()
        .expect("Failed to run npm install");

    if !npm_install.status.success() {
        panic!(
            "npm install failed: {}",
            String::from_utf8_lossy(&npm_install.stderr)
        );
    }

    println!("cargo:warning=Building frontend...");
    let mut npm_build = Command::new("npm");
    npm_build.args(["run", "build"]).current_dir(web_dir);

    for (key, value) in env::vars() {
        if key.starts_with("VITE_") {
            npm_build.env(key, value);
        }
    }

    let npm_build = npm_build.output().expect("Failed to run npm build");
    if !npm_build.status.success() {
        panic!(
            "Frontend build failed: {}",
            String::from_utf8_lossy(&npm_build.stderr)
        );
    }

    println!("cargo:warning=Frontend build completed successfully");
}
