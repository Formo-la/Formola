//! The one service address that a workspace, an invitation and a saved
//! session pin. Compare addresses only after this normalization.
use super::*;

/// Room for a long host and a short base path inside a typed invitation.
pub(crate) const MAX: usize = 200;

fn label(text: &str) -> bool {
    (1..=63).contains(&text.len())
        && !text.starts_with('-')
        && !text.ends_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn port(text: &str) -> Result<u16> {
    // Reject signs, padding and zero, which would name one port two ways.
    text.parse::<u16>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == text)
        .ok_or(Error::Invalid)
}

/// Turn a typed address into its single canonical spelling. HTTPS is assumed
/// when no scheme is given. Only a numeric port on this computer may use HTTP.
/// Credentials, queries, fragments, escapes and dot segments are refused.
pub fn normalize(input: &str) -> Result<String> {
    let text = input.trim_matches(|c: char| c.is_ascii_whitespace());
    if text.is_empty()
        || text.len() > MAX
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~:/".contains(&b))
    {
        return Err(Error::Invalid);
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("https".into(), text),
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, number) = match authority.split_once(':') {
        Some((host, text)) => (host, Some(port(text)?)),
        None => (authority, None),
    };
    let host = host.to_ascii_lowercase();
    if scheme == "http" {
        let port = number.ok_or(Error::Invalid)?;
        if host != "127.0.0.1" || !path.is_empty() {
            return Err(Error::Invalid);
        }
        return Ok(format!("http://127.0.0.1:{port}"));
    }
    if scheme != "https"
        || host.len() > 253
        || !host.split('.').all(label)
        || path.starts_with('/')
    {
        return Err(Error::Invalid);
    }
    let mut out = format!("https://{host}");
    if let Some(port) = number.filter(|n| *n != 443) {
        out.push_str(&format!(":{port}"));
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    if !path.is_empty() {
        for part in path.split('/') {
            if part.is_empty() || part.contains(':') || part.bytes().all(|b| b == b'.') {
                return Err(Error::Invalid);
            }
            out.push('/');
            out.push_str(part);
        }
    }
    if out.len() > MAX {
        return Err(Error::Limit);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_spelling_per_address() {
        for (typed, pinned) in [
            ("sync.example.com", "https://sync.example.com"),
            ("  HTTPS://Sync.Example.com/  ", "https://sync.example.com"),
            ("https://sync.example.com:443", "https://sync.example.com"),
            (
                "https://nas.home:8443/formola/",
                "https://nas.home:8443/formola",
            ),
            ("nas:8443/a/B.c_~-1", "https://nas:8443/a/B.c_~-1"),
            ("https://192.0.2.7", "https://192.0.2.7"),
            ("http://127.0.0.1:8787/", "http://127.0.0.1:8787"),
        ] {
            assert_eq!(normalize(typed).as_deref(), Ok(pinned), "{typed}");
            assert_eq!(normalize(pinned).as_deref(), Ok(pinned));
        }
        for bad in [
            "",
            "   ",
            "https://",
            "http://sync.example.com",
            "http://127.0.0.1",
            "http://localhost:80",
            "http://127.0.0.1:80/base",
            "ftp://sync.example.com",
            "https://user@sync.example.com",
            "https://user:secret@sync.example.com",
            "https://sync.example.com?x=1",
            "https://sync.example.com/#part",
            "https://sync.example.com/%2e%2e",
            "https://sync.example.com/a//b",
            "https://sync.example.com/../b",
            "https://sync.example.com/.",
            "https://sync.example.com//",
            "https://-bad.example.com",
            "https://bad-.example.com",
            "https://bad..example.com",
            "https://sync.example.com:0",
            "https://sync.example.com:0443",
            "https://sync.example.com:+443",
            "https://sync.example.com:70000",
            "https://sync.example.com:",
            "https://[::1]",
            "https://sync.example.com\\evil",
            "https://sync example.com",
            "https://sync.exämple.com",
        ] {
            assert_eq!(normalize(bad), Err(Error::Invalid), "{bad}");
        }
        assert_eq!(normalize(&"a".repeat(201)), Err(Error::Invalid));
        assert!(normalize(&format!("https://a.example/{}", "b".repeat(181))).is_ok());
        assert_eq!(
            normalize(&format!("a.example/{}", "b".repeat(190))),
            Err(Error::Limit)
        );
    }
}
