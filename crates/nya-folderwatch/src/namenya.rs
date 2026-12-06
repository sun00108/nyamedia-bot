//! `namenya` 快速电影归纳整理核心模块。
//!
//! 本文件基于 `nya-parser` 对源目录下的电影文件夹进行结构化解析，调用 TMDB 搜索 API 获取影片中文名与
//! 原始语言（`original_language`），将电影按原语言归类至同一输出根目录下的
//! `movie_CN`（华语）/ `movie_KR`（韩语）/ `movie_JP`（日语）/ `movie_US`（欧美托底），
//! 并将目录与主视频文件重命名为 `电影名 (年份)/电影名.格式`，同时清理文件夹下的 `.nfo`、`.jpg` 等其他文件。
//!
//! 提供的公开类型与函数：
//! - `TmdbAuth`: TMDB 鉴权配置枚举（支持 `BearerToken`、`ApiKey` 或无鉴权托底）。
//! - `MovieRegion`: 电影语言分类枚举及目录名映射（`from_original_language`、`dir_name`、`is_category_dir_name`）。
//! - `TmdbMovieMeta`: 从 TMDB 提取的电影元数据（中文标题、原始语言、上映年份）。
//! - `NamenyaOptions`: 批量整理运行配置（源目录、输出根目录、`dry_run`、TMDB 鉴权）。
//! - `OrganizeSummary`: 整理执行后的统计汇总信息。
//! - `FolderOutcome`: 单个电影文件夹的处理结果枚举。
//! - `is_video_extension(ext)`: 判断扩展名是否为常见视频容器格式。
//! - `sanitize_filename(name)`: 清理文件名/目录名中的非法路径字符。
//! - `build_search_candidates(parsed)`: 基于解析结果生成按命中率排序的 TMDB 搜索候选词。
//! - `resolve_movie_title(meta, parsed)`: 结合 TMDB 中文译名与本地解析结果确定最终规范中文片名。
//! - `format_movie_folder_name(title, year)`: 格式化目标电影文件夹名（`电影名 (年份)`）。
//! - `query_tmdb_movie(client, parsed, auth)`: 调用 TMDB 搜索接口获取电影中文名、原语言与年份。
//! - `organize_movie_folder(folder_path, output_root, meta, parsed, dry_run)`: 整理单个电影文件夹并清理杂项文件。
//! - `run_namenya(options)`: 扫描源目录并批量执行电影快速归纳整理。

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use nya_parser::{parse_media_name, ParsedMediaName};
use reqwest::Client;
use serde::Deserialize;

/// 支持保留的视频文件扩展名（不含字幕、nfo、图片等非视频文件）
const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "ts", "m2ts", "rmvb", "mpg", "mpeg",
    "iso", "vob",
];

/// TMDB 鉴权方式
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TmdbAuth {
    /// TMDB v4 Read Access Token（推荐，使用 `Authorization: Bearer <token>`）
    BearerToken(String),
    /// TMDB v3 API Key（使用 `?api_key=<key>`）
    ApiKey(String),
    /// 未配置鉴权（将跳过 TMDB 查询，使用本地解析名 + 欧美托底）
    None,
}

impl TmdbAuth {
    /// 按优先级从环境变量读取 TMDB 鉴权信息：`TMDB_ACCESS_TOKEN` -> `TMDB_API_KEY`
    pub fn from_env() -> Self {
        if let Ok(token) = env::var("TMDB_ACCESS_TOKEN") {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                return Self::BearerToken(trimmed.to_string());
            }
        }
        if let Ok(key) = env::var("TMDB_API_KEY") {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                return Self::ApiKey(trimmed.to_string());
            }
        }
        Self::None
    }

    pub fn is_configured(&self) -> bool {
        !matches!(self, Self::None)
    }
}

/// 电影语言分类目录（华语 / 韩国 / 日本 / 欧美托底）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovieRegion {
    Cn,
    Kr,
    Jp,
    Us,
}

