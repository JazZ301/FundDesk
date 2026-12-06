use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri_plugin_dialog::DialogExt;

const WIDTH: usize = 1080;
const HEIGHT: usize = 1920;

#[tauri::command]
pub async fn choose_red_index_poster_folder(
    window: tauri::WebviewWindow,
) -> Result<Option<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("选择红利指数海报导出位置")
            .blocking_pick_folder()
            .map(|folder| folder.into_path().map_err(|error| error.to_string()))
            .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedIndexPosterAssets {
    name: String,
    code: String,
    day: String,
    cover: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedIndexPosterBatch {
    folder: PathBuf,
    files: Vec<PathBuf>,
}

#[tauri::command]
pub async fn write_red_index_posters(
    folder: PathBuf,
    assets: Vec<RedIndexPosterAssets>,
) -> Result<RedIndexPosterBatch, String> {
    tauri::async_runtime::spawn_blocking(move || export(folder, assets))
        .await
        .map_err(|error| error.to_string())?
}

fn export(
    folder: PathBuf,
    assets: Vec<RedIndexPosterAssets>,
) -> Result<RedIndexPosterBatch, String> {
    if assets.is_empty() || assets.len() > 8 {
        return Err("海报导出数量无效".into());
    }
    let mut posters = Vec::with_capacity(assets.len());
    let mut codes = Vec::with_capacity(assets.len());
    let mut batch_day = String::new();
    for asset in assets {
        let name = asset.name.trim();
        if name.is_empty()
            || name.chars().count() > 40
            || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        {
            return Err("海报指数名称无效".into());
        }
        if asset.code.len() < 4
            || asset.code.len() > 8
            || !asset.code.bytes().all(|byte| byte.is_ascii_alphanumeric())
            || NaiveDate::parse_from_str(&asset.day, "%Y-%m-%d").is_err()
        {
            return Err("海报导出参数无效".into());
        }
        if codes.contains(&asset.code) {
            return Err("海报指数代码重复".into());
        }
        if batch_day.is_empty() {
            batch_day = asset.day.clone();
        }
        codes.push(asset.code.clone());
        posters.push((
            format!("红利指数估值_{}_{}", name, asset.day),
            png_bytes(&asset.cover)?,
        ));
    }
    let output = tempfile::Builder::new()
        .prefix(&format!("红利指数估值_四指数_{batch_day}_"))
        .tempdir_in(folder)
        .map_err(|error| format!("无法创建导出文件夹：{error}"))?;
    let mut files = Vec::with_capacity(posters.len());
    for (stem, cover) in posters {
        let path = output.path().join(format!("{stem}.png"));
        std::fs::write(&path, cover).map_err(|error| format!("保存海报失败：{error}"))?;
        files.push(path);
    }
    let folder = output.keep();
    Ok(RedIndexPosterBatch { folder, files })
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
    bytes.ok_or_else(|| "海报图像尺寸或格式有误".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_a_1080_by_1920_png_poster_for_each_index() {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![244; WIDTH * HEIGHT * 3])
            .unwrap();
        let cover = STANDARD.encode(png);
        let folder = tempfile::tempdir().unwrap();
        let output = export(
            folder.path().to_path_buf(),
            vec![
                RedIndexPosterAssets {
                    name: "中证红利".into(),
                    code: "000922".into(),
                    day: "2026-12-01".into(),
                    cover: cover.clone(),
                },
                RedIndexPosterAssets {
                    name: "红利低波".into(),
                    code: "H30269".into(),
                    day: "2026-12-01".into(),
                    cover: cover.clone(),
                },
                RedIndexPosterAssets {
                    name: "红利低波100".into(),
                    code: "930955".into(),
                    day: "2026-12-01".into(),
                    cover: cover.clone(),
                },
                RedIndexPosterAssets {
                    name: "东证红利低波".into(),
                    code: "931446".into(),
                    day: "2026-12-01".into(),
                    cover,
                },
            ],
        )
        .unwrap();
        assert_eq!(output.files.len(), 4);
        assert!(output
            .folder
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("红利指数估值_四指数_2026-12-01_"));
        let names = std::fs::read_dir(&output.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 4);
        for (name, code) in [
            ("中证红利", "000922"),
            ("红利低波", "H30269"),
            ("红利低波100", "930955"),
            ("东证红利低波", "931446"),
        ] {
            assert!(names.contains(&format!("红利指数估值_{name}_2026-12-01.png")));
            assert!(!names.iter().any(|file| file.contains(code)));
        }
    }

    #[test]
    fn rejects_duplicate_index_codes() {
        let folder = tempfile::tempdir().unwrap();
        let cover = test_cover();
        let error = export(
            folder.path().to_path_buf(),
            vec![
                RedIndexPosterAssets {
                    name: "红利低波".into(),
                    code: "H30269".into(),
                    day: "2026-12-01".into(),
                    cover: cover.clone(),
                },
                RedIndexPosterAssets {
                    name: "红利低波".into(),
                    code: "H30269".into(),
                    day: "2026-12-01".into(),
                    cover,
                },
            ],
        )
        .unwrap_err();
        assert!(error.contains("重复"));
    }

    fn test_cover() -> String {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, WIDTH as u32, HEIGHT as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![244; WIDTH * HEIGHT * 3])
            .unwrap();
        STANDARD.encode(png)
    }
}
