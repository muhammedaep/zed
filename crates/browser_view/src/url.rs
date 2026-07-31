pub fn normalize_url(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    if input.contains("://") || input.starts_with("about:") {
        return Some(input.to_string());
    }
    let host = input.split(['/', '?']).next().unwrap_or(input);
    let hostname = host.split(':').next().unwrap_or(host);
    if hostname == "localhost" || hostname.parse::<std::net::Ipv4Addr>().is_ok() {
        Some(format!("http://{input}"))
    } else {
        Some(format!("https://{input}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_explicit_schemes() {
        assert_eq!(
            normalize_url("https://example.com/a?b=1"),
            Some("https://example.com/a?b=1".into())
        );
        assert_eq!(
            normalize_url("http://example.com"),
            Some("http://example.com".into())
        );
        assert_eq!(normalize_url("about:blank"), Some("about:blank".into()));
    }

    #[test]
    fn adds_https_to_bare_domains() {
        assert_eq!(
            normalize_url("youtube.com"),
            Some("https://youtube.com".into())
        );
        assert_eq!(
            normalize_url("www.youtube.com/watch?v=x"),
            Some("https://www.youtube.com/watch?v=x".into())
        );
    }

    #[test]
    fn uses_http_for_localhost() {
        assert_eq!(
            normalize_url("localhost:3000"),
            Some("http://localhost:3000".into())
        );
        assert_eq!(
            normalize_url("127.0.0.1:8080"),
            Some("http://127.0.0.1:8080".into())
        );
    }

    #[test]
    fn trims_whitespace_and_rejects_empty() {
        assert_eq!(
            normalize_url("  youtube.com  "),
            Some("https://youtube.com".into())
        );
        assert_eq!(normalize_url(""), None);
        assert_eq!(normalize_url("   "), None);
    }
}
