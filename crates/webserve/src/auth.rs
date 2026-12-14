use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::http::{header, HeaderMap};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use sha2::{Digest, Sha256};
use std::net::IpAddr;
use std::sync::OnceLock;

pub const SESSION_COOKIE: &str = "fd_session";

pub fn normalize_phone(input: &str) -> Option<String> {
    let mut digits = String::new();
    for ch in input.trim().chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if matches!(ch, ' ' | '-' | '+') {
            continue;
        } else {
            return None;
        }
    }
    if let Some(rest) = digits.strip_prefix("86") {
        digits = rest.to_string();
    }
    if digits.len() != 11 || !digits.starts_with('1') {
        return None;
    }
    let second = digits.as_bytes().get(1).copied()?;
    if !(b'3'..=b'9').contains(&second) {
        return None;
    }
    Some(digits)
}

pub fn mask_phone(phone: &str) -> String {
    if phone.len() != 11 {
        return phone.to_string();
    }
    format!("{}****{}", &phone[..3], &phone[7..])
}

pub fn validate_password(password: &str) -> Result<(), String> {
    let length = password.chars().count();
    if length < 6 {
        return Err("密码至少需要 6 位。".to_string());
    }
    if length > 64 {
        return Err("密码不能超过 64 位。".to_string());
    }
    if password.trim() != password {
        return Err("密码首尾不能有空格。".to_string());
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| format!("密码哈希失败：{error}"))
}

pub fn verify_password(password_hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(password_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| {
        hash_password("funddesk-timing-dummy-password")
            .unwrap_or_else(|_| "$argon2id$v=19$m=19456,t=2,p=1$ZHVtbXk$ZHVtbXk".to_string())
    })
}

pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn token_hash(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

pub fn new_ticket() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn cookie_token(headers: &HeaderMap) -> Option<String> {
    if let Some(cookie) = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
    {
        for part in cookie.split(';') {
            let part = part.trim();
            let Some(value) = part.strip_prefix(&format!("{SESSION_COOKIE}=")) else {
                continue;
            };
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    bearer_token(headers)
}

pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

pub fn session_cookie(token: &str, days: u32, secure: bool) -> String {
    let max_age = days as u64 * 24 * 60 * 60;
    let secure_flag = if secure { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure_flag}"
    )
}

pub fn clear_cookie(secure: bool) -> String {
    let secure_flag = if secure { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT{secure_flag}"
    )
}

pub fn client_ip(headers: &HeaderMap) -> String {
    if let Some(value) = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
    {
        // Nginx 通常把真实对端追加在末尾；取首段会让客户端伪造的 XFF 生效。
        if let Some(candidate) = value
            .rsplit(',')
            .map(str::trim)
            .find(|item| !item.is_empty())
        {
            if candidate.parse::<IpAddr>().is_ok() {
                return candidate.to_string();
            }
        }
    }
    if let Some(value) = headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
    {
        let candidate = value.trim();
        if candidate.parse::<IpAddr>().is_ok() {
            return candidate.to_string();
        }
    }
    "unknown".to_string()
}

pub fn ip_hash(headers: &HeaderMap) -> String {
    token_hash(&client_ip(headers))
}

pub fn user_agent(headers: &HeaderMap) -> String {
    headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .chars()
        .take(160)
        .collect()
}

pub fn check_origin(headers: &HeaderMap, public_origin: &str) -> bool {
    if public_origin.trim().is_empty() {
        return true;
    }
    let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    else {
        // 非浏览器客户端可以没有 Origin；浏览器跨站 POST 会带上不匹配的 Origin。
        return true;
    };
    origin.trim_end_matches('/') == public_origin.trim_end_matches('/')
}

pub fn normalize_invite(code: &str) -> String {
    code.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_uppercase())
        .collect()
}

pub fn random_invite_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let mut chars = [0u8; 6];
    for slot in &mut chars {
        *slot = ALPHABET[(rng.next_u32() as usize) % ALPHABET.len()];
    }
    chars.iter().map(|byte| *byte as char).collect()
}

