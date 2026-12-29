//! Accounts on other websites that plugins act with, and never see. Jisr keeps the sign-in, and puts it
//! on a plugin's request to that one website itself.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::Path;

pub struct Site {
    pub name: &'static str,
    pub title: &'static str,
    /// Where its sign-in is sent, and nowhere else.
    pub home: &'static str,
    /// The page the user signs in on, in their own browser.
    pub sign_in: &'static str,
    /// The one plugin that acts with it, as it comes with Jisr.
    pub plugin: &'static str,
    /// How its tokens begin.
    mark: &'static str,
}

const SITES: &[Site] = &[Site {
    name: "reviewdb",
    title: "ReviewDB",
    home: "https://manti.vendicated.dev/api/reviewdb/",
    sign_in: "https://discord.com/oauth2/authorize?client_id=915703782174752809&redirect_uri=https%3A%2F%2Fmanti.vendicated.dev%2Fapi%2Freviewdb%2Fauth&response_type=code&scope=identify",
    plugin: "review-db",
    mark: "rdb.",
}];

pub fn site(name: &str) -> Result<&'static Site> {
    SITES.iter().find(|s| s.name == name).with_context(|| format!("Jisr can't sign in to {name}"))
}

impl Site {
    /// The token in what the user copied: the token itself, or all the page showed.
    pub fn token(&self, text: &str) -> Option<String> {
        let from = text.find(self.mark)?;
        let token: String = text[from..].chars().take_while(|c| c.is_ascii_alphanumeric() || "+/=._-".contains(*c)).collect();
        (32..=512).contains(&token.len()).then_some(token)
    }

    /// Whether `url`, as it will be asked for, is this site's own.
    pub fn owns(&self, url: &reqwest::Url) -> bool {
        url.username().is_empty() && url.password().is_none() && url.as_str().starts_with(self.home)
    }
}

/// The sign-in of the Discord account `user` on `site`. Each has its own, or one would write as the other. A sign-in
/// from before that was so is nobody's, as it is not known whose it is.
pub fn of(all: &Value, site: &Site, user: &str) -> Option<String> {
    all[site.name][user].as_str().map(str::to_owned)
}

pub fn put(all: &mut Value, site: &Site, user: &str, token: Option<String>) {
    if !all[site.name].is_object() {
        all[site.name] = json!({});
    }
    match token {
        Some(token) => all[site.name][user] = json!(token),
        None => drop(all[site.name].as_object_mut().and_then(|of| of.remove(user))),
    }
}

/// The saved sign-ins, by site and Discord account.
pub fn load(file: &Path) -> Value {
    std::fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

/// Only the user can read the file.
pub fn save(file: &Path, all: &Value) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    out.write_all(all.to_string().as_bytes())?;
    std::fs::rename(&tmp, file)?;
    Ok(())
}

pub fn check(site: &Site, url: &reqwest::Url) -> Result<()> {
    if !site.owns(url) {
        bail!("the {} sign-in goes only to {}", site.title, site.home);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_token_out_of_the_page() {
        let (site, token) = (site("reviewdb").unwrap(), format!("rdb.{}/a+b==", "x".repeat(60)));
        for text in [token.clone(), format!("  {token}\n"), format!(r#"{{"token": "{token}", "success": true}}"#)] {
            assert_eq!(site.token(&text).as_deref(), Some(token.as_str()), "{text}");
        }
        assert!(site.token("rdb.short").is_none() && site.token("hello").is_none());
    }

    #[test]
    fn each_account_has_its_own() {
        let (site, mut all) = (site("reviewdb").unwrap(), json!({ "reviewdb": "rdb.old" }));
        assert_eq!(of(&all, site, "1"), None, "whose it was is not known");
        put(&mut all, site, "1", Some("a".into()));
        put(&mut all, site, "2", Some("b".into()));
        put(&mut all, site, "1", None);
        assert_eq!((of(&all, site, "1"), of(&all, site, "2").as_deref()), (None, Some("b")));
    }

    #[test]
    fn only_its_own_site() {
        let site = site("reviewdb").unwrap();
        assert!(site.owns(&"https://manti.vendicated.dev/api/reviewdb/users/1/reviews".parse().unwrap()));
        for url in [
            "http://manti.vendicated.dev/api/reviewdb/", "https://manti.vendicated.dev.evil.example/api/reviewdb/", "https://a@manti.vendicated.dev/api/reviewdb/x",
            "https://manti.vendicated.dev/api/reviewdb/../other", "https://manti.vendicated.dev/api/reviewdb/%2e%2e/other", "https://manti.vendicated.dev:444/api/reviewdb/", "https://evil.example/?https://manti.vendicated.dev/api/reviewdb/",
        ] {
            assert!(!site.owns(&url.parse().unwrap()), "{url}");
        }
    }
}
