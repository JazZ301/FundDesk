use base64::Engine;

pub fn minisign_public_key(configured: &str) -> Result<String, String> {
    let configured = configured.trim();
    if configured.starts_with("RW") {
        return Ok(configured.to_string());
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(configured)
        .map_err(|error| format!("updater 公钥不是合法 Base64：{error}"))?;
    let text = String::from_utf8(decoded)
        .map_err(|error| format!("updater 公钥不是 UTF-8 文本：{error}"))?;
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with("RW"))
        .map(str::to_string)
        .ok_or_else(|| "updater 公钥中缺少 minisign RW 行".to_string())
}

#[cfg(test)]
mod tests {
    use super::minisign_public_key;

    const PUBLIC_KEY_FILE_B64: &str = concat!(
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEU5RUJEMDkwMDM5RkQ4M0M",
        "KUldRODJKOERrTkRyNlIzUXBPN2lTd2lEVVg2cCtQSTdkMEhLemhoaDh0YzRlTU9RL1JhQXMxM1QK"
    );
    const PUBLIC_KEY_RAW: &str = "RWQ82J8DkNDr6R3QpO7iSwiDUX6p+PI7d0HKzhhh8tc4eMOQ/RaAs13T";

    #[test]
    fn extracts_raw_key_from_html_pubkey_file() {
        assert_eq!(
            minisign_public_key(PUBLIC_KEY_FILE_B64).unwrap(),
            PUBLIC_KEY_RAW
        );
    }

    #[test]
    fn accepts_raw_key_unchanged() {
        assert_eq!(minisign_public_key(PUBLIC_KEY_RAW).unwrap(), PUBLIC_KEY_RAW);
    }

    #[test]
    fn rejects_unrelated_text() {
        assert!(minisign_public_key("not-a-public-key").is_err());
    }
}
