use base64::Engine as _;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const COMMUNITY_QR_CHANNEL: &str = "wechat-group";
pub const COMMUNITY_QR_MAX_BYTES: usize = 512 * 1024;
pub const COMMUNITY_QR_DEFAULT_TTL_DAYS: i64 = 7;
pub const COMMUNITY_QR_MAX_TTL_SECONDS: i64 = 30 * 24 * 3600;

const COMMUNITY_QR_DIR: &str = "community";
const COMMUNITY_QR_META_FILE: &str = "wechat-group.json";
const COMMUNITY_QR_IMAGE_FILE: &str = "wechat-group.img";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommunityQrMeta {
    pub version: String,
    pub updated_at: String,
    pub updated_at_unix: i64,
    pub updated_by: String,
    pub content_type: String,
    pub sha256: String,
    pub size: usize,
    pub expires_at: String,
    pub expires_at_unix: i64,
}

pub fn meta_path(data_root: &Path) -> PathBuf {
    data_root
        .join(COMMUNITY_QR_DIR)
        .join(COMMUNITY_QR_META_FILE)
}

pub fn image_path(data_root: &Path) -> PathBuf {
    data_root
        .join(COMMUNITY_QR_DIR)
        .join(COMMUNITY_QR_IMAGE_FILE)
}

pub fn read_meta(data_root: &Path) -> Option<CommunityQrMeta> {
    let raw = std::fs::read_to_string(meta_path(data_root)).ok()?;
    let meta: CommunityQrMeta = serde_json::from_str(&raw).ok()?;
    if meta.version.trim().is_empty()
        || meta.content_type.trim().is_empty()
        || meta.expires_at_unix <= 0
    {
        return None;
    }
    Some(meta)
}

pub fn image_exists(data_root: &Path) -> bool {
    image_path(data_root).is_file()
}

pub fn public_view(meta: Option<&CommunityQrMeta>, image_exists: bool, now_unix: i64) -> Value {
    let Some(meta) = meta.filter(|_| image_exists) else {
        return json!({
            "channel": COMMUNITY_QR_CHANNEL,
            "available": false,
            "expired": false,
            "version": Value::Null,
            "updatedAt": Value::Null,
            "expiresAt": Value::Null,
            "ttlSeconds": 0,
            "imageUrl": Value::Null,
        });
    };
    let expired = meta.expires_at_unix <= now_unix;
    let available = !expired;
    let ttl_seconds = (meta.expires_at_unix - now_unix).max(0);
    json!({
        "channel": COMMUNITY_QR_CHANNEL,
        "available": available,
        "expired": expired,
        "version": meta.version,
        "updatedAt": meta.updated_at,
        "expiresAt": meta.expires_at,
        "ttlSeconds": ttl_seconds,
        "imageUrl": if available {
            Value::String(format!("/api/community/qr/image?v={}", meta.version))
        } else {
            Value::Null
        },
    })
}

pub fn detect_image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