pub fn invite_hmac(code: &str, secret: &[u8]) -> String {
    let normalized = normalize_invite(code);
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(normalized.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

fn invite_cipher_key(secret: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(b"funddesk-invite-cipher-v1");
    let digest = mac.finalize().into_bytes();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

pub fn encrypt_invite_code(code: &str, secret: &[u8]) -> Result<String, String> {
    let key_bytes = invite_cipher_key(secret);
    let key = LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &key_bytes)
            .map_err(|_| "邀请码加密密钥无效。".to_string())?,
    );
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let mut payload = code.as_bytes().to_vec();
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::empty(),
        &mut payload,
    )
    .map_err(|_| "邀请码加密失败。".to_string())?;
    let mut encoded = Vec::with_capacity(12 + payload.len());
    encoded.extend_from_slice(&nonce_bytes);
    encoded.extend_from_slice(&payload);
    Ok(URL_SAFE_NO_PAD.encode(encoded))
}

pub fn decrypt_invite_code(ciphertext: &str, secret: &[u8]) -> Result<String, String> {
    let raw = URL_SAFE_NO_PAD
        .decode(ciphertext)
        .map_err(|_| "邀请码密文格式无效。".to_string())?;
    if raw.len() <= 12 + 16 {
        return Err("邀请码密文长度无效。".to_string());
    }
    let (nonce_bytes, ciphertext) = raw.split_at(12);
    let nonce_bytes: [u8; 12] = nonce_bytes
        .try_into()
        .map_err(|_| "邀请码密文随机数无效。".to_string())?;
    let key_bytes = invite_cipher_key(secret);
    let key = LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &key_bytes)
            .map_err(|_| "邀请码加密密钥无效。".to_string())?,
    );
    let mut payload = ciphertext.to_vec();
    let plaintext = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::empty(),
            &mut payload,
        )
        .map_err(|_| "邀请码解密失败。".to_string())?;
    String::from_utf8(plaintext.to_vec()).map_err(|_| "邀请码明文格式无效。".to_string())
}

pub fn request_device_id(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get("x-device-id")
        .and_then(|value| value.to_str().ok())?
        .trim();
    if !(8..=128).contains(&raw.len()) {
        return None;
    }
    if !raw
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':'))
    {
        return None;
    }
    Some(raw.to_string())
}

pub fn device_hash(device_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"funddesk-device-v1\0");
    hasher.update(device_id.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    pub hash: String,
    pub model: String,
    pub os_name: String,
    pub os_version: String,
    pub app_version: String,
    pub ip: String,
    pub ip_hash: String,
    pub user_agent: String,
}

fn header_label(headers: &HeaderMap, name: &str, max_chars: usize) -> String {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max_chars)
        .collect()
}

fn detect_device(user_agent: &str) -> (String, String, String) {
    if user_agent.contains("iPhone") || user_agent.contains("iPad") {
        let model = if user_agent.contains("iPad") {
            "iPad"
        } else {
            "iPhone"
        };
        let version = user_agent
            .split("OS ")
            .nth(1)
            .and_then(|value| value.split(" like").next())
            .unwrap_or("")
            .replace('_', ".");
        return (model.to_string(), "iOS".to_string(), version);
    }
    if let Some(after) = user_agent.split("Android ").nth(1) {
        let mut parts = after.split(';');
        let version = parts
            .next()
            .unwrap_or("")
            .split(')')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let raw_model = parts
            .next()
            .unwrap_or("")
            .split(" Build/")
            .next()
            .unwrap_or("")
            .split(')')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let model = if raw_model.is_empty()
            || raw_model == "K"
            || raw_model == "wv"
            || raw_model.starts_with("wv")
        {
            String::new()
        } else {
            raw_model
        };
        return (model, "Android".to_string(), version);
    }
    if let Some(after) = user_agent.split("Windows NT ").nth(1) {
        let version = after
            .split([';', ')'])
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        return ("PC".to_string(), "Windows".to_string(), version);
    }
    if let Some(after) = user_agent.split("Mac OS X ").nth(1) {
        let version = after
            .split([';', ')'])
            .next()
            .unwrap_or("")
            .trim()
            .replace('_', ".");
        return ("Mac".to_string(), "macOS".to_string(), version);
    }
    if user_agent.contains("Linux") {
        return ("Linux".to_string(), "Linux".to_string(), String::new());
    }
    (String::new(), String::new(), String::new())
}

