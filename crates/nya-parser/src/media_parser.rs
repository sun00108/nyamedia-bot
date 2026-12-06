//! 影视剧文件名/目录名结构化解析模块（「剥洋葱 + 锚点截断」算法）。
//!
//! 本文件负责将常见的 PT/BT/字幕组/网盘影视文件名拆解为结构化元数据，并自动区分剧集与电影。
//!
//! 提供的主要类型与函数：
//! - `MediaKind`: 媒体类型枚举（`Tv` 剧集 / `Movie` 电影）。
//! - `ParsedMediaName`: 解析后的完整结构化信息（片名、中英文名、季/集、年份、分辨率、来源、音视频编码、色深、发布组、格式、置信度）。
//! - `ParsedMediaName::is_confident()`: 置信度校验，判断是否需要后续兜底（如小模型）。
//! - `ParsedMediaName::search_candidates()`: 生成按命中率排序的 TMDB 搜索候选片名列表。
//! - `is_known_media_extension(ext)`: 判断扩展名是否为已知媒体或字幕容器格式。
//! - `parse_media_name(input)`: 核心解析入口，按剥离头尾 -> 标签扫描 -> 锚点截断 -> 清洗拆分 -> 标准化流程执行。

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// 媒体类型（自动判定：命中季/集则为剧集，否则为电影）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Tv,
    Movie,
}

/// 文件名/文件夹名结构化解析结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedMediaName {
    pub media_type: MediaKind,
    /// 清洗后的完整片名（可能同时包含中英文）
    pub title: String,
    /// 提取出的中文名（如有）
    pub title_cn: Option<String>,
    /// 提取出的英文/外文名（如有）
    pub title_en: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub year: Option<u32>,
    /// 标准化分辨率（如 2160p / 1080p / 720p）
    pub resolution: Option<String>,
    /// 标准化来源（如 WEB-DL / WEBRip / BluRay / BDRip / REMUX / HDTV / DVDRip）
    pub source: Option<String>,
    /// 标准化视频编码（如 H265 / H264 / AV1 / VP9）
    pub video_codec: Option<String>,
    /// 色深（如 10bit / 8bit）
    pub color_depth: Option<String>,
    /// 标准化音频编码（如 AAC / DDP / DTS-HD / DTS / TrueHD / AC3 / FLAC / Atmos）
    pub audio_codec: Option<String>,
    /// 发布组 / 字幕组
    pub release_group: Option<String>,
    /// 文件容器/字幕扩展名（不含点，如 mkv / mp4 / ass）
    pub format: Option<String>,
    /// 规则解析置信度（0.0 ~ 1.0），供后续级联兜底（如小模型）判断是否需要介入
    pub confidence: f32,
}

impl ParsedMediaName {
    /// 置信度校验：是否可以直接采纳规则解析结果
    pub fn is_confident(&self) -> bool {
        !self.title.is_empty() && self.confidence >= 0.6
    }

    /// 优先用于 TMDB 搜索的候选片名列表（按命中率排序：中文名 -> 英文名 -> 完整片名）
    pub fn search_candidates(&self) -> Vec<String> {
        let mut candidates = Vec::new();
        if let Some(cn) = &self.title_cn {
            if !cn.is_empty() {
                candidates.push(cn.clone());
            }
        }
        if let Some(en) = &self.title_en {
            if !en.is_empty() && !candidates.contains(en) {
                candidates.push(en.clone());
            }
        }
        if !self.title.is_empty() && !candidates.contains(&self.title) {
            candidates.push(self.title.clone());
        }
        candidates
    }
}

/// 已知媒体/字幕容器扩展名（用于避免把文件夹名中的 `.ADWeb` 等误当成文件格式）
const KNOWN_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "ts", "m2ts", "rmvb", "mpg", "mpeg",
    "iso", "vob", "srt", "ass", "ssa", "vtt", "sup", "sub", "idx", "nfo",
];

