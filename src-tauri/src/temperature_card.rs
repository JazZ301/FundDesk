use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::NaiveDate;
use funddesk_core::model::Nav;
use mp4::{AvcConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use openh264::{
    encoder::{BitRate, Encoder, EncoderConfig, FrameRate, UsageType},
    formats::{RgbSliceU8, YUVBuffer},
    OpenH264API,
};
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Cursor,
    path::{Path, PathBuf},
};
use tauri_plugin_dialog::DialogExt;

pub const DAYS: usize = 250;
const WIDTH: usize = 1080;
const HEIGHT: usize = 1920;
const FPS: u32 = 24;
const MIN_SCENE_SECONDS: u32 = 1;
const MAX_SCENE_SECONDS: u32 = 60;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureReading {
    temperature: u32,
    nav_day: String,
    window_start: String,
    rate: f64,
    from_high: f64,
    source: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureCard {
    pub expected_day: String,
    pub reading: Option<TemperatureReading>,
    pub message: Option<String>,
}

pub fn reading(navs: &[Nav], today: &str) -> Result<TemperatureReading, &'static str> {
    let distinct = navs
        .iter()
        .filter(|nav| {
            nav.day.as_str() <= today
                && nav.value > Decimal::ZERO
                && NaiveDate::parse_from_str(&nav.day, "%Y-%m-%d").is_ok()
        })
        .map(|nav| (nav.day.as_str(), nav))
        .collect::<BTreeMap<_, _>>();
    if distinct.len() < DAYS {
        return Err("有效历史净值不足 250 个交易日");
    }

    let mut window = distinct.values().rev().take(DAYS).rev();
    let first = window.next().expect("window size already checked");
    let mut value = 1.0_f64;
    let mut low = value;
    let mut high = value;
    let mut rate = 0.0;
    for nav in window {
        rate = nav
            .rate
            .and_then(|rate| rate.to_f64())
            .filter(|rate| *rate > -100.0)
            .ok_or("历史净值涨跌数据不完整，无法计算复权温度")?;
        value *= 1.0 + rate / 100.0;
        low = low.min(value);
        high = high.max(value);
    }
    if high - low <= f64::EPSILON {
        return Err("复权净值区间高点与低点相同");
    }
    let last = distinct.last_key_value().expect("window is nonempty").1;
    Ok(TemperatureReading {
        temperature: ((value - low) / (high - low) * 100.0).round() as u32,
        nav_day: last.day.clone(),
        window_start: first.day.clone(),
        rate,
        from_high: (value / high - 1.0) * 100.0,
        source: last.source.clone(),
    })
}

#[tauri::command]
pub async fn choose_temperature_folder(
    window: tauri::WebviewWindow,
) -> Result<Option<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("选择温度卡导出位置")
            .blocking_pick_folder()
            .map(|folder| folder.into_path().map_err(|error| error.to_string()))
            .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardAssets {
    code: String,
    name: String,
    day: String,
    cover: String,
    video: bool,
    seconds_per_scene: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureVideoCard {
    code: String,
    name: String,
    day: String,
    cover: String,
}

#[tauri::command]
pub async fn write_temperature_assets(
    folder: PathBuf,
    assets: CardAssets,
) -> Result<Vec<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || export(folder, assets))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn write_temperature_video(
    folder: PathBuf,
    cards: Vec<TemperatureVideoCard>,
    seconds_per_scene: u32,
) -> Result<PathBuf, String> {
    tauri::async_runtime::spawn_blocking(move || export_video(folder, cards, seconds_per_scene))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn create_temperature_export_folder(parent: PathBuf) -> Result<PathBuf, String> {
    tauri::async_runtime::spawn_blocking(move || create_export_folder(&parent))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn open_temperature_folder(folder: PathBuf) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("导出文件夹不存在或已被移动。".into());
    }
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|error| error.to_string())
}

