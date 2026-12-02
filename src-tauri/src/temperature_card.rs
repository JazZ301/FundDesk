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
use std::{collections::BTreeMap, io::Cursor, path::PathBuf};
use tauri_plugin_dialog::DialogExt;

pub const DAYS: usize = 250;
const WIDTH: usize = 1080;
const HEIGHT: usize = 1920;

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
    day: String,
    cover: String,
    video: bool,
}

#[tauri::command]
pub async fn write_temperature_assets(
    folder: PathBuf,
    assets: CardAssets,
) -> Result<PathBuf, String> {
    tauri::async_runtime::spawn_blocking(move || export(folder, assets))
        .await
        .map_err(|error| error.to_string())?
}

fn export(folder: PathBuf, assets: CardAssets) -> Result<PathBuf, String> {
    if assets.code.len() != 6
        || !assets.code.bytes().all(|byte| byte.is_ascii_digit())
        || assets.day.len() != 10
        || NaiveDate::parse_from_str(&assets.day, "%Y-%m-%d").is_err()
    {
        return Err("温度卡导出参数无效".into());
    }

    let cover = png_bytes(&assets.cover)?;
    let stem = format!("红利定投温度_{}_{}", assets.code, assets.day);
    let output = tempfile::Builder::new()
        .prefix(&format!("{stem}_"))
        .tempdir_in(folder)
        .map_err(|error| format!("无法创建导出文件夹：{error}"))?;
    let write = |extension: &str, bytes: &[u8]| {
        std::fs::write(output.path().join(format!("{stem}.{extension}")), bytes)
            .map_err(|error| format!("保存 {extension} 失败：{error}"))
    };

    write("png", &cover)?;
    if assets.video {
        let video = video(&assets.cover).map_err(|error| format!("生成 MP4 失败：{error}"))?;
        write("mp4", &video)?;
    }
    Ok(output.keep())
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

fn video(scene: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    const FPS: u32 = 24;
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
    for _ in 0..15 * FPS {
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
    fn encodes_a_fifteen_second_h264_mp4_without_burned_in_subtitles() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; WIDTH * HEIGHT * 3])
            .unwrap();
        let frame = STANDARD.encode(png);
        let media = video(&frame).unwrap();
        let len = media.len() as u64;
        let mut reader = mp4::Mp4Reader::read_header(Cursor::new(media), len).unwrap();
        let track = &reader.tracks()[&1];
        assert_eq!(track.media_type().unwrap(), mp4::MediaType::H264);
        assert_eq!(
            (track.width(), track.height()),
            (WIDTH as u16, HEIGHT as u16)
        );
        assert_eq!(track.duration().as_secs(), 15);
        assert!(reader.read_sample(1, 1).unwrap().unwrap().is_sync);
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
                day: "2026-11-30".into(),
                cover: STANDARD.encode(png),
                video: true,
            },
        )
        .unwrap();
        let extensions = std::fs::read_dir(output)
            .unwrap()
            .map(|entry| {
                entry
                    .unwrap()
                    .path()
                    .extension()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect::<Vec<_>>();
        assert!(extensions.contains(&"png".to_string()));
        assert!(extensions.contains(&"mp4".to_string()));
        assert_eq!(extensions.len(), 2);
    }
}