/// 自带连字符的复合技术词（防止误将 `-DL` / `-HD` / `-Atmos` 等当成发布组）
const PROTECTED_HYPHEN_TERMS: &[&str] = &[
    "web-dl",
    "web-rip",
    "bd-rip",
    "dvd-rip",
    "hd-rip",
    "blu-ray",
    "dts-hd",
    "dts-x",
    "dts-es",
    "h-265",
    "h-264",
    "e-ac-3",
    "e-ac3",
    "ac-3",
    "dd-ex",
    "truehd-atmos",
    "ddp-atmos",
    "ddp5.1-atmos",
    "ddp7.1-atmos",
    "ddp2.0-atmos",
    "b-global",
    "vc-1",
    "mpeg-2",
    "ma-5.1",
    "ma-7.1",
];

struct MatchSpan {
    start: usize,
    end: usize,
}

fn compile_once(lock: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    lock.get_or_init(|| Regex::new(pattern).expect("invalid static regex"))
}

fn re_leading_bracket_group() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(&RE, r"^\s*(?:\[([^\[\]]{1,32})\]|【([^【】]{1,32})】)\s*")
}

fn re_trailing_group() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(&RE, r"-([A-Za-z0-9@][A-Za-z0-9@._]{0,24})$")
}

fn re_season_episode() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])S(\d{1,2})[\s._\-]?E(\d{1,4})(?:[\s._\-]?E?\d{1,4})?(?:$|[\s._\-\]\)】])",
    )
}

fn re_season_only() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(?:S(\d{1,2})|Season[\s._\-]?(\d{1,2})|第(\d{1,2})季)(?:$|[\s._\-\]\)】])",
    )
}

fn re_episode_only() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(?:EP?(\d{1,4})|第(\d{1,4})[集话話])(?:$|[\s._\-\]\)】])",
    )
}

fn re_dash_episode() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // 兼容动漫常见命名：`- 01 [1080P]`
    compile_once(&RE, r"\s-\s(\d{1,4})(?:\s|\[|【|$)")
}

fn re_year() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(&RE, r"(19\d{2}|20\d{2})")
}

fn is_year_boundary(s: &str, start: usize, end: usize) -> bool {
    let left_ok = if start == 0 {
        true
    } else {
        s[..start]
            .chars()
            .next_back()
            .map(|c| matches!(c, ' ' | '.' | '_' | '-' | '(' | '[' | '【'))
            .unwrap_or(true)
    };
    let right_ok = if end >= s.len() {
        true
    } else {
        s[end..]
            .chars()
            .next()
            .map(|c| matches!(c, ' ' | '.' | '_' | '-' | ')' | ']' | '】'))
            .unwrap_or(true)
    };
    left_ok && right_ok
}

fn re_resolution() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(2160p|4K|UHD|1080p|1080i|720p|576p|480p)(?:$|[\s._\-\]\)】])",
    )
}

fn re_source() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(WEB-?DL|WEB-?Rip|Blu-?Ray|BD-?Rip|REMUX|HDTV|DVD-?Rip|HD-?Rip|CAM)(?:$|[\s._\-\]\)】])",
    )
}

fn re_video_codec() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(H\.?-?265|x265|HEVC|H\.?-?264|x264|AVC|AV1|VP9|MPEG-?2|VC-?1)(?:$|[\s._\-\]\)】])",
    )
}

fn re_color_depth() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(12bit|10bit|8bit)(?:$|[\s._\-\]\)】])",
    )
}

fn re_audio_codec() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(DTS-HD(?:\.?MA)?|TrueHD(?:-?Atmos)?|DDP(?:\d\.\d)?(?:-?Atmos)?|E-?AC-?3|AC-?3|DD(?:\d\.\d)?|AAC(?:\d\.\d)?|DTS(?:-?X)?|FLAC|LPCM|PCM|OPUS|MP3|Atmos)(?:$|[\s._\-\]\)】])",
    )
}

