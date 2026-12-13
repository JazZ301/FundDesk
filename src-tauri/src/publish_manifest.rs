use std::path::PathBuf;

#[tauri::command]
pub fn write_publish_manifest(folder: PathBuf, manifest: String) -> Result<PathBuf, String> {
    if !folder.is_dir() {
        return Err("发布包文件夹不存在或已被移动。".into());
    }
    if manifest.len() > 2_000_000 {
        return Err("发布包清单过大。".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(&manifest).map_err(|error| format!("发布包清单格式有误：{error}"))?;
    let path = folder.join("manifest.json");
    let temporary = folder.join(".manifest.json.tmp");
    let bytes = serde_json::to_vec_pretty(&value)
        .map_err(|error| format!("发布包清单序列化失败：{error}"))?;
    std::fs::write(&temporary, bytes).map_err(|error| format!("写入发布包清单失败：{error}"))?;
    std::fs::rename(&temporary, &path).map_err(|error| format!("保存发布包清单失败：{error}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_manifest_json_into_the_package_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = write_publish_manifest(
            folder.path().to_path_buf(),
            r#"{"schemaVersion":1,"slots":[{"file":"a.png"}]}"#.into(),
        )
        .unwrap();
        assert_eq!(path.file_name().unwrap(), "manifest.json");
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["schemaVersion"], 1);
        assert_eq!(value["slots"][0]["file"], "a.png");
        assert!(!folder.path().join(".manifest.json.tmp").exists());
    }

    #[test]
    fn rejects_invalid_manifest_json() {
        let folder = tempfile::tempdir().unwrap();
        let error =
            write_publish_manifest(folder.path().to_path_buf(), "{not-json".into()).unwrap_err();
        assert!(error.contains("格式有误"));
    }

    #[test]
    fn rejects_a_missing_folder() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("missing");
        let error = write_publish_manifest(missing, "{}".into()).unwrap_err();
        assert!(error.contains("不存在"));
    }
}
