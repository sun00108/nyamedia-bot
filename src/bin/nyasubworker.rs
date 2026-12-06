use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

use nyamedia_bot::media_parser::{
    is_known_media_extension, parse_media_name, MediaKind, ParsedMediaName,
};
use regex::Regex;
use reqwest;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize, Serialize, Clone)]
struct Config {
    source_dir: String,
    tmdb_api_key: String,
    #[serde(default)]
    rules: Vec<ArchiveRule>,
}

#[derive(Deserialize, Serialize, Clone)]
struct ArchiveRule {
    folder_name: String,
    chinese_name: String,
    target_dir: String,
    pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    year: Option<u32>,
}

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

fn load_config(path: &str) -> Result<Config, Box<dyn Error>> {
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

fn save_config(config: &Config, path: &str) -> Result<(), Box<dyn Error>> {
    let content = toml::to_string(config)?;
    fs::write(path, content)?;
    println!("Config saved to: {}", path);
    Ok(())
}

/// 结合目录分类前缀（如 tv_US / movie_JP）与文件名解析结果判定媒体类型
fn resolve_media_kind(category_name: &str, parsed: &ParsedMediaName) -> MediaKind {
    let lower = category_name.to_ascii_lowercase();
    if lower.starts_with("movie") {
        MediaKind::Movie
    } else if lower.starts_with("tv") || lower.starts_with("anime") {
        MediaKind::Tv
    } else {
        parsed.media_type
    }
}

async fn update_rules(config: &mut Config) -> Result<(), Box<dyn Error>> {
    let source_dir = Path::new(&config.source_dir);
    let mut existing_rules: HashMap<String, ArchiveRule> = config
        .rules
        .iter()
        .cloned()
        .map(|r| (r.folder_name.clone(), r))
        .collect();

    let mut updated_rules = Vec::new();

    // 双层遍历：先遍历子文件夹（如 tv_US, movie_JP 等）
    for category_entry in fs::read_dir(source_dir)? {
        let category_entry = category_entry?;
        if category_entry.file_type()?.is_dir() {
            let category_name = category_entry.file_name().to_string_lossy().into_owned();
            let category_path = category_entry.path();

            // 遍历该子文件夹内的媒体文件夹
            for media_entry in fs::read_dir(category_path)? {
                let media_entry = media_entry?;
                if media_entry.file_type()?.is_dir() {
                    let media_name = media_entry.file_name().to_string_lossy().into_owned();
                    let full_folder_name = format!("{}/{}", category_name, media_name);

                    // 检查规则是否已存在，直接复用
                    if let Some(existing_rule) = existing_rules.remove(&full_folder_name) {
                        updated_rules.push(existing_rule);
                        continue;
                    }

                    // 使用「剥洋葱 + 锚点截断」算法解析文件夹名
                    let parsed = parse_media_name(&media_name);
                    let media_kind = resolve_media_kind(&category_name, &parsed);
                    println!(
                        "Parsed folder '{}': type={:?}, title='{}', cn={:?}, en={:?}, S={:?}, E={:?}, year={:?}, res={:?}, src={:?}, vcodec={:?}, acodec={:?}, group={:?}, confidence={:.2}",
                        media_name,
                        media_kind,
                        parsed.title,
                        parsed.title_cn,
                        parsed.title_en,
                        parsed.season,
                        parsed.episode,
                        parsed.year,
                        parsed.resolution,
                        parsed.source,
                        parsed.video_codec,
                        parsed.audio_codec,
                        parsed.release_group,
                        parsed.confidence
                    );

                    if !parsed.is_confident() {
                        println!(
                            "Warning: low confidence ({:.2}) for folder '{}'; manual review or LLM fallback recommended",
                            parsed.confidence, media_name
                        );
                    }

                    // 基于解析出的中/英文候选名与年份查询 TMDB
                    let chinese_name =
                        query_tmdb_from_parsed(&parsed, media_kind, &config.tmdb_api_key)
                            .await
                            .unwrap_or_else(|err| {
                                println!("TMDB lookup failed for '{}': {}", media_name, err);
                                String::new()
                            });

                    let media_type_str = match media_kind {
                        MediaKind::Tv => "tv",
                        MediaKind::Movie => "movie",
                    };

                    updated_rules.push(ArchiveRule {
                        folder_name: full_folder_name,
                        chinese_name,
                        target_dir: format!("/data/{}", category_name), // 根据子文件夹自动生成
                        pattern: String::from(r"S(\d+)E(\d+)"),
                        media_type: Some(media_type_str.to_string()),
                        year: parsed.year,
                    });
                }
            }
        }
    }

    // 保留所有未匹配的现有规则
    updated_rules.extend(existing_rules.into_values());

    config.rules = updated_rules;
    Ok(())
}

async fn query_tmdb_from_parsed(
    parsed: &ParsedMediaName,
    media_kind: MediaKind,
    api_key: &str,
) -> Result<String, Box<dyn Error>> {
    if api_key.is_empty() {
        return Err("tmdb_api_key is empty".into());
    }

    let candidates = parsed.search_candidates();
    if candidates.is_empty() {
        return Err("no title candidates extracted".into());
    }

    // 优先带年份搜索，若未命中则降级为不带年份搜索
    for candidate in &candidates {
        if let Some(year) = parsed.year {
            if let Ok(name) = query_tmdb(candidate, media_kind, Some(year), api_key).await {
                return Ok(name);
            }
        }
        if let Ok(name) = query_tmdb(candidate, media_kind, None, api_key).await {
            return Ok(name);
        }
    }

    Err("TMDB query returned no matching results".into())
}

async fn query_tmdb(
    raw_name: &str,
    media_kind: MediaKind,
    year: Option<u32>,
    api_key: &str,
) -> Result<String, Box<dyn Error>> {
    let encoded_query = urlencoding::encode(raw_name);
    let (endpoint, name_field, year_param) = match media_kind {
        MediaKind::Tv => ("tv", "name", "first_air_date_year"),
        MediaKind::Movie => ("movie", "title", "year"),
    };

    let mut url = format!(
        "https://api.themoviedb.org/3/search/{}?language=zh-CN&api_key={}&query={}",
        endpoint, api_key, encoded_query
    );
    if let Some(y) = year {
        url.push_str(&format!("&{}={}", year_param, y));
    }

    println!(
        "Querying TMDB ({}) for: '{}' (year={:?})",
        endpoint, raw_name, year
    );

    let response = reqwest::get(&url).await?.text().await?;
    let json: Value = serde_json::from_str(&response)?;

    if let Some(results) = json["results"].as_array() {
        if let Some(first_result) = results.first() {
            if let Some(chinese_name) = first_result[name_field].as_str() {
                if !chinese_name.is_empty() {
                    return Ok(chinese_name.to_string());
                }
            }
        }
    }

    Err("TMDB query failed".into())
}

fn is_movie_rule(rule: &ArchiveRule) -> bool {
    if let Some(media_type) = &rule.media_type {
        return media_type.eq_ignore_ascii_case("movie");
    }
    rule.folder_name.to_ascii_lowercase().starts_with("movie")
}

fn process_files(config: &Config) -> Result<(), Box<dyn Error>> {
    for rule in &config.rules {
        if rule.chinese_name.is_empty() {
            println!(
                "Skipping folder '{}' as chinese_name is empty",
                rule.folder_name
            );
            continue;
        }

        let source_folder = Path::new(&config.source_dir).join(&rule.folder_name);
        if !source_folder.exists() {
            println!("Source folder not found: {:?}", source_folder);
            continue;
        }

        // 解析目录名本身，以便当单集文件名缺少季号（如 `- 01`）时自动继承目录季号
        let folder_basename = Path::new(&rule.folder_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&rule.folder_name);
        let parsed_folder = parse_media_name(folder_basename);
        let rule_is_movie = is_movie_rule(rule);
        let fallback_re = if rule.pattern.is_empty() {
            None
        } else {
            Regex::new(&rule.pattern).ok()
        };

        for entry in fs::read_dir(&source_folder)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let ext_str = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext_str.is_empty() || !is_known_media_extension(ext_str) {
                continue;
            }

            let parsed_file = parse_media_name(file_name);

            if rule_is_movie || (parsed_file.media_type == MediaKind::Movie && parsed_folder.season.is_none() && fallback_re.as_ref().and_then(|re| re.captures(file_name)).is_none()) {
                // 电影归档：<target_dir>/<chinese_name>/<chinese_name> (year).ext
                let destination = Path::new(&rule.target_dir).join(&rule.chinese_name);
                fs::create_dir_all(&destination)?;

                let year = parsed_file.year.or(rule.year).or(parsed_folder.year);
                let new_file_name = match year {
                    Some(y) => format!("{} ({}).{}", rule.chinese_name, y, ext_str),
                    None => format!("{}.{}", rule.chinese_name, ext_str),
                };

                let new_path = destination.join(&new_file_name);
                if new_path.exists() {
                    println!("File already exists, skipping: {:?}", new_path);
                    continue;
                }

                fs::rename(&path, &new_path)?;
                println!("Moved movie {:?} to {:?}", path, new_path);
                continue;
            }

            // 剧集归档：优先使用新解析器的季/集结果，若缺失则回退到 rule.pattern
            let mut season_num = parsed_file.season.or(parsed_folder.season);
            let mut episode_num = parsed_file.episode;

            if (season_num.is_none() || episode_num.is_none()) && fallback_re.is_some() {
                if let Some(captures) = fallback_re.as_ref().unwrap().captures(file_name) {
                    if season_num.is_none() {
                        season_num = captures.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
                    }
                    if episode_num.is_none() {
                        episode_num = captures.get(2).and_then(|m| m.as_str().parse::<u32>().ok());
                    }
                }
            }

            if let Some(episode) = episode_num {
                let season = season_num.unwrap_or(1);
                let destination = Path::new(&rule.target_dir)
                    .join(&rule.chinese_name)
                    .join(format!("Season {:02}", season));

                fs::create_dir_all(&destination)?;

                let new_file_name = format!(
                    "{} - S{:02}E{:02}.{}",
                    rule.chinese_name, season, episode, ext_str
                );

                let new_path = destination.join(&new_file_name);
                if new_path.exists() {
                    println!("File already exists, skipping: {:?}", new_path);
                    continue;
                }

                fs::rename(&path, &new_path)?;
                println!("Moved episode {:?} to {:?}", path, new_path);
            } else {
                println!(
                    "Skipping '{}' in '{}': unable to determine episode number",
                    file_name, rule.folder_name
                );
            }
        }
    }
    Ok(())
}