fn re_extra_tech_tags() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // 附加技术/渠道/字幕词典（用于提高锚点定位与残余 Token 置信度判断）
    compile_once(
        &RE,
        r"(?i)(?:^|[\s._\-\[\(【])(HDR10\+?|HDR|DoVi|DV|Dolby\.?Vision|HLG|60fps|30fps|24fps|CR|NF|AMZN|DSNP|ATVP|HMAX|B-Global|Baha|PROPER|REPACK|HQ|Hi10P|MA|5\.1|7\.1|2\.0|CHT|CHS|JPN|ENG|BIG5|GB|DualAudio)(?:$|[\s._\-\]\)】])",
    )
}

/// 检查文件名/文件夹名是否带有已知的媒体或字幕扩展名
pub fn is_known_media_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    KNOWN_EXTENSIONS.contains(&lower.as_str())
}

/// 核心解析入口：「剥洋葱 + 锚点截断」算法
pub fn parse_media_name(input: &str) -> ParsedMediaName {
    let mut working = input.trim().to_string();

    // =========================================================================
    // 第 1 步：剥离头尾固定结构（扩展名 & 发布组）
    // =========================================================================
    let mut format: Option<String> = None;
    if let Some(dot_idx) = working.rfind('.') {
        let candidate_ext = &working[dot_idx + 1..];
        if !candidate_ext.is_empty() && is_known_media_extension(candidate_ext) {
            format = Some(candidate_ext.to_ascii_lowercase());
            working.truncate(dot_idx);
        }
    }

    // 1.1 提取末尾发布组（先排除自带连字符的复合技术词）
    let mut release_group: Option<String> = None;
    if let Some(caps) = re_trailing_group().captures(&working) {
        if let Some(group_match) = caps.get(1) {
            let group_str = group_match.as_str();
            if !ends_with_protected_hyphen_term(&working) && !is_pure_tech_token(group_str) {
                release_group = Some(group_str.to_string());
                let full_match = caps.get(0).unwrap();
                working.truncate(full_match.start());
            }
        }
    }

    // 1.2 兼容中文字幕组习惯：开头 `[字幕组]` 或 `【字幕组】`
    if let Some(caps) = re_leading_bracket_group().captures(&working) {
        let bracket_text = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if !bracket_text.is_empty() {
            if release_group.is_none() {
                release_group = Some(bracket_text.to_string());
            }
            let full_end = caps.get(0).unwrap().end();
            working = working[full_end..].to_string();
        }
    }

    // =========================================================================
    // 第 2 步：独立标签扫描（记录每个标签的字节区间 span）
    // =========================================================================
    let mut anchor_spans: Vec<MatchSpan> = Vec::new();
    let mut recognized_spans: Vec<MatchSpan> = Vec::new();

    // 2.1 Season & Episode
    let mut season: Option<u32> = None;
    let mut episode: Option<u32> = None;

    if let Some(caps) = re_season_episode().captures(&working) {
        let s_match = caps.get(1).unwrap();
        let e_match = caps.get(2).unwrap();
        season = s_match.as_str().parse::<u32>().ok();
        episode = e_match.as_str().parse::<u32>().ok();
        let span = MatchSpan {
            start: s_match.start().saturating_sub(1), // 指向 'S'
            end: e_match.end(),
        };
        anchor_spans.push(MatchSpan {
            start: span.start,
            end: span.end,
        });
        recognized_spans.push(span);
    } else {
        if let Some(caps) = re_season_only().captures(&working) {
            if let Some(m) = caps.get(1).or_else(|| caps.get(2)).or_else(|| caps.get(3)) {
                season = m.as_str().parse::<u32>().ok();
                let full = caps.get(0).unwrap();
                let token_start = trim_leading_delim_offset(&working, full.start(), full.end());
                let token_end = trim_trailing_delim_offset(&working, token_start, full.end());
                anchor_spans.push(MatchSpan {
                    start: token_start,
                    end: token_end,
                });
                recognized_spans.push(MatchSpan {
                    start: token_start,
                    end: token_end,
                });
            }
        }
        if let Some(caps) = re_episode_only().captures(&working) {
            if let Some(m) = caps.get(1).or_else(|| caps.get(2)) {
                episode = m.as_str().parse::<u32>().ok();
                let full = caps.get(0).unwrap();
                let token_start = trim_leading_delim_offset(&working, full.start(), full.end());
                let token_end = trim_trailing_delim_offset(&working, token_start, full.end());
                anchor_spans.push(MatchSpan {
                    start: token_start,
                    end: token_end,
                });
                recognized_spans.push(MatchSpan {
                    start: token_start,
                    end: token_end,
                });
            }
        } else if let Some(caps) = re_dash_episode().captures(&working) {
            if let Some(m) = caps.get(1) {
                episode = m.as_str().parse::<u32>().ok();
                let full = caps.get(0).unwrap();
                anchor_spans.push(MatchSpan {
                    start: full.start(),
                    end: m.end(),
                });
                recognized_spans.push(MatchSpan {
                    start: full.start(),
                    end: m.end(),
                });
            }
        }
    }

    // 2.2 分辨率
    let mut resolution: Option<String> = None;
    for caps in re_resolution().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            if resolution.is_none() {
                resolution = Some(normalize_resolution(m.as_str()));
            }
            anchor_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
            recognized_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
        }
    }

    // 2.3 来源
    let mut source: Option<String> = None;
    for caps in re_source().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            if source.is_none() {
                source = Some(normalize_source(m.as_str()));
            }
            anchor_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
            recognized_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
        }
    }

    // 2.4 视频编码
    let mut video_codec: Option<String> = None;
    for caps in re_video_codec().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            if video_codec.is_none() {
                video_codec = Some(normalize_video_codec(m.as_str()));
            }
            anchor_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
            recognized_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
        }
    }

    // 2.5 色深
    let mut color_depth: Option<String> = None;
    for caps in re_color_depth().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            if color_depth.is_none() {
                color_depth = Some(m.as_str().to_ascii_lowercase());
            }
            anchor_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
            recognized_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
        }
    }

    // 2.6 音频编码
    let mut audio_codec: Option<String> = None;
    for caps in re_audio_codec().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            if audio_codec.is_none() {
                audio_codec = Some(normalize_audio_codec(m.as_str()));
            }
            anchor_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
            recognized_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
        }
    }

    // 2.7 附加技术词（用于残余 token 置信度评估；若在最小锚点之前不强行截断片名，避免误伤英文缩写）
    for caps in re_extra_tech_tags().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            recognized_spans.push(MatchSpan {
                start: m.start(),
                end: m.end(),
            });
        }
    }

    // 2.8 年份（避坑：多个年份取最后一个；若唯一年份在位置 0 且存在其他更靠后的锚点，则该年份属于片名如《2012》）
    let mut year_matches: Vec<(u32, usize, usize)> = Vec::new();
    for caps in re_year().captures_iter(&working) {
        if let Some(m) = caps.get(1) {
            if is_year_boundary(&working, m.start(), m.end()) {
                if let Ok(y) = m.as_str().parse::<u32>() {
                    if (1900..=2099).contains(&y) {
                        year_matches.push((y, m.start(), m.end()));
                    }
                }
            }
        }
    }

    let mut year: Option<u32> = None;
    if let Some(&(last_year, start, end)) = year_matches.last() {
        let has_later_anchor = anchor_spans.iter().any(|s| s.start > start);
        // 如果匹配到的年份在开头（start == 0）且只有一个年份但后面还有技术锚点，把它保留给片名
        if !(start == 0 && year_matches.len() == 1 && has_later_anchor) {
            year = Some(last_year);
            anchor_spans.push(MatchSpan { start, end });
            recognized_spans.push(MatchSpan { start, end });
        }
    }

    // =========================================================================
    // 第 3 步：寻找最小锚点（Anchor）截断出片名
    // =========================================================================
    let min_anchor = anchor_spans.iter().map(|s| s.start).min();
    let raw_title_slice = match min_anchor {
        Some(idx) => &working[..idx],
        None => working.as_str(),
    };

    // =========================================================================
    // 第 4 步：清洗与中英文名拆分
    // =========================================================================
    let title = clean_title(raw_title_slice);
    let (title_cn, title_en) = split_cn_en_title(&title);

    // =========================================================================
    // 第 5 步：自动判定媒体类型 & 置信度评估
    // =========================================================================
    let media_type = if season.is_some() || episode.is_some() {
        MediaKind::Tv
    } else {
        MediaKind::Movie
    };

    let confidence = compute_confidence(
        &working,
        min_anchor,
        &title,
        season.is_some() || episode.is_some(),
        year.is_some(),
        &[
            resolution.is_some(),
            source.is_some(),
            video_codec.is_some(),
            audio_codec.is_some(),
            color_depth.is_some(),
            release_group.is_some(),
        ],
        &recognized_spans,
    );

    ParsedMediaName {
        media_type,
        title,
        title_cn,
        title_en,
        season,
        episode,
        year,
        resolution,
        source,
        video_codec,
        color_depth,
        audio_codec,
        release_group,
        format,
        confidence,
    }
}

