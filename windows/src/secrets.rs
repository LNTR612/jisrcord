//! Keeps account tokens, and whatever else signs someone in, away from plugins.
//! First they are taken out of all a plugin gets to see. Then, should one get hold of a token some
//! other way, nothing that holds it leaves through Jisr.

/// Fields whose text a plugin sees only a stand-in for.
const HIDDEN: &[&str] = &[
    "token", "access_token", "refresh_token", "auth_token", "bot_token", "mfa_token", "session_token", "analytics_token", "captcha_key",
    "client_secret", "secret", "password", "new_password", "ticket", "auth_session_id_hash",
];
/// Events only Discord may send: they say where Phoenix is to take its token next.
const DISCORDS: &[&str] = &["READY", "READY_SUPPLEMENTAL", "RESUMED", "VOICE_SERVER_UPDATE", "STREAM_SERVER_UPDATE", "AUTH_SESSION_CHANGE", "USER_REQUIRED_ACTION_UPDATE"];
/// Paths plugins can neither call nor watch: they carry passwords, codes, payments or grants, and
/// `/gateway` answers where the token is sent.
const PRIVATE: &[&str] = &[
    "/auth", "/mfa", "/oauth2", "/sso", "/gateway", "/connections", "/phone-verifications", "/users/disable", "/users/@me/mfa", "/users/@me/billing",
    "/users/@me/remote-auth", "/users/@me/connections", "/users/@me/harvest", "/users/@me/delete", "/users/@me/disable", "/users/@me/phone",
    "/users/@me/email", "/users/@me/devices",
];

/// What was taken out of one text: (field, stand-in, what it was).
#[derive(Default)]
pub struct Veil(Vec<(String, String, String)>);

/// Puts stand-ins for the secrets in `json`, which is JSON text. `known` are tokens seen this run.
pub fn veil(json: String, known: &[String]) -> (String, Veil) {
    let (mut out, mut veil, mut from) = (String::new(), Veil::default(), 0);
    let bytes = json.as_bytes();
    for (end, _) in json.match_indices("\":") {
        if end < from {
            continue;
        }
        let Some(start) = bytes[end.saturating_sub(24)..end].iter().rposition(|b| *b == b'"').map(|at| end.saturating_sub(24) + at) else { continue };
        let field = &json[start + 1..end];
        // `\"token\":` is text somebody wrote, not a field
        if !HIDDEN.contains(&field) || start > 0 && bytes[start - 1] == b'\\' {
            continue;
        }
        let Some(open) = bytes[end + 2..].iter().position(|b| !b.is_ascii_whitespace()).map(|at| end + 2 + at).filter(|at| bytes[*at] == b'"') else { continue };
        let mut close = open + 1;
        while close < bytes.len() && bytes[close] != b'"' {
            close += if bytes[close] == b'\\' { 2 } else { 1 };
        }
        if close >= bytes.len() || close == open + 1 {
            continue;
        }
        let stand_in = format!("hidden-by-jisr-{}", veil.0.len());
        out.push_str(&json[from..=open]);
        out.push_str(&stand_in);
        veil.0.push((field.to_owned(), stand_in, json[open + 1..close].to_owned()));
        from = close;
    }
    let mut out = if from == 0 { json } else { out + &json[from..] };
    // Anywhere else, such as in a message, it is gone for good
    for token in known {
        if out.contains(token.as_str()) {
            out = out.replace(token.as_str(), "hidden-by-jisr");
        }
    }
    (out, veil)
}