fn create_export_folder(parent: &Path) -> Result<PathBuf, String> {
    if !parent.is_dir() {
        return Err("导出位置不是有效文件夹。".into());
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S");
    for attempt in 1..=100 {
        let suffix = if attempt == 1 {
            String::new()
        } else {
            format!("_{attempt}")
        };
        let folder = parent.join(format!("红利定投温度_{stamp}{suffix}"));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("无法创建导出文件夹：{error}")),
        }
    }
    Err("无法创建不重名的导出文件夹，请稍后重试。".into())
}

fn export(folder: PathBuf, assets: CardAssets) -> Result<Vec<PathBuf>, String> {
    if assets.code.len() != 6
        || !assets.code.bytes().all(|byte| byte.is_ascii_digit())
        || assets.day.len() != 10
        || NaiveDate::parse_from_str(&assets.day, "%Y-%m-%d").is_err()
    {
        return Err("温度卡导出参数无效".into());
    }
    validate_scene_seconds(assets.seconds_per_scene)?;
    if !folder.is_dir() {
        return Err("导出文件夹不存在或已被移动。".into());
    }

    let cover = png_bytes(&assets.cover)?;
    let name = fund_name(&assets.name)?;
    let stem = format!("红利定投温度_{}_{}", name, assets.day);
    let mut files = Vec::with_capacity(2);
    let cover_path = unique_path(&folder, &stem, "png");
    std::fs::write(&cover_path, cover).map_err(|error| format!("保存封面失败：{error}"))?;
    files.push(cover_path);
    if assets.video {
        let video = video(&[assets.cover], assets.seconds_per_scene)
            .map_err(|error| format!("生成 MP4 失败：{error}"))?;
        let video_path = unique_path(&folder, &stem, "mp4");
        std::fs::write(&video_path, video).map_err(|error| format!("保存视频失败：{error}"))?;
        files.push(video_path);
    }
    Ok(files)
}

fn export_video(
    folder: PathBuf,
    cards: Vec<TemperatureVideoCard>,
    seconds_per_scene: u32,
) -> Result<PathBuf, String> {
    if cards.is_empty() || cards.len() > 50 {
        return Err("合并视频的基金数量无效".into());
    }
    validate_scene_seconds(seconds_per_scene)?;
    if !folder.is_dir() {
        return Err("导出文件夹不存在或已被移动。".into());
    }

    let mut codes = Vec::with_capacity(cards.len());
    let mut names = Vec::with_capacity(cards.len());
    let mut covers = Vec::with_capacity(cards.len());
    let mut latest_day = String::new();
    for card in cards {
        if card.code.len() != 6
            || !card.code.bytes().all(|byte| byte.is_ascii_digit())
            || card.day.len() != 10
            || NaiveDate::parse_from_str(&card.day, "%Y-%m-%d").is_err()
        {
            return Err("温度卡视频参数无效".into());
        }
        if codes.contains(&card.code) {
            return Err("合并视频包含重复基金".into());
        }
        let name = fund_name(&card.name)?;
        png_bytes(&card.cover)?;
        if card.day > latest_day {
            latest_day = card.day.clone();
        }
        codes.push(card.code);
        names.push(name);
        covers.push(card.cover);
    }

    let movie =
        video(&covers, seconds_per_scene).map_err(|error| format!("合成 MP4 失败：{error}"))?;
    let stem = if covers.len() == 1 {
        format!("红利定投温度_{}_{}", names[0], latest_day)
    } else {
        format!("红利定投温度_合集_{}只_{}", covers.len(), latest_day)
    };
    let path = unique_path(&folder, &stem, "mp4");
    std::fs::write(&path, movie).map_err(|error| format!("保存视频失败：{error}"))?;
    Ok(path)
}

fn fund_name(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 60 {
        return Err("温度卡基金名称无效".into());
    }
    let name = value
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect::<String>();
    let name = name.trim_matches(|character| character == ' ' || character == '.');
    if name.is_empty() {
        return Err("温度卡基金名称无效".into());
    }
    Ok(name.to_string())
}

fn unique_path(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    let mut path = folder.join(format!("{stem}.{extension}"));
    let mut suffix = 2;
    while path.exists() {
        path = folder.join(format!("{stem}_{suffix}.{extension}"));
        suffix += 1;
    }
    path
}