fn ends_with_protected_hyphen_term(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    for term in PROTECTED_HYPHEN_TERMS {
        if lower.ends_with(term) {
            let prefix_len = lower.len() - term.len();
            if prefix_len == 0 {
                return true;
            }
            let prev_byte = lower.as_bytes()[prefix_len - 1];
            if !prev_byte.is_ascii_alphanumeric() {
                return true;
            }
        }
    }
    false
}

fn is_pure_tech_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "dl" | "rip"
            | "hd"
            | "ray"
            | "264"
            | "265"
            | "atmos"
            | "10bit"
            | "8bit"
            | "hdr"
            | "hdr10"
            | "1080p"
            | "2160p"
            | "720p"
            | "x264"
            | "x265"
            | "hevc"
            | "avc"
            | "aac"
            | "ac3"
            | "dts"
            | "flac"
    )
}

fn trim_leading_delim_offset(s: &str, start: usize, end: usize) -> usize {
    let mut idx = start;
    while idx < end {
        let ch = s[idx..].chars().next().unwrap();
        if matches!(ch, ' ' | '.' | '_' | '-' | '[' | '(' | '【') {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    idx
}

fn trim_trailing_delim_offset(s: &str, start: usize, end: usize) -> usize {
    let mut idx = end;
    while idx > start {
        let ch = s[..idx].chars().next_back().unwrap();
        if matches!(ch, ' ' | '.' | '_' | '-' | ']' | ')' | '】') {
            idx -= ch.len_utf8();
        } else {
            break;
        }
    }
    idx
}

fn normalize_resolution(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "4k" | "uhd" | "2160p" => "2160p".to_string(),
        "1080p" => "1080p".to_string(),
        "1080i" => "1080i".to_string(),
        "720p" => "720p".to_string(),
        "576p" => "576p".to_string(),
        "480p" => "480p".to_string(),
        other => other.to_string(),
    }
}

fn normalize_source(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match compact.as_str() {
        "webdl" => "WEB-DL".to_string(),
        "webrip" => "WEBRip".to_string(),
        "bluray" => "BluRay".to_string(),
        "bdrip" => "BDRip".to_string(),
        "remux" => "REMUX".to_string(),
        "hdtv" => "HDTV".to_string(),
        "dvdrip" => "DVDRip".to_string(),
        "hdrip" => "HDRip".to_string(),
        "cam" => "CAM".to_string(),
        _ => raw.to_string(),
    }
}

fn normalize_video_codec(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match compact.as_str() {
        "h265" | "x265" | "hevc" => "H265".to_string(),
        "h264" | "x264" | "avc" => "H264".to_string(),
        "av1" => "AV1".to_string(),
        "vp9" => "VP9".to_string(),
        "mpeg2" => "MPEG2".to_string(),
        "vc1" => "VC1".to_string(),
        _ => raw.to_ascii_uppercase(),
    }
}

fn normalize_audio_codec(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("dts-hd") {
        "DTS-HD".to_string()
    } else if lower.starts_with("dts-x") || lower == "dtsx" {
        "DTS-X".to_string()
    } else if lower.starts_with("dts") {
        "DTS".to_string()
    } else if lower.starts_with("truehd") {
        if lower.contains("atmos") {
            "TrueHD-Atmos".to_string()
        } else {
            "TrueHD".to_string()
        }
    } else if lower.starts_with("ddp") || lower.starts_with("eac3") || lower.starts_with("e-ac") {
        if lower.contains("atmos") {
            "DDP-Atmos".to_string()
        } else {
            "DDP".to_string()
        }
    } else if lower.starts_with("ac3") || lower.starts_with("ac-3") || lower.starts_with("dd") {
        "AC3".to_string()
    } else if lower.starts_with("aac") {
        "AAC".to_string()
    } else if lower == "flac" {
        "FLAC".to_string()
    } else if lower == "atmos" {
        "Atmos".to_string()
    } else {
        raw.to_ascii_uppercase()
    }
}

fn clean_title(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|c| match c {
            '.' | '_' => ' ',
            _ => c,
        })
        .collect();

    let trimmed = replaced.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '-' | '(' | ')' | '[' | ']' | '【' | '】' | '.' | '_')
    });

    trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x4E00..=0x9FFF
            | 0x3400..=0x4DBF
            | 0x3040..=0x309F
            | 0x30A0..=0x30FF
            | 0xAC00..=0xD7AF
    )
}