impl MovieRegion {
    /// 根据 TMDB 的 `original_language` 判定语言分类。
    ///
    /// 仅在明确获取到中文（`zh` / `cn` / `zh-*`）、韩语（`ko` / `ko-*`）、
    /// 日语（`ja` / `ja-*`）时归入对应目录，其余情况统一以 `movie_US` 托底。
    pub fn from_original_language(lang: Option<&str>) -> Self {
        let Some(raw) = lang else {
            return Self::Us;
        };
        let normalized = raw.trim().to_ascii_lowercase();
        if normalized == "zh"
            || normalized == "cn"
            || normalized.starts_with("zh-")
            || normalized.starts_with("zh_")
        {
            Self::Cn
        } else if normalized == "ko"
            || normalized.starts_with("ko-")
            || normalized.starts_with("ko_")
        {
            Self::Kr
        } else if normalized == "ja"
            || normalized.starts_with("ja-")
            || normalized.starts_with("ja_")
        {
            Self::Jp
        } else {
            Self::Us
        }
    }

    /// 对应的目标语言目录名
    pub fn dir_name(self) -> &'static str {
        match self {
            Self::Cn => "movie_CN",
            Self::Kr => "movie_KR",
            Self::Jp => "movie_JP",
            Self::Us => "movie_US",
        }
    }

    /// 判断目录名是否为本工具生成的语言分类目录（用于扫描时跳过）
    pub fn is_category_dir_name(name: &str) -> bool {
        matches!(name, "movie_CN" | "movie_KR" | "movie_JP" | "movie_US")
    }
}

/// TMDB 电影搜索返回的精简元数据
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TmdbMovieMeta {
    pub title: String,
    pub original_language: Option<String>,
    pub release_year: Option<u32>,
}

/// `namenya` 运行选项
#[derive(Debug, Clone)]
pub struct NamenyaOptions {
    pub source_dir: PathBuf,
    pub output_dir: PathBuf,
    pub dry_run: bool,
    pub tmdb_auth: TmdbAuth,
}

/// 批量整理统计信息
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OrganizeSummary {
    pub processed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub tmdb_matched: usize,
    pub tmdb_fallback: usize,
}

/// 单个电影文件夹的处理结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderOutcome {
    Organized {
        region: MovieRegion,
        target_dir: PathBuf,
        moved_videos: usize,
        removed_others: usize,
    },
    Skipped(String),
}

#[derive(Debug, Deserialize)]
struct TmdbSearchResponse {
    #[serde(default)]
    results: Vec<TmdbMovieResult>,
}

#[derive(Debug, Deserialize)]
struct TmdbMovieResult {
    title: Option<String>,
    original_title: Option<String>,
    original_language: Option<String>,
    release_date: Option<String>,
}

/// 判断扩展名是否为常见视频容器格式（不含点号）
pub fn is_video_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    VIDEO_EXTENSIONS.contains(&lower.as_str())
}

/// 清理电影名中的非法文件系统字符，确保跨平台目录与文件名安全
pub fn sanitize_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            ':' => out.push('：'),
            '/' | '\\' | '*' | '?' | '"' | '<' | '>' | '|' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    cleaned.trim_matches('.').trim().to_string()
}

/// 生成目标电影目录名：`电影名 (年份)`（若无年份则仅返回 `电影名`）
pub fn format_movie_folder_name(title: &str, year: Option<u32>) -> String {
    let safe_title = sanitize_filename(title);
    match year {
        Some(y) => format!("{} ({})", safe_title, y),
        None => safe_title,
    }
}

/// 基于 `ParsedMediaName` 生成增强版 TMDB 搜索候选片名列表
pub fn build_search_candidates(parsed: &ParsedMediaName) -> Vec<String> {
    let mut candidates = Vec::new();
    let mut push_unique = |s: String| {
        let trimmed = s.trim().to_string();
        if !trimmed.is_empty() && !candidates.contains(&trimmed) {
            candidates.push(trimmed);
        }
    };

    for base in parsed.search_candidates() {
        push_unique(base.clone());

        // 剥离末尾常见剪辑/版本标签（如 Butterfly Effect DC -> Butterfly Effect）
        if let Some(stripped) = strip_edition_suffix(&base) {
            push_unique(stripped);
        }

        // 拆分 AKA 别名（如 Sseo-ni AKA Sunny -> Sunny / Sseo-ni）
        let lower = base.to_ascii_lowercase();
        if let Some(idx) = lower.find(" aka ") {
            let left = base[..idx].trim().to_string();
            let right = base[idx + 5..].trim().to_string();
            if !right.is_empty() {
                if let Some(stripped) = strip_edition_suffix(&right) {
                    push_unique(stripped);
                }
                push_unique(right);
            }
            if !left.is_empty() {
                push_unique(left);
            }
        }
    }

    candidates
}