fn validate_scene_seconds(seconds: u32) -> Result<(), String> {
    if !(MIN_SCENE_SECONDS..=MAX_SCENE_SECONDS).contains(&seconds) {
        return Err(format!(
            "每页时长需在 {MIN_SCENE_SECONDS}–{MAX_SCENE_SECONDS} 秒之间"
        ));
    }
    Ok(())
}

fn png_bytes(text: &str) -> Result<Vec<u8>, String> {
    let bytes = (text.len() <= 12_000_000)
        .then(|| STANDARD.decode(text).ok())
        .flatten()
        .filter(|bytes| {
            bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                && bytes.get(16..20) == Some(&(WIDTH as u32).to_be_bytes())
                && bytes.get(20..24) == Some(&(HEIGHT as u32).to_be_bytes())
        });
    bytes.ok_or_else(|| "温度卡图像尺寸或格式有误".into())
}

fn video(scenes: &[String], seconds_per_scene: u32) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if scenes.is_empty() {
        return Err("视频缺少画面".into());
    }
    let config = EncoderConfig::new()
        .usage_type(UsageType::ScreenContentRealTime)
        .bitrate(BitRate::from_bps(2_000_000))
        .skip_frames(false)
        .max_frame_rate(FrameRate::from_hz(FPS as f32));
    let mut encoder = Encoder::with_api_config(OpenH264API::from_source(), config)?;
    let mut sink = Cursor::new(Vec::new());
    let mut writer = Mp4Writer::write_start(
        &mut sink,
        &Mp4Config {
            major_brand: "isom".parse()?,
            minor_version: 512,
            compatible_brands: vec!["isom".parse()?, "avc1".parse()?, "mp41".parse()?],
            timescale: FPS,
        },
    )?;

    let mut frame_number = 0;
    for scene in scenes {
        let mut decoder = png::Decoder::new(Cursor::new(png_bytes(scene)?));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let mut decoded = vec![0; reader.output_buffer_size().ok_or("图像过大")?];
        let info = reader.next_frame(&mut decoded)?;
        let pixels = &decoded[..info.buffer_size()];
        let rgb;
        let data = match info.color_type {
            png::ColorType::Rgb => pixels,
            png::ColorType::Rgba => {
                rgb = pixels
                    .chunks_exact(4)
                    .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
                    .collect::<Vec<_>>();
                &rgb
            }
            _ => return Err("图像缺少 RGB 色彩".into()),
        };
        let yuv = YUVBuffer::from_rgb_source(RgbSliceU8::new(data, (WIDTH, HEIGHT)));
        encoder.force_intra_frame();
        for _ in 0..seconds_per_scene * FPS {
            let bitstream = encoder.encode(&yuv)?;
            let mut sample = Vec::new();
            let (mut sps, mut pps, mut sync) = (None, None, false);
            for layer in (0..bitstream.num_layers()).filter_map(|index| bitstream.layer(index)) {
                for nal in (0..layer.nal_count()).filter_map(|index| layer.nal_unit(index)) {
                    let nal = nal
                        .strip_prefix(&[0, 0, 0, 1])
                        .or_else(|| nal.strip_prefix(&[0, 0, 1]))
                        .ok_or("H.264 帧格式有误")?;
                    match nal.first().map(|byte| byte & 31) {
                        Some(7) => sps = Some(nal.to_vec()),
                        Some(8) => pps = Some(nal.to_vec()),
                        Some(kind) => {
                            sync |= kind == 5;
                            sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                            sample.extend_from_slice(nal);
                        }
                        None => return Err("H.264 帧为空".into()),
                    }
                }
            }
            if frame_number == 0 {
                writer.add_track(&TrackConfig {
                    timescale: FPS,
                    ..TrackConfig::from(AvcConfig {
                        width: WIDTH as u16,
                        height: HEIGHT as u16,
                        seq_param_set: sps.ok_or("缺少 H.264 SPS")?,
                        pic_param_set: pps.ok_or("缺少 H.264 PPS")?,
                    })
                })?;
            }
            if sample.is_empty() {
                return Err("H.264 编码返回空帧".into());
            }
            writer.write_sample(
                1,
                &Mp4Sample {
                    start_time: frame_number,
                    duration: 1,
                    rendering_offset: 0,
                    is_sync: sync,
                    bytes: sample.into(),
                },
            )?;
            frame_number += 1;
        }
    }
    writer.write_end()?;
    Ok(sink.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, Days, Weekday};

    fn history() -> Vec<Nav> {
        NaiveDate::from_ymd_opt(2025, 1, 1)
            .unwrap()
            .iter_days()
            .filter(|day| !matches!(day.weekday(), Weekday::Sat | Weekday::Sun))
            .take(DAYS)
            .map(|day| Nav {
                day: day.to_string(),
                value: Decimal::ONE,
                rate: Some(Decimal::ZERO),
                annualized_rate: None,
                cumulative_value: None,
                source: "测试".into(),
            })
            .collect()
    }

    #[test]
    fn compounds_published_rates_and_ignores_unit_nav_drops_and_future_rows() {
        let mut rows = history();
        rows[DAYS - 2].rate = Some(Decimal::from(20));
        rows[DAYS - 1].rate = Some(Decimal::from(-10));
        rows[DAYS - 1].value = Decimal::new(5, 1);
        let nav_day = rows[DAYS - 1].day.clone();
        let mut future = rows[DAYS - 1].clone();
        future.day =
            (NaiveDate::parse_from_str(&nav_day, "%Y-%m-%d").unwrap() + Days::new(1)).to_string();
        future.rate = Some(Decimal::from(60));
        rows.insert(0, future);

        let result = reading(&rows, &nav_day).unwrap();
        assert_eq!(result.temperature, 40);
        assert_eq!(result.nav_day, nav_day);
        assert_eq!(result.rate, -10.0);
        assert!((result.from_high - -10.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_short_flat_or_incomplete_histories() {
        let mut rows = history();
        let today = rows[DAYS - 1].day.clone();
        assert_eq!(
            reading(&rows[..DAYS - 1], &today).err(),
            Some("有效历史净值不足 250 个交易日")
        );
        assert_eq!(
            reading(&rows, &today).err(),
            Some("复权净值区间高点与低点相同")
        );
        rows[DAYS / 2].rate = None;
        assert_eq!(
            reading(&rows, &today).err(),
            Some("历史净值涨跌数据不完整，无法计算复权温度")
        );
    }

    #[test]
    fn rejects_scene_durations_outside_supported_range() {
        assert!(validate_scene_seconds(0).is_err());
        assert!(validate_scene_seconds(MIN_SCENE_SECONDS).is_ok());
        assert!(validate_scene_seconds(MAX_SCENE_SECONDS).is_ok());
        assert!(validate_scene_seconds(MAX_SCENE_SECONDS + 1).is_err());
    }

    #[test]
    fn encodes_a_five_second_h264_mp4_without_burned_in_subtitles() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; WIDTH * HEIGHT * 3])
            .unwrap();
        let frame = STANDARD.encode(png);
        let media = video(&[frame], 5).unwrap();
        let len = media.len() as u64;
        let mut reader = mp4::Mp4Reader::read_header(Cursor::new(media), len).unwrap();
        let track = &reader.tracks()[&1];
        assert_eq!(track.media_type().unwrap(), mp4::MediaType::H264);
        assert_eq!(
            (track.width(), track.height()),
            (WIDTH as u16, HEIGHT as u16)
        );
        assert_eq!(track.duration().as_secs(), 5);
        assert!(reader.read_sample(1, 1).unwrap().unwrap().is_sync);
    }

    #[test]
    fn combines_multiple_cards_into_one_continuous_video() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; WIDTH * HEIGHT * 3])
            .unwrap();
        let frame = STANDARD.encode(png);
        let media = video(&[frame.clone(), frame], 4).unwrap();
        let len = media.len() as u64;
        let mut reader = mp4::Mp4Reader::read_header(Cursor::new(media), len).unwrap();
        let track = &reader.tracks()[&1];
        assert_eq!(track.duration().as_secs(), 8);
        assert!(reader.read_sample(1, 1).unwrap().unwrap().is_sync);
        assert!(reader.read_sample(1, 4 * FPS + 1).unwrap().unwrap().is_sync);
    }

    #[test]
    fn exports_one_collection_video_for_multiple_cards() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; WIDTH * HEIGHT * 3])
            .unwrap();
        let cover = STANDARD.encode(png);
        let folder = tempfile::tempdir().unwrap();
        let path = export_video(
            folder.path().to_path_buf(),
            vec![
                TemperatureVideoCard {
                    code: "008163".into(),
                    name: "南方红利低波".into(),
                    day: "2026-11-30".into(),
                    cover: cover.clone(),
                },
                TemperatureVideoCard {
                    code: "012708".into(),
                    name: "东方红红利低波".into(),
                    day: "2026-12-01".into(),
                    cover,
                },
            ],
            5,
        )
        .unwrap();
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            "红利定投温度_合集_2只_2026-12-01.mp4"
        );
        let media = std::fs::read(&path).unwrap();
        let len = media.len() as u64;
        let reader = mp4::Mp4Reader::read_header(Cursor::new(media), len).unwrap();
        assert_eq!(reader.tracks()[&1].duration().as_secs(), 10);
    }

    #[test]
    fn exports_cover_and_video_for_a_single_card() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; WIDTH * HEIGHT * 3])
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let output = export(
            folder.path().to_path_buf(),
            CardAssets {
                code: "008163".into(),
                name: "南方红利低波".into(),
                day: "2026-11-30".into(),
                cover: STANDARD.encode(png),
                video: true,
                seconds_per_scene: 5,
            },
        )
        .unwrap();
        let extensions = output
            .iter()
            .map(|path| path.extension().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert!(extensions.contains(&"png".to_string()));
        assert!(extensions.contains(&"mp4".to_string()));
        assert_eq!(extensions.len(), 2);
        assert!(output
            .iter()
            .all(|path| path.parent() == Some(folder.path())));
        let names = output
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert!(names.contains(&"红利定投温度_南方红利低波_2026-11-30.png".to_string()));
        assert!(names.contains(&"红利定投温度_南方红利低波_2026-11-30.mp4".to_string()));
        assert!(names.iter().all(|name| !name.contains("008163")));
    }

    #[test]
    fn creates_one_unique_batch_folder_for_multiple_cards() {
        let parent = tempfile::tempdir().unwrap();
        let output = create_export_folder(parent.path()).unwrap();
        assert!(output.starts_with(parent.path()));
        assert!(output.is_dir());
        let second = create_export_folder(parent.path()).unwrap();
        assert_ne!(output, second);
        assert!(second.is_dir());
    }

    #[test]
    fn writes_multiple_cards_into_the_same_folder() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; WIDTH * HEIGHT * 3])
            .unwrap();
        let cover = STANDARD.encode(png);
        let parent = tempfile::tempdir().unwrap();
        let folder = create_export_folder(parent.path()).unwrap();
        let first = export(
            folder.clone(),
            CardAssets {
                code: "008163".into(),
                name: "同名红利".into(),
                day: "2026-11-30".into(),
                cover: cover.clone(),
                video: false,
                seconds_per_scene: 5,
            },
        )
        .unwrap();
        let second = export(
            folder.clone(),
            CardAssets {
                code: "012708".into(),
                name: "同名红利".into(),
                day: "2026-11-30".into(),
                cover,
                video: false,
                seconds_per_scene: 5,
            },
        )
        .unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert_eq!(first[0].parent(), Some(folder.as_path()));
        assert_eq!(second[0].parent(), Some(folder.as_path()));
        let names = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"红利定投温度_同名红利_2026-11-30.png".to_string()));
        assert!(names.contains(&"红利定投温度_同名红利_2026-11-30_2.png".to_string()));
        assert!(names
            .iter()
            .all(|name| !name.contains("008163") && !name.contains("012708")));
        assert_eq!(parent.path().read_dir().unwrap().count(), 1);
    }
}