/// 拆分中英文双语片名（如 `都市古仙医 The Immortal Doctor` -> `("都市古仙医", "The Immortal Doctor")`）
fn split_cn_en_title(title: &str) -> (Option<String>, Option<String>) {
    if title.is_empty() {
        return (None, None);
    }

    let has_cjk = title.chars().any(is_cjk);
    let has_latin = title.chars().any(|c| c.is_ascii_alphabetic());

    if has_cjk && !has_latin {
        return (Some(title.to_string()), None);
    }
    if !has_cjk && has_latin {
        return (None, Some(title.to_string()));
    }
    if !has_cjk && !has_latin {
        // 纯数字片名（如《2012》）
        return (None, Some(title.to_string()));
    }

    // 同时包含 CJK 和拉丁字母：按空格切分，寻找 CJK 块与英文块的自然分界
    let tokens: Vec<&str> = title.split_whitespace().collect();
    if tokens.len() >= 2 {
        let mut last_cjk_token_idx: Option<usize> = None;
        for (idx, tok) in tokens.iter().enumerate() {
            if tok.chars().any(is_cjk) {
                last_cjk_token_idx = Some(idx);
            }
        }
        if let Some(split_idx) = last_cjk_token_idx {
            if split_idx + 1 < tokens.len() {
                let cn_part = tokens[..=split_idx].join(" ");
                let en_part = tokens[split_idx + 1..].join(" ");
                if !cn_part.is_empty() && !en_part.is_empty() {
                    return (Some(cn_part), Some(en_part));
                }
            }
        }
    }

    // 兜底：若无空格直接拼接（如 `都市古仙医The`）或混合词
    (Some(title.to_string()), None)
}

