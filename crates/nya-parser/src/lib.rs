//! `nya-parser` 媒体文件名解析库入口。
//!
//! 本 crate 零数据库与网络依赖，仅依赖 `regex` 与 `serde`，专注于从影视剧文件名或目录名中
//! 提取片名、季/集、年份、分辨率、来源、视频/音频编码、发布组与格式等结构化字段。
//!
//! 导出的模块与符号：
//! - `media_parser`: 核心「剥洋葱 + 锚点截断」解析算法模块。
//! - `MediaKind` / `ParsedMediaName`: 媒体类型枚举与结构化解析结果结构体。
//! - `parse_media_name(input)`: 解析单个文件名或目录名。
//! - `is_known_media_extension(ext)`: 判断扩展名是否属于已知媒体/字幕容器格式。

pub mod media_parser;

pub use media_parser::{
    is_known_media_extension, parse_media_name, MediaKind, ParsedMediaName,
};