pub fn device_info_from_headers(headers: &HeaderMap) -> Option<DeviceInfo> {
    let device_id = request_device_id(headers)?;
    let raw_user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let (detected_model, detected_os_name, detected_os_version) = detect_device(raw_user_agent);
    let model = header_label(headers, "x-device-model", 80);
    let os_name = header_label(headers, "x-os-name", 32);
    let os_version = header_label(headers, "x-os-version", 32);
    let app_version = header_label(headers, "x-app-version", 32);
    let ip = client_ip(headers);
    Some(DeviceInfo {
        hash: device_hash(&device_id),
        model: if model.is_empty() {
            detected_model
        } else {
            model
        },
        os_name: if os_name.is_empty() {
            detected_os_name
        } else {
            os_name
        },
        os_version: if os_version.is_empty() {
            detected_os_version
        } else {
            os_version
        },
        app_version: if app_version.is_empty() {
            "web".to_string()
        } else {
            app_version
        },
        ip: if ip == "unknown" { String::new() } else { ip },
        ip_hash: ip_hash(headers),
        user_agent: user_agent(headers),
    })
}

fn internal_actor_mac(secret: &[u8], actor: &str, timestamp: &str, nonce: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(b"funddesk-internal-actor-v1\n");
    mac.update(actor.as_bytes());
    mac.update(b"\n");
    mac.update(timestamp.as_bytes());
    mac.update(b"\n");
    mac.update(nonce.as_bytes());
    mac
}

#[cfg(test)]
pub fn internal_actor_signature(
    secret: &[u8],
    actor: &str,
    timestamp: &str,
    nonce: &str,
) -> String {
    hex::encode(
        internal_actor_mac(secret, actor, timestamp, nonce)
            .finalize()
            .into_bytes(),
    )
}

pub fn verify_internal_actor(
    secret: &[u8],
    actor: &str,
    timestamp: &str,
    nonce: &str,
    signature: &str,
) -> bool {
    let Ok(signature) = hex::decode(signature) else {
        return false;
    };
    internal_actor_mac(secret, actor, timestamp, nonce)
        .verify_slice(&signature)
        .is_ok()
}

pub fn temp_password() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    let mut chars = [0u8; 12];
    for slot in &mut chars {
        *slot = ALPHABET[(rng.next_u32() as usize) % ALPHABET.len()];
    }
    chars.iter().map(|byte| *byte as char).collect()
}