fn compute_confidence(
    working: &str,
    min_anchor: Option<usize>,
    title: &str,
    has_se: bool,
    has_year: bool,
    tech_hits: &[bool],
    recognized_spans: &[MatchSpan],
) -> f32 {
    if title.is_empty() {
        return 0.0;
    }

    let tech_count = tech_hits.iter().filter(|&&b| b).count();
    let mut score: f32 = 0.25; // 成功提取非空片名基础分

    if has_se {
        score += 0.30;
    }
    if has_year {
        score += 0.20;
    }
    score += (tech_count.min(3) as f32) * 0.12;

    // 计算锚点之后的未识别残余字符比例
    if let Some(anchor) = min_anchor {
        if anchor < working.len() {
            let tail = &working[anchor..];
            let mut covered = vec![false; tail.len()];
            for span in recognized_spans {
                if span.end > anchor {
                    let s = span.start.saturating_sub(anchor).min(tail.len());
                    let e = span.end.saturating_sub(anchor).min(tail.len());
                    for flag in &mut covered[s..e] {
                        *flag = true;
                    }
                }
            }
            let mut total_alnum = 0usize;
            let mut uncovered_alnum = 0usize;
            for (byte_idx, ch) in tail.char_indices() {
                if ch.is_alphanumeric() {
                    total_alnum += 1;
                    if !covered[byte_idx] {
                        uncovered_alnum += 1;
                    }
                }
            }
            if total_alnum > 0 {
                let residual_ratio = uncovered_alnum as f32 / total_alnum as f32;
                if residual_ratio == 0.0 {
                    score += 0.10;
                } else if residual_ratio > 0.4 {
                    score -= 0.20;
                }
            }
        }
    }

    score.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tv_bilingual_full_filename() {
        let parsed = parse_media_name(
            "都市古仙医.The.Immortal.Doctor.S01E235.2024.2160p.WEB-DL.H265.AAC-ADWeb.mkv",
        );
        assert_eq!(parsed.media_type, MediaKind::Tv);
        assert_eq!(parsed.title, "都市古仙医 The Immortal Doctor");
        assert_eq!(parsed.title_cn.as_deref(), Some("都市古仙医"));
        assert_eq!(parsed.title_en.as_deref(), Some("The Immortal Doctor"));
        assert_eq!(parsed.season, Some(1));
        assert_eq!(parsed.episode, Some(235));
        assert_eq!(parsed.year, Some(2024));
        assert_eq!(parsed.resolution.as_deref(), Some("2160p"));
        assert_eq!(parsed.source.as_deref(), Some("WEB-DL"));
        assert_eq!(parsed.video_codec.as_deref(), Some("H265"));
        assert_eq!(parsed.audio_codec.as_deref(), Some("AAC"));
        assert_eq!(parsed.release_group.as_deref(), Some("ADWeb"));
        assert_eq!(parsed.format.as_deref(), Some("mkv"));
        assert!(parsed.is_confident());
    }

    #[test]
    fn test_movie_with_dts_release_group_and_10bit() {
        let parsed =
            parse_media_name("The.Christmas.Ring.2025.1080p.BluRay.x265.10bit.DTS-ADE.mkv");
        assert_eq!(parsed.media_type, MediaKind::Movie);
        assert_eq!(parsed.title, "The Christmas Ring");
        assert_eq!(parsed.title_cn, None);
        assert_eq!(parsed.title_en.as_deref(), Some("The Christmas Ring"));
        assert_eq!(parsed.season, None);
        assert_eq!(parsed.episode, None);
        assert_eq!(parsed.year, Some(2025));
        assert_eq!(parsed.resolution.as_deref(), Some("1080p"));
        assert_eq!(parsed.source.as_deref(), Some("BluRay"));
        assert_eq!(parsed.video_codec.as_deref(), Some("H265"));
        assert_eq!(parsed.color_depth.as_deref(), Some("10bit"));
        assert_eq!(parsed.audio_codec.as_deref(), Some("DTS"));
        assert_eq!(parsed.release_group.as_deref(), Some("ADE"));
        assert_eq!(parsed.format.as_deref(), Some("mkv"));
        assert!(parsed.is_confident());
    }

    #[test]
    fn test_existing_sample_folders() {
        let p1 = parse_media_name("吞噬星空.Swallowed.Star.S05.2024.1080p.WEB-DL.H265.DDP2.0-ADWeb");
        assert_eq!(p1.media_type, MediaKind::Tv);
        assert_eq!(p1.title_cn.as_deref(), Some("吞噬星空"));
        assert_eq!(p1.title_en.as_deref(), Some("Swallowed Star"));
        assert_eq!(p1.season, Some(5));
        assert_eq!(p1.year, Some(2024));
        assert_eq!(p1.resolution.as_deref(), Some("1080p"));
        assert_eq!(p1.source.as_deref(), Some("WEB-DL"));
        assert_eq!(p1.video_codec.as_deref(), Some("H265"));
        assert_eq!(p1.audio_codec.as_deref(), Some("DDP"));
        assert_eq!(p1.release_group.as_deref(), Some("ADWeb"));
        assert_eq!(p1.format, None);

        let p2 =
            parse_media_name("Douse.Koishite.Shimaunda.S01.2025.1080p.CR.WEB-DL.x264.AAC-ADWeb");
        assert_eq!(p2.media_type, MediaKind::Tv);
        assert_eq!(p2.title, "Douse Koishite Shimaunda");
        assert_eq!(p2.season, Some(1));
        assert_eq!(p2.year, Some(2025));
        assert_eq!(p2.video_codec.as_deref(), Some("H264"));
        assert_eq!(p2.release_group.as_deref(), Some("ADWeb"));
    }

    #[test]
    fn test_multiple_years_and_dts_hd() {
        let parsed = parse_media_name(
            "Blade.Runner.2049.2017.2160p.UHD.BluRay.REMUX.HEVC.DTS-HD.MA.7.1-FGT.mkv",
        );
        assert_eq!(parsed.media_type, MediaKind::Movie);
        assert_eq!(parsed.title, "Blade Runner 2049");
        assert_eq!(parsed.year, Some(2017));
        assert_eq!(parsed.resolution.as_deref(), Some("2160p"));
        assert_eq!(parsed.source.as_deref(), Some("BluRay"));
        assert_eq!(parsed.video_codec.as_deref(), Some("H265"));
        assert_eq!(parsed.audio_codec.as_deref(), Some("DTS-HD"));
        assert_eq!(parsed.release_group.as_deref(), Some("FGT"));
    }

    #[test]
    fn test_year_as_title_and_protected_hyphen_at_end() {
        let p1 = parse_media_name("2012.1080p.BluRay.x264.mkv");
        assert_eq!(p1.title, "2012");
        assert_eq!(p1.year, None);
        assert_eq!(p1.resolution.as_deref(), Some("1080p"));

        let p2 = parse_media_name("Some.Movie.2024.1080p.WEB-DL.mkv");
        assert_eq!(p2.source.as_deref(), Some("WEB-DL"));
        assert_eq!(p2.release_group, None);
    }

    #[test]
    fn test_chinese_fansub_bracket_group_and_episode() {
        let parsed =
            parse_media_name("[ANi] 葬送的芙莉莲 - 01 [1080P][Baha][WEB-DL][AAC AVC][CHT].mp4");
        assert_eq!(parsed.media_type, MediaKind::Tv);
        assert_eq!(parsed.title_cn.as_deref(), Some("葬送的芙莉莲"));
        assert_eq!(parsed.episode, Some(1));
        assert_eq!(parsed.resolution.as_deref(), Some("1080p"));
        assert_eq!(parsed.source.as_deref(), Some("WEB-DL"));
        assert_eq!(parsed.video_codec.as_deref(), Some("H264"));
        assert_eq!(parsed.audio_codec.as_deref(), Some("AAC"));
        assert_eq!(parsed.release_group.as_deref(), Some("ANi"));
        assert_eq!(parsed.format.as_deref(), Some("mp4"));
    }
}