impl Veil {
    /// Puts them back, only in the field each came from.
    pub fn lift(&self, mut json: String) -> String {
        for (field, stand_in, was) in &self.0 {
            json = json.replace(&format!(r#""{field}":"{stand_in}""#), &format!(r#""{field}":"{was}""#));
        }
        json
    }
}

/// Something a plugin tried that Jisr never allows, as Debug Dev shows it.
#[derive(Debug)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

pub fn refused(what: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Refused(what.into()))
}

pub fn only_discords(event: &str) -> bool {
    DISCORDS.contains(&event)
}

/// `path` as a server reads it, without `/api/v9`: escapes undone, and no empty or `.` steps.
/// None for one that climbs.
pub fn plain(path: &str) -> Option<String> {
    let mut path = path.split(['?', '#']).next().unwrap_or_default().to_owned();
    for _ in 0..4 {
        path = unescape(&path);
    }
    if path.contains(['\\', '\t', '\r', '\n', '%']) {
        return None;
    }
    let steps: Vec<&str> = path.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    (!steps.contains(&"..")).then(|| format!("/{}", steps.join("/")))
}

fn unescape(text: &str) -> String {
    let (bytes, mut out, mut at) = (text.as_bytes(), Vec::with_capacity(text.len()), 0);
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3)).flatten().filter(|t| t.bytes().all(|b| b.is_ascii_hexdigit()));
        match code.and_then(|t| u8::from_str_radix(t, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn is_private(path: &str) -> bool {
    let Some(path) = plain(path).map(|p| p.to_lowercase()) else { return true };
    let mut steps = path.split('/').skip(1);
    path == "/users/@me"
        || PRIVATE.iter().any(|p| path.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
        // A bot's token and an application's secret are made anew under its application
        || steps.next() == Some("applications") && steps.clone().any(|s| ["bot", "bots", "reset", "secret"].contains(&s))
        || path.split('/').any(|s| ["token", "tokens", "access-token"].contains(&s))
}

/// Whether `text` holds one of the `known` tokens, or anything of a token's shape:
/// an account's id in base64, a dot, a time, a dot, and a signature.
pub fn holds_token(text: &str, known: &[String]) -> bool {
    let has = |text: &str| {
        known.iter().any(|t| text.contains(t.as_str()))
            || text.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c))).any(|word| {
                let parts: Vec<&str> = word.split('.').collect();
                parts.windows(3).any(|p| (22..=28).contains(&p[0].len()) && (5..=8).contains(&p[1].len()) && p[2].len() >= 25 && is_id(p[0]))
            })
    };
    has(text) || text.contains('%') && has(&unescape(text))
}

fn is_id(text: &str) -> bool {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD_NO_PAD.decode(text).is_ok_and(|id| (16..=20).contains(&id.len()) && id.iter().all(u8::is_ascii_digit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_and_puts_back() {
        let whole = r#"{"token":"a\"b","n":{"access_token": "x","token":null},"content":"\"token\":\"mine\" and KNOWN","id":"1"}"#.to_owned();
        let (seen, veil) = veil(whole.clone(), &["KNOWN".into()]);
        assert_eq!(seen, r#"{"token":"hidden-by-jisr-0","n":{"access_token": "hidden-by-jisr-1","token":null},"content":"\"token\":\"mine\" and hidden-by-jisr","id":"1"}"#);
        let value: serde_json::Value = serde_json::from_str(&seen).unwrap();
        let back = veil.lift(value.to_string());
        assert!(back.contains(r#""token":"a\"b""#) && back.contains(r#""access_token":"x""#), "{back}");
        assert_eq!(veil.lift(r#"{"content":"hidden-by-jisr-0"}"#.into()), r#"{"content":"hidden-by-jisr-0"}"#, "not where anyone can read it");
    }

    #[test]
    fn private_paths() {
        for path in [
            "/auth/login", "/users/@me", "/users/@me/billing/payments", "/oauth2/authorize", "/gateway", "/./auth/login", "//auth/login", "/%61uth/login", "/%2561uth/login",
            "/x/%2e%2e/auth/login", "/a\tuth/login", "/AUTH/login", "/users/%40me", "/applications/1/bot/reset", "/users/@me/connections/spotify/1/access-token", "/x\\..\\auth",
        ] {
            assert!(is_private(path), "{path}");
        }
        for path in ["/channels/1/messages", "/users/@me/settings", "/authors", "/users/@me/channels", "/channels/1/messages/2/reactions/%F0%9F%91%8D/@me", "/quests/@me"] {
            assert!(!is_private(path), "{path}");
        }
    }

    #[test]
    fn knows_a_token() {
        use base64::Engine;
        let id = base64::engine::general_purpose::STANDARD_NO_PAD.encode("123456789012345678");
        let token = format!("{id}.Gabcde.{}", "x".repeat(38));
        for text in [token.clone(), format!("https://a.b/?t={token}&x"), token.replace('.', "%2E")] {
            assert!(holds_token(&text, &[]), "{text}");
        }
        for text in ["https://example.com/a.b.c", "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U", "100%", ""] {
            assert!(!holds_token(text, &[]), "{text}");
        }
        assert!(holds_token("so mfa.abc", &["mfa.abc".into()]));
    }
}