pub fn decode_upload(raw: &str) -> Result<(Vec<u8>, &'static str), String> {
    let trimmed = raw.trim();
    let payload = if let Some(rest) = trimmed.strip_prefix("data:") {
        let Some((_, encoded)) = rest.split_once(',') else {
            return Err("图片 Data URL 格式无效。".to_string());
        };
        encoded
    } else {
        trimmed
    };
    if payload.is_empty() {
        return Err("缺少二维码图片内容。".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .map_err(|_| "二维码图片不是有效的 Base64 数据。".to_string())?;
    if bytes.is_empty() {
        return Err("二维码图片内容为空。".to_string());
    }
    if bytes.len() > COMMUNITY_QR_MAX_BYTES {
        return Err(format!(
            "二维码图片过大（{} 字节），上限为 {} 字节。",
            bytes.len(),
            COMMUNITY_QR_MAX_BYTES
        ));
    }
    let content_type = detect_image_type(&bytes)
        .ok_or_else(|| "仅支持 PNG、JPEG 或 WebP 格式的二维码图片。".to_string())?;
    Ok((bytes, content_type))
}

pub fn resolve_expiry(
    expires_at: Option<&str>,
    ttl_days: Option<i64>,
    now_unix: i64,
) -> Result<i64, String> {
    if let Some(value) = expires_at.map(str::trim).filter(|value| !value.is_empty()) {
        let parsed = DateTime::parse_from_rfc3339(value)
            .map_err(|_| "expiresAt 需为 RFC 3339 时间，例如 2026-12-23T12:00:00Z。".to_string())?;
        let unix = parsed.timestamp();
        if unix <= now_unix {
            return Err("过期时间必须晚于当前时间。".to_string());
        }
        if unix > now_unix + COMMUNITY_QR_MAX_TTL_SECONDS {
            return Err("过期时间最长为 30 天。".to_string());
        }
        return Ok(unix);
    }
    let days = ttl_days.unwrap_or(COMMUNITY_QR_DEFAULT_TTL_DAYS);
    if !(1..=30).contains(&days) {
        return Err("ttlDays 范围为 1–30 天。".to_string());
    }
    Ok(now_unix + days * 24 * 3600)
}

pub fn format_rfc3339(unix: i64) -> String {
    DateTime::<Utc>::from_timestamp(unix, 0)
        .map(|time| time.to_rfc3339_opts(SecondsFormat::Secs, true))
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string())
}

pub fn save(data_root: &Path, meta: &CommunityQrMeta, bytes: &[u8]) -> Result<(), String> {
    let dir = data_root.join(COMMUNITY_QR_DIR);
    std::fs::create_dir_all(&dir).map_err(|error| format!("无法创建社群二维码目录：{error}"))?;
    let temp_suffix = format!(".tmp-{}-{}", std::process::id(), meta.version);
    let image_tmp = dir.join(format!("{COMMUNITY_QR_IMAGE_FILE}{temp_suffix}"));
    let meta_tmp = dir.join(format!("{COMMUNITY_QR_META_FILE}{temp_suffix}"));
    std::fs::write(&image_tmp, bytes).map_err(|error| format!("写入二维码图片失败：{error}"))?;
    let meta_json =
        serde_json::to_vec(meta).map_err(|error| format!("序列化二维码元数据失败：{error}"))?;
    std::fs::write(&meta_tmp, meta_json)
        .map_err(|error| format!("写入二维码元数据失败：{error}"))?;
    std::fs::rename(&image_tmp, image_path(data_root))
        .map_err(|error| format!("替换二维码图片失败：{error}"))?;
    std::fs::rename(&meta_tmp, meta_path(data_root))
        .map_err(|error| format!("替换二维码元数据失败：{error}"))?;
    Ok(())
}

pub fn remove(data_root: &Path) -> Result<bool, String> {
    let mut removed = false;
    for path in [meta_path(data_root), image_path(data_root)] {
        match std::fs::remove_file(&path) {
            Ok(()) => removed = true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("删除社群二维码失败：{error}")),
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_meta(now: i64) -> CommunityQrMeta {
        CommunityQrMeta {
            version: "v1".to_string(),
            updated_at: format_rfc3339(now),
            updated_at_unix: now,
            updated_by: "admin".to_string(),
            content_type: "image/png".to_string(),
            sha256: "abc".to_string(),
            size: 4,
            expires_at: format_rfc3339(now + 7 * 24 * 3600),
            expires_at_unix: now + 7 * 24 * 3600,
        }
    }

    #[test]
    fn detects_supported_image_types() {
        assert_eq!(
            detect_image_type(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
            Some("image/png")
        );
        assert_eq!(
            detect_image_type(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(detect_image_type(b"RIFF1234WEBPdata"), Some("image/webp"));
        assert_eq!(detect_image_type(b"<svg></svg>"), None);
        assert_eq!(detect_image_type(b""), None);
    }

    #[test]
    fn decodes_plain_and_data_url_uploads() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        let (bytes, kind) = decode_upload(&encoded).unwrap();
        assert_eq!(kind, "image/png");
        assert_eq!(bytes, png);
        let data_url = format!("data:image/png;base64,{encoded}");
        let (bytes, kind) = decode_upload(&data_url).unwrap();
        assert_eq!(kind, "image/png");
        assert_eq!(bytes, png);
        assert!(decode_upload("data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=").is_err());
        assert!(decode_upload("not base64!!").is_err());
    }

    #[test]
    fn rejects_oversized_uploads() {
        let huge = vec![0u8; COMMUNITY_QR_MAX_BYTES + 1];
        let encoded = base64::engine::general_purpose::STANDARD.encode(huge);
        assert!(decode_upload(&encoded).is_err());
    }

    #[test]
    fn resolves_default_and_custom_expiry() {
        let now = 1_700_000_000;
        assert_eq!(
            resolve_expiry(None, None, now).unwrap(),
            now + 7 * 24 * 3600
        );
        assert_eq!(
            resolve_expiry(None, Some(3), now).unwrap(),
            now + 3 * 24 * 3600
        );
        assert!(resolve_expiry(None, Some(0), now).is_err());
        assert!(resolve_expiry(None, Some(31), now).is_err());
        let custom = format_rfc3339(now + 3600 * 24);
        assert_eq!(
            resolve_expiry(Some(&custom), None, now).unwrap(),
            now + 86400
        );
        assert!(resolve_expiry(Some("not-a-date"), None, now).is_err());
        let past = format_rfc3339(now - 1);
        assert!(resolve_expiry(Some(&past), None, now).is_err());
        let too_far = format_rfc3339(now + 31 * 24 * 3600);
        assert!(resolve_expiry(Some(&too_far), None, now).is_err());
    }

    #[test]
    fn public_view_handles_missing_expired_and_valid_qr() {
        let now = 1_700_000_000;
        let missing = public_view(None, false, now);
        assert_eq!(missing["available"], false);
        assert!(missing["imageUrl"].is_null());

        let meta = sample_meta(now);
        let valid = public_view(Some(&meta), true, now);
        assert_eq!(valid["available"], true);
        assert_eq!(valid["expired"], false);
        assert_eq!(valid["ttlSeconds"], 7 * 24 * 3600);
        assert_eq!(valid["imageUrl"], "/api/community/qr/image?v=v1");

        let missing_file = public_view(Some(&meta), false, now);
        assert_eq!(missing_file["available"], false);

        let expired = public_view(Some(&meta), true, meta.expires_at_unix);
        assert_eq!(expired["available"], false);
        assert_eq!(expired["expired"], true);
        assert_eq!(expired["ttlSeconds"], 0);
        assert!(expired["imageUrl"].is_null());
    }

    #[test]
    fn saves_reads_and_removes_qr_files() {
        let root = std::env::temp_dir().join(format!(
            "funddesk-community-qr-test-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9];
        let now = 1_700_000_000;
        let meta = sample_meta(now);
        save(&root, &meta, &png).unwrap();
        assert_eq!(read_meta(&root).as_ref(), Some(&meta));
        assert_eq!(std::fs::read(image_path(&root)).unwrap(), png);
        assert!(remove(&root).unwrap());
        assert!(read_meta(&root).is_none());
        assert!(!image_exists(&root));
        assert!(!remove(&root).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }
}