fn strip_edition_suffix(s: &str) -> Option<String> {
    const SUFFIXES: &[&str] = &[
        "director's cut",
        "directors cut",
        "extended cut",
        "extended",
        "uncut",
        "unrated",
        "remastered",
        "theatrical",
        "dc",
        "cc",
    ];
    let trimmed = s.trim();
    let lower = trimmed.to_ascii_lowercase();
    for suffix in SUFFIXES {
        if lower.ends_with(suffix) && trimmed.len() > suffix.len() {
            let prefix = &trimmed[..trimmed.len() - suffix.len()];
            if prefix
                .chars()
                .next_back()
                .map(|c| c.is_whitespace() || c == '-' || c == '.')
                .unwrap_or(false)
            {
                let cleaned = prefix.trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '.');
                if !cleaned.is_empty() {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

fn parse_release_year(release_date: Option<&str>) -> Option<u32> {
    release_date
        .and_then(|d| d.get(0..4))
        .and_then(|y| y.parse::<u32>().ok())
}

fn contains_cjk(s: &str) -> bool {
    s.chars().any(|ch| {
        matches!(
            ch as u32,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF
        )
    })
}

/// 根据 TMDB 返回结果与本地解析结果选择最终中文片名：
/// 1. 若 TMDB 返回的 `zh-CN` 标题包含中文，优先使用 TMDB 规范中文译名；
/// 2. 若 TMDB 缺少中文译名（返回纯外文）而本地解析已有中文名，则保留本地中文名；
/// 3. 否则依次回退至 TMDB 标题 -> 本地中文名 -> 本地英文名 -> 完整解析名。
pub fn resolve_movie_title(meta: Option<&TmdbMovieMeta>, parsed: &ParsedMediaName) -> String {
    let tmdb_title = meta.map(|m| m.title.trim()).filter(|s| !s.is_empty());
    let local_cn = parsed
        .title_cn
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let local_en = parsed
        .title_en
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let chosen = match (tmdb_title, local_cn) {
        (Some(t), _) if contains_cjk(t) => t,
        (Some(_), Some(cn)) => cn,
        (Some(t), None) => t,
        (None, Some(cn)) => cn,
        (None, None) => local_en.unwrap_or(parsed.title.trim()),
    };

    sanitize_filename(chosen)
}

/// 查询 TMDB 电影元数据（优先带年份遍历全部候选词，未命中再不带年份查询）
pub async fn query_tmdb_movie(
    client: &Client,
    parsed: &ParsedMediaName,
    auth: &TmdbAuth,
) -> Result<Option<TmdbMovieMeta>, Box<dyn Error>> {
    if !auth.is_configured() {
        return Ok(None);
    }

    let candidates = build_search_candidates(parsed);
    if candidates.is_empty() {
        return Ok(None);
    }

    // 第一轮：优先带年份查询，提高同名电影的精确度
    if let Some(year) = parsed.year {
        for candidate in &candidates {
            if let Some(meta) =
                search_tmdb_once(client, candidate, Some(year), Some(year), false, auth).await?
            {
                return Ok(Some(meta));
            }
        }
    }

    // 第二轮：不带年份参数查询，但若有解析年份则优先要求结果年份相差 <= 2 年，避免被无关同名片截胡
    if let Some(year) = parsed.year {
        for candidate in &candidates {
            if let Some(meta) =
                search_tmdb_once(client, candidate, None, Some(year), true, auth).await?
            {
                return Ok(Some(meta));
            }
        }
    }

    // 第三轮：放宽年份限制兜底查询
    for candidate in &candidates {
        if let Some(meta) =
            search_tmdb_once(client, candidate, None, parsed.year, false, auth).await?
        {
            return Ok(Some(meta));
        }
    }

    Ok(None)
}

async fn search_tmdb_once(
    client: &Client,
    query: &str,
    query_year: Option<u32>,
    prefer_year: Option<u32>,
    require_year_close: bool,
    auth: &TmdbAuth,
) -> Result<Option<TmdbMovieMeta>, Box<dyn Error>> {
    let encoded_query = urlencoding::encode(query);
    let mut url = format!(
        "https://api.themoviedb.org/3/search/movie?language=zh-CN&query={}",
        encoded_query
    );
    if let Some(y) = query_year {
        url.push_str(&format!("&year={}", y));
    }

    let mut req = client.get(&url);
    match auth {
        TmdbAuth::BearerToken(token) => {
            req = req.header("Authorization", format!("Bearer {}", token));
        }
        TmdbAuth::ApiKey(key) => {
            url.push_str(&format!("&api_key={}", urlencoding::encode(key)));
            req = client.get(&url);
        }
        TmdbAuth::None => return Ok(None),
    }

    let response = req.send().await?;
    if !response.status().is_success() {
        return Err(format!("TMDB API returned HTTP {}", response.status()).into());
    }

    let payload: TmdbSearchResponse = response.json().await?;
    if payload.results.is_empty() {
        return Ok(None);
    }

    // 如果有参考年份，优先挑选发行年份完全一致或相差 1~2 年以内的结果
    let chosen = if let Some(target_year) = prefer_year {
        let matched = payload
            .results
            .iter()
            .find(|item| parse_release_year(item.release_date.as_deref()) == Some(target_year))
            .or_else(|| {
                payload.results.iter().find(|item| {
                    parse_release_year(item.release_date.as_deref())
                        .map(|y| y.abs_diff(target_year) <= 2)
                        .unwrap_or(false)
                })
            });
        match matched {
            Some(item) => item,
            None if require_year_close => return Ok(None),
            None => &payload.results[0],
        }
    } else {
        &payload.results[0]
    };

    let title = chosen
        .title
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            chosen
                .original_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .map(|s| s.trim().to_string());

    let Some(title) = title else {
        return Ok(None);
    };

    Ok(Some(TmdbMovieMeta {
        title,
        original_language: chosen.original_language.clone(),
        release_year: parse_release_year(chosen.release_date.as_deref()),
    }))
}

/// 递归收集文件夹下的所有文件（区分视频文件与其他文件）
fn collect_files_recursive(
    dir: &Path,
    videos: &mut Vec<(PathBuf, u64)>,
    others: &mut Vec<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_files_recursive(&path, videos, others)?;
        } else if file_type.is_file() {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !ext.is_empty() && is_video_extension(ext) {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                videos.push((path, size));
            } else {
                others.push(path);
            }
        }
    }
    Ok(())
}

fn is_sample_video(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    stem.contains("sample") || stem.contains("trailer") || stem.contains("preview")
}

/// 移动文件：优先同文件系统原子重命名，跨挂载点时自动回退为复制后删除
fn move_file(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
    if src == dst {
        return Ok(());
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(err) => {
            // 跨设备（EXDEV）时回退为 copy + remove
            if err.raw_os_error() == Some(18) {
                fs::copy(src, dst)?;
                fs::remove_file(src)?;
                Ok(())
            } else {
                Err(err.into())
            }
        }
    }
}

/// 根据 TMDB 元数据与解析结果整理单个电影文件夹：
/// 1. 归纳至 `<output_root>/<movie_CN|movie_KR|movie_JP|movie_US>/<电影名 (年份)>/`
/// 2. 将主视频文件重命名为 `<电影名>.<格式>`
/// 3. 删除源文件夹下所有非视频文件（`.nfo` / `.jpg` 等）并清理原文件夹
pub fn organize_movie_folder(
    folder_path: &Path,
    output_root: &Path,
    meta: Option<&TmdbMovieMeta>,
    parsed: &ParsedMediaName,
    dry_run: bool,
) -> Result<FolderOutcome, Box<dyn Error>> {
    let mut videos: Vec<(PathBuf, u64)> = Vec::new();
    let mut others: Vec<PathBuf> = Vec::new();
    collect_files_recursive(folder_path, &mut videos, &mut others)?;

    if videos.is_empty() {
        return Ok(FolderOutcome::Skipped("文件夹内未找到视频文件".to_string()));
    }

    // 按文件体积降序排列，最大视频视为主正片
    videos.sort_by(|a, b| b.1.cmp(&a.1));

    // 多视频时将样片/预告片归入待删除列表，保留非样片正片避免误删上下集
    let mut kept_videos: Vec<PathBuf> = Vec::new();
    for (idx, (vpath, _size)) in videos.into_iter().enumerate() {
        if idx > 0 && is_sample_video(&vpath) {
            others.push(vpath);
        } else {
            kept_videos.push(vpath);
        }
    }

    let movie_title = resolve_movie_title(meta, parsed);
    if movie_title.is_empty() {
        return Ok(FolderOutcome::Skipped("无法提取有效电影名".to_string()));
    }

    let year = parsed.year.or_else(|| meta.and_then(|m| m.release_year));
    let region = MovieRegion::from_original_language(
        meta.and_then(|m| m.original_language.as_deref()),
    );

    let folder_name = format_movie_folder_name(&movie_title, year);
    let target_dir = output_root.join(region.dir_name()).join(&folder_name);

    let mut move_plans: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (idx, src_video) in kept_videos.iter().enumerate() {
        let ext = src_video
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mkv")
            .to_ascii_lowercase();
        let target_file_name = if idx == 0 {
            format!("{}.{}", movie_title, ext)
        } else {
            format!("{} - part{}.{}", movie_title, idx + 1, ext)
        };
        let dst_video = target_dir.join(target_file_name);
        move_plans.push((src_video.clone(), dst_video));
    }

    // 冲突检查：若目标文件已存在且非同一路径，跳过以避免覆盖
    for (src, dst) in &move_plans {
        if dst.exists() && src != dst {
            return Ok(FolderOutcome::Skipped(format!(
                "目标文件已存在，跳过: {}",
                dst.display()
            )));
        }
    }

    let removed_others = others.len();
    let moved_videos = move_plans.len();

    if dry_run {
        for (src, dst) in &move_plans {
            println!(
                "  [DRY-RUN] 移动: {} -> {}",
                src.display(),
                dst.display()
            );
        }
        if removed_others > 0 {
            println!("  [DRY-RUN] 将删除 {} 个其他文件并清理原目录", removed_others);
        }
        return Ok(FolderOutcome::Organized {
            region,
            target_dir,
            moved_videos,
            removed_others,
        });
    }

    fs::create_dir_all(&target_dir)?;

    for (src, dst) in &move_plans {
        move_file(src, dst)?;
    }

    for other_file in &others {
        if other_file.exists() {
            fs::remove_file(other_file)?;
        }
    }

    // 清理原目录（若与目标目录不同，直接移除剩余空目录树）
    if folder_path != target_dir && folder_path.exists() {
        fs::remove_dir_all(folder_path)?;
    }

    Ok(FolderOutcome::Organized {
        region,
        target_dir,
        moved_videos,
        removed_others,
    })
}

/// 扫描源目录并批量快速归纳整理所有电影文件夹
pub async fn run_namenya(options: &NamenyaOptions) -> Result<OrganizeSummary, Box<dyn Error>> {
    if !options.source_dir.is_dir() {
        return Err(format!("源目录不存在或不是目录: {}", options.source_dir.display()).into());
    }

    if !options.tmdb_auth.is_configured() {
        println!(
            "[警告] 未配置 TMDB_ACCESS_TOKEN / TMDB_API_KEY，将跳过 TMDB 查询并默认归类至 movie_US"
        );
    }

    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&options.source_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || MovieRegion::is_category_dir_name(&name) {
            continue;
        }
        entries.push((name, entry.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let client = if options.tmdb_auth.is_configured() {
        Some(Client::new())
    } else {
        None
    };
    let mut summary = OrganizeSummary::default();

    println!(
        "开始扫描目录: {} (共发现 {} 个待处理文件夹{})",
        options.source_dir.display(),
        entries.len(),
        if options.dry_run { "，DRY-RUN 预览模式" } else { "" }
    );

    for (folder_name, folder_path) in entries {
        let parsed = parse_media_name(&folder_name);
        println!(
            "\n[解析] {} -> cn={:?}, en={:?}, year={:?}",
            folder_name, parsed.title_cn, parsed.title_en, parsed.year
        );

        let meta = match client.as_ref() {
            Some(http_client) => match query_tmdb_movie(http_client, &parsed, &options.tmdb_auth).await {
                Ok(Some(m)) => {
                    summary.tmdb_matched += 1;
                    let region = MovieRegion::from_original_language(m.original_language.as_deref());
                    println!(
                        "  [TMDB] 命中: 《{}》 | 原语言={:?} -> {} | 上映年份={:?}",
                        m.title,
                        m.original_language,
                        region.dir_name(),
                        m.release_year
                    );
                    Some(m)
                }
                Ok(None) => {
                    summary.tmdb_fallback += 1;
                    println!("  [TMDB] 未命中，使用本地解析名并以 movie_US 托底");
                    None
                }
                Err(err) => {
                    summary.tmdb_fallback += 1;
                    println!("  [TMDB] 查询出错 ({})，使用本地解析名并以 movie_US 托底", err);
                    None
                }
            },
            None => {
                summary.tmdb_fallback += 1;
                None
            }
        };

        match organize_movie_folder(
            &folder_path,
            &options.output_dir,
            meta.as_ref(),
            &parsed,
            options.dry_run,
        ) {
            Ok(FolderOutcome::Organized {
                region,
                target_dir,
                moved_videos,
                removed_others,
            }) => {
                summary.processed += 1;
                println!(
                    "  [完成] 归类={} | 目标={} | 视频={} | 清理其他文件={}",
                    region.dir_name(),
                    target_dir.display(),
                    moved_videos,
                    removed_others
                );
            }
            Ok(FolderOutcome::Skipped(reason)) => {
                summary.skipped += 1;
                println!("  [跳过] {}", reason);
            }
            Err(err) => {
                summary.failed += 1;
                println!("  [失败] {}", err);
            }
        }
    }

    println!(
        "\n整理完成: 成功={}, 跳过={}, 失败={} (TMDB 命中={}, 托底={})",
        summary.processed,
        summary.skipped,
        summary.failed,
        summary.tmdb_matched,
        summary.tmdb_fallback
    );

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("namenya_test_{}_{}", prefix, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_movie_region_mapping() {
        assert_eq!(MovieRegion::from_original_language(Some("zh")), MovieRegion::Cn);
        assert_eq!(MovieRegion::from_original_language(Some("cn")), MovieRegion::Cn);
        assert_eq!(MovieRegion::from_original_language(Some("zh-CN")), MovieRegion::Cn);
        assert_eq!(MovieRegion::from_original_language(Some("zh-TW")), MovieRegion::Cn);
        assert_eq!(MovieRegion::from_original_language(Some("ko")), MovieRegion::Kr);
        assert_eq!(MovieRegion::from_original_language(Some("KO")), MovieRegion::Kr);
        assert_eq!(MovieRegion::from_original_language(Some("ja")), MovieRegion::Jp);
        assert_eq!(MovieRegion::from_original_language(Some("en")), MovieRegion::Us);
        assert_eq!(MovieRegion::from_original_language(Some("fr")), MovieRegion::Us);
        assert_eq!(MovieRegion::from_original_language(Some("it")), MovieRegion::Us);
        assert_eq!(MovieRegion::from_original_language(None), MovieRegion::Us);

        assert_eq!(MovieRegion::Cn.dir_name(), "movie_CN");
        assert_eq!(MovieRegion::Kr.dir_name(), "movie_KR");
        assert_eq!(MovieRegion::Jp.dir_name(), "movie_JP");
        assert_eq!(MovieRegion::Us.dir_name(), "movie_US");
    }

    #[test]
    fn test_resolve_movie_title_prefers_tmdb_chinese_translation() {
        let parsed = parse_media_name(
            "蝙蝠侠前传2黑暗骑士.The.Dark.Knight.2008.BluRay.1080p.x265.10bit.2Audio.MNHD-FRDS",
        );

        // TMDB 返回标准中文译名时，优先采用 TMDB 中文译名
        let tmdb_cn = TmdbMovieMeta {
            title: "蝙蝠侠：黑暗骑士".to_string(),
            original_language: Some("en".to_string()),
            release_year: Some(2008),
        };
        assert_eq!(
            resolve_movie_title(Some(&tmdb_cn), &parsed),
            "蝙蝠侠：黑暗骑士"
        );

        // 若 TMDB 缺少中文译名而返回英文，但本地解析有中文名，则保留本地中文名
        let tmdb_en_only = TmdbMovieMeta {
            title: "The Dark Knight".to_string(),
            original_language: Some("en".to_string()),
            release_year: Some(2008),
        };
        assert_eq!(
            resolve_movie_title(Some(&tmdb_en_only), &parsed),
            "蝙蝠侠前传2黑暗骑士"
        );

        // TMDB 未命中时回退至本地中文名
        assert_eq!(resolve_movie_title(None, &parsed), "蝙蝠侠前传2黑暗骑士");
    }

    #[test]
    fn test_sanitize_and_format_folder_name() {
        assert_eq!(
            format_movie_folder_name("蝙蝠侠: 黑暗骑士", Some(2008)),
            "蝙蝠侠： 黑暗骑士 (2008)"
        );
        assert_eq!(
            format_movie_folder_name("活着", Some(1994)),
            "活着 (1994)"
        );
        assert_eq!(format_movie_folder_name("a/b\\c*?\"<>|", None), "a b c");
    }

    #[test]
    fn test_douban_sample_folder_parsing_and_candidates() {
        let samples = [
            (
                "蝙蝠侠前传2黑暗骑士.The.Dark.Knight.2008.BluRay.1080p.x265.10bit.2Audio.MNHD-FRDS",
                Some("蝙蝠侠前传2黑暗骑士"),
                Some("The Dark Knight"),
                Some(2008),
            ),
            (
                "蝴蝶效应.Butterfly.Effect.DC.2004.BluRay.1080p.x265.10bit.MNHD-FRDS",
                Some("蝴蝶效应"),
                Some("Butterfly Effect DC"),
                Some(2004),
            ),
            (
                "谍影重重1.伯恩的身份.The.Bourne.Identity.2002.1080p.Blu-ray.x265.DTS￡cXcY@FRDS",
                Some("谍影重重1 伯恩的身份"),
                Some("The Bourne Identity"),
                Some(2002),
            ),
            (
                "迪士尼自然：海洋.Oceans 2009.CHN.Bluray.1080p.x265.10bit.2Audios.MNHD-FRDS",
                Some("迪士尼自然：海洋"),
                Some("Oceans"),
                Some(2009),
            ),
            (
                "阳光姐妹淘.Sseo-ni.AKA.Sunny.2011.Director's.Cut.1080p.KOR.Bluray.x265.10bit.DDP5.1.MNHD-FRDS",
                Some("阳光姐妹淘"),
                Some("Sseo-ni AKA Sunny"),
                Some(2011),
            ),
            (
                "活着.To.Live.1994.JPN.BluRay.1080p.x265.10bit.MNHD-FRDS",
                Some("活着"),
                Some("To Live"),
                Some(1994),
            ),
            (
                "风之谷.Nausicaa.Of.The.Valley.Of.The.Wind.1984.BluRay.1080p.x265.10bit.4Audio.MNHD-FRDS",
                Some("风之谷"),
                Some("Nausicaa Of The Valley Of The Wind"),
                Some(1984),
            ),
        ];

        for (folder, expected_cn, expected_en, expected_year) in samples {
            let parsed = parse_media_name(folder);
            assert_eq!(parsed.title_cn.as_deref(), expected_cn, "folder: {}", folder);
            assert_eq!(parsed.title_en.as_deref(), expected_en, "folder: {}", folder);
            assert_eq!(parsed.year, expected_year, "folder: {}", folder);
        }

        // 验证增强候选词：DC 后缀剥离与 AKA 拆分
        let dc_parsed = parse_media_name(
            "蝴蝶效应.Butterfly.Effect.DC.2004.BluRay.1080p.x265.10bit.MNHD-FRDS",
        );
        let dc_candidates = build_search_candidates(&dc_parsed);
        assert!(dc_candidates.contains(&"Butterfly Effect".to_string()));

        let aka_parsed = parse_media_name(
            "阳光姐妹淘.Sseo-ni.AKA.Sunny.2011.Director's.Cut.1080p.KOR.Bluray.x265.10bit.DDP5.1.MNHD-FRDS",
        );
        let aka_candidates = build_search_candidates(&aka_parsed);
        assert!(aka_candidates.contains(&"Sunny".to_string()));
        assert!(aka_candidates.contains(&"Sseo-ni".to_string()));
    }

    #[test]
    fn test_organize_movie_folder_renames_categorizes_and_cleans_others() {
        let root = make_temp_dir("organize");
        let folder_name = "活着.To.Live.1994.JPN.BluRay.1080p.x265.10bit.MNHD-FRDS";
        let movie_dir = root.join(folder_name);
        fs::create_dir_all(&movie_dir).unwrap();

        fs::write(
            movie_dir.join("To.Live.1994.JPN.BluRay.1080p.x265.10bit.MNHD-FRDS.mkv"),
            b"fake-video-content",
        )
        .unwrap();
        fs::write(
            movie_dir.join("To.Live.1994.JPN.BluRay.1080p.x265.10bit.MNHD-FRDS.nfo"),
            b"<movie/>",
        )
        .unwrap();
        fs::write(movie_dir.join("front.jpg"), b"fake-jpg").unwrap();

        let parsed = parse_media_name(folder_name);
        let meta = TmdbMovieMeta {
            title: "活着".to_string(),
            original_language: Some("zh".to_string()),
            release_year: Some(1994),
        };

        // 先测试 dry_run 不会改动磁盘
        let dry_outcome =
            organize_movie_folder(&movie_dir, &root, Some(&meta), &parsed, true).unwrap();
        assert_eq!(
            dry_outcome,
            FolderOutcome::Organized {
                region: MovieRegion::Cn,
                target_dir: root.join("movie_CN").join("活着 (1994)"),
                moved_videos: 1,
                removed_others: 2,
            }
        );
        assert!(movie_dir.exists());
        assert!(!root.join("movie_CN").exists());

        // 正式执行
        let outcome =
            organize_movie_folder(&movie_dir, &root, Some(&meta), &parsed, false).unwrap();
        let expected_dir = root.join("movie_CN").join("活着 (1994)");
        assert_eq!(
            outcome,
            FolderOutcome::Organized {
                region: MovieRegion::Cn,
                target_dir: expected_dir.clone(),
                moved_videos: 1,
                removed_others: 2,
            }
        );

        assert!(!movie_dir.exists(), "源电影文件夹应被清理");
        assert!(expected_dir.join("活着.mkv").exists(), "目标视频应按 电影名.格式 重命名");
        assert!(!expected_dir.join("front.jpg").exists());
        assert!(!expected_dir
            .join("To.Live.1994.JPN.BluRay.1080p.x265.10bit.MNHD-FRDS.nfo")
            .exists());

        fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn test_run_namenya_skips_non_dir_files_and_category_dirs() {
        let root = make_temp_dir("batch");

        // 模拟同级非目录文件（如 豆瓣250_小白牙整理.xlsx）
        let excel_file = root.join("豆瓣250_小白牙整理.xlsx");
        fs::write(&excel_file, b"xlsx-data").unwrap();

        // 模拟一个电影目录（无 TMDB token 时走欧美托底）
        let folder_name = "西西里的美丽传说.Malena.2000.UNCUT.BluRay.1080p.x265.10bit.MNHD-FRDS";
        let movie_dir = root.join(folder_name);
        fs::create_dir_all(&movie_dir).unwrap();
        fs::write(movie_dir.join("Malena.2000.mkv"), b"video").unwrap();
        fs::write(movie_dir.join("poster.jpg"), b"jpg").unwrap();

        let options = NamenyaOptions {
            source_dir: root.clone(),
            output_dir: root.clone(),
            dry_run: false,
            tmdb_auth: TmdbAuth::None,
        };

        let summary = run_namenya(&options).await.unwrap();
        assert_eq!(summary.processed, 1);
        assert_eq!(summary.skipped, 0);
        assert_eq!(summary.failed, 0);
        assert!(excel_file.exists(), "同级 xlsx 文件不应被删除");
        assert!(
            root.join("movie_US")
                .join("西西里的美丽传说 (2000)")
                .join("西西里的美丽传说.mkv")
                .exists()
        );

        // 再次运行应跳过已生成的 movie_US 目录，processed 为 0
        let second_summary = run_namenya(&options).await.unwrap();
        assert_eq!(second_summary.processed, 0);
        assert_eq!(second_summary.skipped, 0);

        fs::remove_dir_all(&root).unwrap();
    }
}