pub fn generate_secret() -> Vec<u8> {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_mainland_phone() {
        assert_eq!(
            normalize_phone("138 0013 8000").as_deref(),
            Some("13800138000")
        );
        assert_eq!(
            normalize_phone("+86-13800138000").as_deref(),
            Some("13800138000")
        );
        assert!(normalize_phone("12800138000").is_none());
        assert!(normalize_phone("1380013800").is_none());
    }

    #[test]
    fn password_length_is_enforced() {
        assert!(validate_password("12345").is_err());
        assert!(validate_password("123456").is_ok());
        assert!(validate_password(" 123456").is_err());
        assert!(validate_password(&"x".repeat(65)).is_err());
    }

    #[test]
    fn hashes_and_verifies_password() {
        let hash = hash_password("abc12345").unwrap();
        assert!(verify_password(&hash, "abc12345"));
        assert!(!verify_password(&hash, "abc12346"));
        assert!(!verify_password("not-a-hash", "abc12345"));
    }

    #[test]
    fn invite_hmac_normalizes_code() {
        let secret = b"test-secret-123456";
        assert_eq!(
            invite_hmac("fd-abcd-efgh", secret),
            invite_hmac(" FD-ABCD-EFGH ", secret)
        );
    }

    #[test]
    fn invite_codes_are_six_alphanumeric() {
        let code = random_invite_code();
        assert_eq!(code.len(), 6);
        assert!(code
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit()));
    }

    #[test]
    fn invite_code_encryption_roundtrip() {
        let secret = b"test-secret-123456";
        let cipher = encrypt_invite_code("AB7K9Q", secret).unwrap();
        assert_ne!(cipher, "AB7K9Q");
        assert_eq!(decrypt_invite_code(&cipher, secret).unwrap(), "AB7K9Q");
        assert!(decrypt_invite_code(&cipher, b"different-secret").is_err());
        assert!(decrypt_invite_code("not-base64!", secret).is_err());
    }

    #[test]
    fn device_hash_is_domain_separated_and_stable() {
        let first = device_hash("device-12345678");
        assert_eq!(first.len(), 64);
        assert_eq!(first, device_hash("device-12345678"));
        assert_ne!(first, token_hash("device-12345678"));
    }

    #[test]
    fn reads_valid_device_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-device-id",
            "6a0f2f6c-7c8a-4d8e-a6a2-6f2d9cf2b1f4".parse().unwrap(),
        );
        assert_eq!(
            request_device_id(&headers).as_deref(),
            Some("6a0f2f6c-7c8a-4d8e-a6a2-6f2d9cf2b1f4")
        );
        headers.insert("x-device-id", "short".parse().unwrap());
        assert!(request_device_id(&headers).is_none());
        headers.insert("x-device-id", "bad value with spaces".parse().unwrap());
        assert!(request_device_id(&headers).is_none());
    }

    #[test]
    fn detects_android_device_from_user_agent() {
        let ua =
            "Mozilla/5.0 (Linux; Android 14; Pixel 7 Build/UQ1A.240105.004) AppleWebKit/537.36";
        assert_eq!(
            detect_device(ua),
            (
                "Pixel 7".to_string(),
                "Android".to_string(),
                "14".to_string()
            )
        );
    }

    #[test]
    fn detects_ios_device_from_user_agent() {
        let ua = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15";
        assert_eq!(
            detect_device(ua),
            ("iPhone".to_string(), "iOS".to_string(), "17.4".to_string())
        );
    }

    #[test]
    fn reads_device_info_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("x-device-id", "device-12345678".parse().unwrap());
        headers.insert("x-device-model", "Pixel 8".parse().unwrap());
        headers.insert("x-os-name", "Android".parse().unwrap());
        headers.insert("x-os-version", "15".parse().unwrap());
        headers.insert("x-app-version", "1.2.3".parse().unwrap());
        headers.insert(
            header::USER_AGENT,
            "Mozilla/5.0 (Linux; Android 14; Pixel 7 Build/UQ1A) "
                .parse()
                .unwrap(),
        );
        let info = device_info_from_headers(&headers).unwrap();
        assert_eq!(info.model, "Pixel 8");
        assert_eq!(info.os_name, "Android");
        assert_eq!(info.os_version, "15");
        assert_eq!(info.app_version, "1.2.3");
        assert_eq!(info.hash.len(), 64);
    }

    #[test]
    fn session_tokens_are_random_and_hashable() {
        let first = new_token();
        let second = new_token();
        assert_ne!(first, second);
        assert_eq!(token_hash(&first).len(), 64);
        assert_ne!(token_hash(&first), token_hash(&second));
    }

    #[test]
    fn reads_bearer_token_without_cookie_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            "Bearer bearer-token".parse().unwrap(),
        );
        assert_eq!(cookie_token(&headers).as_deref(), Some("bearer-token"));
    }

    #[test]
    fn prefers_session_cookie_over_bearer_token() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            format!("{SESSION_COOKIE}=cookie-token; theme=light")
                .parse()
                .unwrap(),
        );
        headers.insert(
            header::AUTHORIZATION,
            "Bearer bearer-token".parse().unwrap(),
        );
        assert_eq!(cookie_token(&headers).as_deref(), Some("cookie-token"));
    }

    #[test]
    fn uses_rightmost_forwarded_address() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            "198.51.100.4, 203.0.113.7".parse().unwrap(),
        );
        assert_eq!(client_ip(&headers), "203.0.113.7");
    }

    #[test]
    fn ignores_invalid_proxy_addresses() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "not-an-ip, also-bad".parse().unwrap());
        headers.insert("x-real-ip", "203.0.113.9".parse().unwrap());
        assert_eq!(client_ip(&headers), "203.0.113.9");
    }

    #[test]
    fn does_not_use_an_earlier_spoofed_forwarded_address() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            "198.51.100.4, not-an-ip".parse().unwrap(),
        );
        headers.insert("x-real-ip", "203.0.113.9".parse().unwrap());
        assert_eq!(client_ip(&headers), "203.0.113.9");
    }

    #[test]
    fn verifies_signed_internal_actor() {
        let secret = b"internal-test-secret";
        let signature = internal_actor_signature(secret, "admin#7", "1760000000", "nonce-123456");
        assert_eq!(
            signature,
            "5ce8ecbe74f4ef3b875bceb9de427aca12758515b3a043d8f7edc022033b63ff"
        );
        assert!(verify_internal_actor(
            secret,
            "admin#7",
            "1760000000",
            "nonce-123456",
            &signature
        ));
        assert!(!verify_internal_actor(
            secret,
            "admin#8",
            "1760000000",
            "nonce-123456",
            &signature
        ));
    }
}
