//! The gateway between Phoenix and Discord: reads both directions, asks plugins, passes on the result.
use crate::codec::{Decoder, Encoder, Kind};
use crate::plugins::{Host, Verdict};
use crate::state::{self, State};
use crate::ws::{self, Message, Reader};
use anyhow::{bail, Context, Result};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Deserialize;
use serde_json::{json, value::RawValue, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use crate::{names, secrets};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

/// Sent again on the requests Jisr makes, so they look like the client's own. Memory only.
const KEPT_HEADERS: &[&str] = &[
    "authorization", "user-agent", "x-super-properties", "x-discord-locale", "x-discord-timezone", "x-debug-options",
    "x-installation-id", "accept-language",
];

#[derive(Clone)]
struct Conn {
    id: u64,
    to_client: UnboundedSender<Vec<u8>>,
    to_server: UnboundedSender<Message>,
    /// Whose it is, known from its sign-in on.
    who: Arc<Mutex<Option<String>>>,
    token: Arc<Mutex<Option<String>>>,
}

/// What is known of an account that is signed in behind the one the user sees.
#[derive(Default)]
struct Account {
    state: State,
    conn: Option<Conn>,
    headers: HeaderMap,
    presence: Option<Value>,
}

/// Phoenix keeps every account of its switcher signed in. Plugins live in the one in front alone: `Hub`'s own fields
/// are that one's, and the others wait here.
#[derive(Default)]
struct Accounts {
    front: Option<String>,
    behind: HashMap<String, Account>,
    /// Token -> whose it is.
    owners: HashMap<String, String>,
    /// Headers with a token nobody signed in with yet.
    waiting: HashMap<String, HeaderMap>,
    /// The account Phoenix itself names as the one in front.
    wanted: Option<String>,
    /// Since when the one in front has no connection while another has.
    alone: Option<std::time::Instant>,
}

/// Whose request it is, and whether plugins may see it.
pub struct Whose {
    user: Option<String>,
    pub front: bool,
}

/// A user's token begins with their id.
fn named_in(token: &str) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
    let (first, _) = token.split_once('.')?;
    let id = String::from_utf8(STANDARD_NO_PAD.decode(first.trim_end_matches('=')).ok()?).ok()?;
    (id.len() >= 15 && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

pub struct Hub {
    pub state: Mutex<State>,
    conn: Mutex<Option<Conn>>,
    headers: Arc<Mutex<HeaderMap>>,
    /// Every token Phoenix used this run, to know them when they turn up. Memory only.
    tokens: Arc<Mutex<Vec<String>>>,
    pub http: reqwest::Client,
    next: AtomicU64,
    reached: AtomicBool,
    /// The status and activities Phoenix last sent, before plugins changed them.
    presence: Mutex<Option<Value>>,
    /// The user's sign-ins to other websites, which plugins act with but don't see.
    pub accounts: Mutex<Value>,
    /// Taken before any of the other locks here, never after one.
    all: Mutex<Accounts>,
}

#[derive(Deserialize)]
struct Frame<'a> {
    op: u8,
    #[serde(borrow, default)]
    d: Option<&'a RawValue>,
    #[serde(default)]
    s: Option<u64>,
    #[serde(borrow, default)]
    t: Option<Cow<'a, str>>,
}

/// One of Jisr's own has no number: Phoenix skips an event with the number of one it already had.
fn dispatch(name: &str, seq: Option<u64>, data: &str) -> Vec<u8> {
    format!(r#"{{"t":{},"s":{},"op":0,"d":{data}}}"#, json!(name), json!(seq)).into_bytes()
}

pub fn now_snowflake() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    static LAST: AtomicU64 = AtomicU64::new(0);
    let id = ms.saturating_sub(1_420_070_400_000) << 22;
    let previous = LAST.try_update(Ordering::Relaxed, Ordering::Relaxed, |last| Some(id.max(last + 1))).unwrap_or(0);
    id.max(previous + 1).to_string()
}

impl Hub {
    pub fn new(http: reqwest::Client) -> Self {
        Self { state: Mutex::default(), conn: Mutex::default(), headers: Arc::default(), tokens: Arc::default(), http, next: AtomicU64::new(1), reached: AtomicBool::new(false), presence: Mutex::default(), accounts: Mutex::new(json!({})), all: Mutex::default() }
    }

    pub fn connected(&self) -> bool {
        self.conn.lock().unwrap().is_some()
    }

    /// Whether any of Phoenix's Discord traffic has come through.
    pub fn reached(&self) -> bool {
        self.reached.load(Ordering::Relaxed)
    }

    pub fn arrived(&self) {
        self.reached.store(true, Ordering::Relaxed);
    }

    pub fn learn(&self, headers: &hyper::HeaderMap) -> Whose {
        let Some(token) = headers.get("authorization") else { return Whose { user: None, front: true } };
        let token = token.to_str().unwrap_or_default().to_owned();
        if token.len() > 8 {
            let token = &token;
            let mut tokens = self.tokens.lock().unwrap();
            if !tokens.iter().any(|t| t == token) {
                tokens.push(token.to_owned());
            }
        }
        let mut kept = HeaderMap::new();
        for name in KEPT_HEADERS {
            if let Some(value) = headers.get(*name).and_then(|v| HeaderValue::from_bytes(v.as_bytes()).ok()) {
                kept.insert(HeaderName::from_static(name), value);
            }
        }
        let mut all = self.all.lock().unwrap();
        let user = all.owners.get(&token).cloned().or_else(|| named_in(&token));
        let front = all.front.is_none() || user.is_some() && user == all.front;
        // Before anyone signed in it is most likely who is about to
        if front && (all.front.is_some() || all.wanted.is_none() || user.is_none() || user == all.wanted) {
            *self.headers.lock().unwrap() = kept.clone();
        }
        if all.front.is_none() || !front {
            match &user {
                Some(user) => all.behind.entry(user.clone()).or_default().headers = kept,
                None => drop(all.waiting.insert(token, kept)),
            }
        }
        Whose { user, front }
    }

    /// Notes who signed in on `conn`. The first is in front, unless Phoenix names another.
    fn signed_in(&self, conn: &Conn, user: &str) {
        let mut all = self.all.lock().unwrap();
        *conn.who.lock().unwrap() = Some(user.to_owned());
        let token = conn.token.lock().unwrap().clone();
        let mut known = all.behind.remove(user).unwrap_or_default();
        if let Some(token) = token {
            if let Some(headers) = all.waiting.remove(&token) {
                known.headers = headers;
            }
            all.owners.insert(token, user.to_owned());
        }
        known.conn = Some(conn.clone());
        let front = match &all.front {
            Some(front) => front == user,
            None => all.wanted.as_ref().is_none_or(|wanted| wanted == user),
        };
        if front {
            all.front = Some(user.to_owned());
            *self.conn.lock().unwrap() = known.conn;
            if !known.headers.is_empty() {
                *self.headers.lock().unwrap() = known.headers;
            }
        } else {
            all.behind.insert(user.to_owned(), known);
        }
    }

    /// Whether plugins hear what goes through `conn`.
    fn in_front(&self, conn: &Conn) -> bool {
        let all = self.all.lock().unwrap();
        let who = conn.who.lock().unwrap();
        all.front.is_none() && who.is_none() || who.is_some() && *who == all.front
    }

    /// Runs `change` on what is remembered of the account `user`, or of the one in front when it isn't known.
    fn with<T>(&self, user: Option<&str>, change: impl FnOnce(&mut State) -> T) -> T {
        let mut all = self.all.lock().unwrap();
        match user.filter(|user| all.front.as_deref() != Some(*user)).and_then(|user| all.behind.get_mut(user)) {
            Some(account) => change(&mut account.state),
            None => change(&mut self.state.lock().unwrap()),
        }
    }

    pub fn of<T>(&self, whose: &Whose, change: impl FnOnce(&mut State) -> T) -> T {
        self.with(whose.user.as_deref(), change)
    }

    fn at<T>(&self, conn: &Conn, change: impl FnOnce(&mut State) -> T) -> T {
        let who = conn.who.lock().unwrap().clone();
        self.with(who.as_deref(), change)
    }

    /// The account in front, to come back to after waiting for something.
    pub fn now(&self) -> Whose {
        Whose { user: self.all.lock().unwrap().front.clone(), front: true }
    }

    /// Notes which channel is open, in the account that has it. Whether that is the one in front.
    pub fn opened(&self, channel: &str) -> bool {
        let mut all = self.all.lock().unwrap();
        if !self.state.lock().unwrap().has_channel(channel) {
            if let Some(account) = all.behind.values_mut().find(|account| account.state.has_channel(channel)) {
                account.state.active = Some(channel.to_owned());
                return false;
            }
        }
        true
    }

    /// Whether the call Phoenix is in can be the front account's.
    pub fn in_call(&self) -> bool {
        let all = self.all.lock().unwrap();
        let state = self.state.lock().unwrap();
        all.behind.is_empty() || !state.query("voice", state.me["id"].as_str().unwrap_or_default()).is_null()
    }

    fn keep_presence(&self, conn: &Conn, presence: Value) {
        let mut all = self.all.lock().unwrap();
        let who = conn.who.lock().unwrap().clone();
        match who.filter(|who| all.front.as_ref() != Some(who)) {
            Some(who) => all.behind.entry(who).or_default().presence = Some(presence),
            None => *self.presence.lock().unwrap() = Some(presence),
        }
    }

    fn closed(&self, conn: &Conn) {
        let mut all = self.all.lock().unwrap();
        let mut front = self.conn.lock().unwrap();
        for held in std::iter::once(&mut *front).chain(all.behind.values_mut().map(|account| &mut account.conn)) {
            if held.as_ref().is_some_and(|c| c.id == conn.id) {
                *held = None;
            }
        }
    }

    /// The account to bring to the front, if that is not the one there. `wanted` is whom Phoenix names.
    pub fn next(&self, wanted: Option<String>) -> Option<String> {
        const PATIENCE: Duration = Duration::from_secs(10);
        let mut all = self.all.lock().unwrap();
        all.wanted = wanted;
        let connected = |all: &Accounts, user: &String| all.behind.get(user).is_some_and(|account| account.conn.is_some());
        if let Some(wanted) = all.wanted.clone().filter(|wanted| all.front.as_ref() != Some(wanted) && connected(&all, wanted)) {
            all.alone = None;
            return Some(wanted);
        }
        let other = all.behind.keys().find(|user| connected(&all, user)).cloned();
        if self.conn.lock().unwrap().is_some() || other.is_none() {
            all.alone = None;
            return None;
        }
        // Phoenix can name an account it no longer runs, and a lost connection mostly comes back
        let since = *all.alone.get_or_insert_with(std::time::Instant::now);
        other.filter(|_| since.elapsed() > PATIENCE)
    }

    /// Puts `user` in front. Who was there waits behind with all that is known of them.
    pub fn swap(&self, user: &str) -> bool {
        let mut all = self.all.lock().unwrap();
        let Some(mut next) = all.behind.remove(user) else { return false };
        std::mem::swap(&mut *self.state.lock().unwrap(), &mut next.state);
        std::mem::swap(&mut *self.conn.lock().unwrap(), &mut next.conn);
        std::mem::swap(&mut *self.headers.lock().unwrap(), &mut next.headers);
        std::mem::swap(&mut *self.presence.lock().unwrap(), &mut next.presence);
        if let Some(was) = all.front.replace(user.to_owned()) {
            all.behind.insert(was, next);
        }
        true
    }

    pub fn tokens(&self) -> Vec<String> {
        self.tokens.lock().unwrap().clone()
    }

    /// Stops anything of a plugin's that holds a token, of whichever account.
    pub fn no_token(&self, text: &str) -> Result<()> {
        if secrets::holds_token(text, &self.tokens.lock().unwrap()) {
            return Err(secrets::refused("this holds an account's token, so Jisr stopped it"));
        }
        Ok(())
    }

    fn conn(&self) -> Result<Conn> {
        self.conn.lock().unwrap().clone().context("Discord is not connected yet")
    }

    pub fn emit(&self, event: &str, data: Value) -> Result<()> {
        let conn = self.conn()?;
        let data = data.to_string();
        if state::EVENTS.contains(&event) && event != "READY" {
            self.state.lock().unwrap().event(event, &data);
        }
        let _ = conn.to_client.send(dispatch(event, None, &data));
        Ok(())
    }

    pub fn presence(&self) -> Option<Value> {
        self.presence.lock().unwrap().clone()
    }

    pub fn connection(&self) -> Result<()> {
        self.conn().map(|_| ())
    }

    pub fn may_send(op: u8) -> Result<()> {
        // Presence, voice state, and the requests for members and channels. Never a login.
        if ![3, 4, 8, 13, 14, 37].contains(&op) {
            return Err(secrets::refused(format!("plugins can't send gateway op {op}")));
        }
        Ok(())
    }

    pub fn send(&self, op: u8, data: Value) -> Result<()> {
        Self::may_send(op)?;
        let data = json!({ "op": op, "d": data }).to_string().into_bytes();
        let _ = self.conn()?.to_server.send(Message { opcode: ws::TEXT, data });
        Ok(())
    }

    /// A message only this client sees, like Discord's own command replies.
    pub fn reply(&self, channel: &str, content: &str) -> Result<()> {
        let content: String = content.chars().take(4000).collect();
        let guild = self.state.lock().unwrap().query("channel", channel)["guild_id"].clone();
        let mut message = json!({
            "id": now_snowflake(), "channel_id": channel, "type": 0, "flags": 64, "content": content,
            "author": { "id": "643945264868098049", "username": "Jisr", "global_name": "Jisr", "discriminator": "0000", "avatar": null, "bot": true },
            "timestamp": timestamp(), "edited_timestamp": null, "tts": false, "mention_everyone": false, "pinned": false,
            "mentions": [], "mention_roles": [], "attachments": [], "embeds": [], "components": [],
        });
        if !guild.is_null() {
            message["guild_id"] = guild;
        }
        self.emit("MESSAGE_CREATE", message)
    }

    pub fn rest(&self, method: &str, path: &str, body: Value) -> Result<impl Future<Output = Result<Value>> + Send + 'static> {
        // Others can answer with the headers, and the token is one of them
        if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&method) {
            return Err(secrets::refused(format!("plugins can't use {method}")));
        }
        let bare = secrets::plain(path).filter(|_| path.starts_with('/')).with_context(|| format!("not a Discord API path: {path}"))?;
        if secrets::is_private(&bare) && !(method == "GET" && bare == "/users/@me") {
            return Err(secrets::refused(format!("plugins can't use {bare}")));
        }
        self.no_token(path)?;
        self.no_token(&body.to_string())?;
        let (headers, tokens) = (self.headers.clone(), self.tokens.clone());
        // What only reads can wait for the sign-in, as plugins often start before it
        if headers.lock().unwrap().is_empty() && method != "GET" {
            bail!("Discord is not signed in yet");
        }
        let (url, host) = crate::proxy::address("discord.com", &format!("/api/v9{path}"));
        let mut request = self.http.request(method.parse()?, url).timeout(Duration::from_secs(20));
        if let Some(host) = host {
            request = request.header("host", host);
        }
        if !body.is_null() {
            request = request.header("content-type", "application/json").body(body.to_string());
        }
        let clean = move |mut answer: Value| {
            let known = tokens.lock().unwrap().clone();
            if let Some(text) = answer["text"].as_str() {
                answer["text"] = json!(secrets::veil(text.to_owned(), &known).0);
            }
            answer["headers"].as_object_mut().map(|all| all.remove("set-cookie"));
            answer
        };
        Ok(async move {
            let began = std::time::Instant::now();
            let signed_in = loop {
                let now = headers.lock().unwrap().clone();
                if !now.is_empty() {
                    break now;
                }
                if began.elapsed() > SIGN_IN_WAIT {
                    bail!("Discord is not signed in yet");
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            };
            let request = request.headers(signed_in);
            for _ in 0..2 {
                let answer = request.try_clone().context("request")?.send().await.map_err(|e| e.without_url())?;
                let wait = answer.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<f64>().ok());
                match (answer.status().as_u16(), wait) {
                    (429, Some(wait)) if wait <= 10.0 => tokio::time::sleep(Duration::from_secs_f64(wait.max(0.1))).await,
                    _ => return read(answer, false).await.map(clean),
                }
            }
            read(request.send().await.map_err(|e| e.without_url())?, false).await.map(clean)
        })
    }

    /// The id of the account in front.
    pub fn me(&self) -> String {
        self.state.lock().unwrap().me["id"].as_str().unwrap_or("0").to_owned()
    }

    /// What signs the account in front in on `site`.
    pub fn sign_in_on(&self, site: &crate::accounts::Site) -> Option<String> {
        crate::accounts::of(&self.accounts.lock().unwrap(), site, &self.me())
    }

    /// A request to one of `site`'s own addresses, as Jisr itself.
    fn at_site(&self, method: reqwest::Method, site: &crate::accounts::Site, rest: &str) -> Result<reqwest::RequestBuilder> {
        let url: reqwest::Url = format!("{}{rest}", site.home).parse()?;
        crate::accounts::check(site, &url)?;
        let (address, host) = crate::proxy::address(url.host_str().unwrap_or_default(), &format!("{}{}", url.path(), url.query().map(|q| format!("?{q}")).unwrap_or_default()));
        let request = self.http.request(method, address).header("accept", "application/json").header("user-agent", "jisr").timeout(Duration::from_secs(20));
        Ok(match host {
            Some(host) => request.header("host", host),
            None => request,
        })
    }

    /// Whether `site` takes sign-ins from Jisr. ReviewDB has a list of the mods it knows, and to all others that don't
    /// say who they are it hands a sign-in that never works.
    pub fn accepts(&self, site: &'static crate::accounts::Site) -> Result<impl Future<Output = Result<bool>> + Send + 'static> {
        let request = self.at_site(reqwest::Method::GET, site, "auth?code=none&clientMod=jisr")?;
        Ok(async move {
            let status = request.send().await.map_err(|err| err.without_url())?.status().as_u16();
            if status == 429 {
                bail!("{} says to wait a minute and try again", site.title);
            }
            // It turns down the name before it looks at the code
            Ok(status != 402)
        })
    }

    /// Signs the account in front in on `site` with Discord, as the Authorize button on Discord's own page does.
    /// Only for what the user just agreed to. The code Discord gives for it goes to that site alone.
    pub fn authorize(&self, site: &'static crate::accounts::Site) -> Result<impl Future<Output = Result<String>> + Send + 'static> {
        let headers = self.headers.lock().unwrap().clone();
        if headers.is_empty() {
            bail!("Discord is not signed in yet");
        }
        let query = site.sign_in.split_once('?').context("a page without a query")?.1;
        let (url, host) = crate::proxy::address("discord.com", &format!("/api/v9/oauth2/authorize?{query}"));
        let mut request = self.http.post(url).headers(headers).timeout(Duration::from_secs(20));
        if let Some(host) = host {
            request = request.header("host", host);
        }
        let request = request.header("content-type", "application/json").body(json!({ "authorize": true, "permissions": "0", "integration_type": 0 }).to_string());
        let (http, whoami) = (self.http.clone(), self.at_site(reqwest::Method::POST, site, "users")?);
        Ok(async move {
            let answer = request.send().await.map_err(|err| err.without_url())?;
            let status = answer.status();
            let said: Value = serde_json::from_slice(&answer.bytes().await.map_err(|err| err.without_url())?).unwrap_or_default();
            if said.get("captcha_key").is_some() || said.get("captcha_sitekey").is_some() {
                bail!("Discord asks for a captcha");
            }
            let mut to: reqwest::Url = match said["location"].as_str() {
                Some(to) if status.is_success() => to.parse()?,
                _ => bail!("Discord answered {}", status.as_u16()),
            };
            crate::accounts::check(site, &to)?;
            if let Some((_, why)) = to.query_pairs().find(|(name, _)| name == "error") {
                bail!("Discord refused: {}", why.chars().take(80).collect::<String>());
            }
            to.query_pairs_mut().append_pair("clientMod", "jisr");
            let (url, host) = crate::proxy::address(to.host_str().unwrap_or_default(), &format!("{}?{}", to.path(), to.query().unwrap_or_default()));
            let mut request = http.get(url).header("accept", "application/json").header("user-agent", "jisr").timeout(Duration::from_secs(20));
            if let Some(host) = host {
                request = request.header("host", host);
            }
            // Its address holds the code, so it is in no error
            let answer = request.send().await.map_err(|err| err.without_url())?;
            let status = answer.status();
            let page = answer.text().await.map_err(|err| err.without_url())?;
            match site.token(&page) {
                Some(token) if status.is_success() => {
                    // One it gave out can still be one it does not know
                    let mut value: HeaderValue = token.parse()?;
                    value.set_sensitive(true);
                    let known = whoami.header("authorization", value).send().await.map_err(|err| err.without_url())?.status();
                    if !known.is_success() {
                        bail!("{} does not know the sign-in it gave ({})", site.title, known.as_u16());
                    }
                    Ok(token)
                }
                _ if status.as_u16() == 402 => bail!("{} does not take sign-ins from Jisr yet", site.title),
                _ if status.as_u16() == 429 => bail!("{} says to wait a minute and try again", site.title),
                _ => bail!("{} answered {}", site.title, status.as_u16()),
            }
        })
    }

    pub fn fetch(&self, url: &str, options: &Value) -> Result<impl Future<Output = Result<Value>> + Send + 'static> {
        let parsed: reqwest::Url = url.parse()?;
        if !["http", "https"].contains(&parsed.scheme()) {
            bail!("only http and https");
        }
        self.no_token(url)?;
        self.no_token(&options["headers"].to_string())?;
        self.no_token(options["body"].as_str().unwrap_or_default())?;
        let method = options["method"].as_str().unwrap_or("GET").parse()?;
        let as_user = match options["account"].as_str() {
            Some(name) => {
                let site = crate::accounts::site(name)?;
                crate::accounts::check(site, &parsed).map_err(|err| secrets::refused(err.to_string()))?;
                Some(self.sign_in_on(site).with_context(|| format!("not signed in to {}", site.title))?)
            }
            None => None,
        };
        let (mut parsed, mut host) = (parsed, None);
        // A test never writes to the real site
        if cfg!(feature = "test-upstream") && as_user.is_some() {
            let (url, name) = crate::proxy::address(parsed.host_str().unwrap_or_default(), parsed.path());
            (parsed, host) = (url.parse()?, name);
        }
        let mut request = self.http.request(method, parsed).timeout(Duration::from_secs(20));
        if let Some(host) = host {
            request = request.header("host", host);
        }
        let headers = options["headers"].as_object();
        // Some sites, like GitHub's API, turn away who doesn't say what it is
        if !headers.is_some_and(|all| all.keys().any(|name| name.eq_ignore_ascii_case("user-agent"))) {
            request = request.header("user-agent", "jisr");
        }
        for (name, value) in headers.into_iter().flatten() {
            request = request.header(name, value.as_str().unwrap_or_default());
        }
        if let Some(body) = options["body"].as_str() {
            request = request.body(body.to_owned());
        }
        // Last, so nothing the plugin set takes its place
        if let Some(token) = &as_user {
            let mut token: reqwest::header::HeaderValue = token.parse()?;
            token.set_sensitive(true);
            let (client, built) = request.build_split();
            let mut built = built?;
            built.headers_mut().insert("authorization", token);
            request = reqwest::RequestBuilder::from_parts(client, built);
        }
        let base64 = options["base64"] == json!(true);
        Ok(async move {
            let mut answer = read(request.send().await?, base64).await?;
            // Should the site say the token back, the plugin does not get it
            if let Some(token) = as_user {
                answer = serde_json::from_str(&answer.to_string().replace(token.as_str(), "hidden-by-jisr"))?;
            }
            Ok(answer)
        })
    }
}

async fn read(answer: reqwest::Response, base64: bool) -> Result<Value> {
    let status = answer.status();
    let headers: serde_json::Map<_, _> =
        answer.headers().iter().filter_map(|(k, v)| Some((k.to_string(), json!(v.to_str().ok()?)))).collect();
    let mut answer = answer;
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > 16 << 20 {
            bail!("the answer is over 16 MB");
        }
    }
    if base64 {
        return Ok(json!({ "status": status.as_u16(), "ok": status.is_success(), "headers": headers, "text": "", "base64": crate::codec::base64(&body) }));
    }
    Ok(json!({ "status": status.as_u16(), "ok": status.is_success(), "headers": headers, "text": String::from_utf8_lossy(&body) }))
}

/// Now, as Discord writes it.
pub fn timestamp() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (days, secs) = ((now.as_secs() / 86400) as i64, now.as_secs() % 86400);
    // Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}000+00:00", secs / 3600, secs / 60 % 60, secs % 60, now.subsec_millis())
}

async fn write_all(mut io: impl AsyncWrite + Unpin, mut rx: UnboundedReceiver<Message>, masked: bool) -> Result<()> {
    while let Some(message) = rx.recv().await {
        let closing = message.opcode == ws::CLOSE;
        ws::write(&mut io, &message, masked).await?;
        if closing {
            break;
        }
    }
    Ok(())
}

type Io<R, W> = (R, W);

/// Runs one main gateway connection until either side ends it.
pub async fn relay<CR, CW, SR, SW>(host: Arc<Host>, kind: Kind, client: Io<CR, CW>, server: Io<SR, SW>) -> Result<()>
where
    CR: AsyncRead + Unpin,
    CW: AsyncWrite + Unpin,
    SR: AsyncRead + Unpin,
    SW: AsyncWrite + Unpin,
{
    let hub = &host.hub;
    let (client_tx, client_rx) = unbounded_channel::<Message>();
    let (server_tx, server_rx) = unbounded_channel::<Message>();
    let (emit_tx, mut emit_rx) = unbounded_channel::<Vec<u8>>();
    let conn = Conn { id: hub.next.fetch_add(1, Ordering::Relaxed), to_client: emit_tx, to_server: server_tx.clone(), who: Arc::default(), token: Arc::default() };

    // The compression stream has one owner, so injected events and Discord's own can't interleave
    let from_server = async {
        let mut reader = Reader::new(server.0);
        let (mut decoder, mut encoder) = (Decoder::new(kind)?, Encoder::new(kind)?);
        let (frames_tx, mut frames) = tokio::sync::mpsc::channel::<Message>(64);
        let read = async {
            loop {
                let message = reader.next().await?;
                let end = message.opcode == ws::CLOSE;
                if frames_tx.send(message).await.is_err() || end {
                    // Held open: the writer finishes the connection
                    return std::future::pending::<Result<()>>().await;
                }
            }
        };
        let handle = async {
            loop {
                let (opcode, text) = tokio::select! {
                    Some(text) = emit_rx.recv() => (if kind == Kind::None { ws::TEXT } else { ws::BINARY }, text),
                    message = frames.recv() => {
                        let Some(message) = message else { return Ok(()) };
                        if message.opcode != ws::TEXT && message.opcode != ws::BINARY {
                            let _ = client_tx.send(message);
                            continue;
                        }
                        let Some(text) = decoder.push(message.data)? else { continue };
                        let Some(text) = incoming(&host, &conn, text).await else { continue };
                        (message.opcode, text)
                    }
                };
                let text = names::marked(&text).unwrap_or(text);
                let _ = client_tx.send(Message { opcode, data: encoder.push(&text)? });
            }
        };
        tokio::select! { r = read => r, r = handle => r }
    };

    let from_client = async {
        let mut reader = Reader::new(client.0);
        loop {
            let mut message = reader.next().await?;
            if message.opcode == ws::TEXT || message.opcode == ws::BINARY {
                if let Some(login) = whole_list(&message.data) {
                    message.data = login;
                }
                match outgoing(&host, &conn, &message.data).await {
                    Verdict::Keep => {}
                    Verdict::Drop => continue,
                    Verdict::Replace(text) => message.data = text.into_bytes(),
                }
            }
            let _ = server_tx.send(message);
        }
    };

    let result = tokio::select! {
        r = from_server => r,
        r = from_client => r,
        r = write_all(client.1, client_rx, false) => r,
        r = write_all(server.1, server_rx, true) => r,
    };
    hub.closed(&conn);
    result
}

async fn incoming(host: &Host, conn: &Conn, text: Vec<u8>) -> Option<Vec<u8>> {
    let Ok(frame) = serde_json::from_slice::<Frame>(&text) else { return Some(text) };
    let (0, Some(name), Some(d)) = (frame.op, frame.t.as_deref(), frame.d) else { return Some(text) };
    if name == "READY" || name == "RESUMED" {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        #[derive(Deserialize)]
        struct Who {
            user: Id,
        }
        let user = serde_json::from_str::<Who>(d.get()).ok().map(|who| who.user.id).or_else(|| conn.who.lock().unwrap().clone()).or_else(|| host.hub.now().user);
        host.hub.signed_in(conn, user.as_deref().unwrap_or("0"));
        // Signing in passes through many megabytes once, which the allocator would hold on to
        tokio::task::spawn_blocking(|| {
            std::thread::sleep(Duration::from_secs(8));
            // SAFETY: malloc_trim only hands unused memory back
            unsafe { libc::malloc_trim(0) };
        });
    }
    // An account behind the one the user sees is none of the plugins' business
    let front = host.hub.in_front(conn);
    let verdict = if !front {
        Verdict::Keep
    } else if name == "READY" {
        // Megabytes of servers and members, which `jisr.state` already answers for. Plugins get the rest, to look at
        if host.wants_event(name) {
            host.notify(name, sign_in(d.get()));
        }
        // Some change what is in those lists, and get it all
        match to_change(d.get()).filter(|_| host.wants_ready()) {
            Some(less) => match host.hook("ready", name, less).await {
                Verdict::Replace(new) => put_back(d.get(), &new).map_or(Verdict::Keep, Verdict::Replace),
                other => other,
            },
            None => Verdict::Keep,
        }
    } else if name == "READY_SUPPLEMENTAL" {
        // What plugins would change in it is Discord's alone, so there is nothing to wait for
        if host.wants_event(name) {
            host.notify(name, d.get().to_owned());
        }
        Verdict::Keep
    } else if host.wants_event(name) { host.hook("event", name, d.get().to_owned()).await } else { Verdict::Keep };
    // After the plugins, so while they run `state` still holds what was there before
    if name.starts_with("MESSAGE_") && host.wants_history() {
        host.hub.at(conn, |state| state.message_event(name, d.get()));
    }
    if state::EVENTS.contains(&name) {
        host.hub.at(conn, |state| state.event(name, d.get()));
        if front && name == "READY" && host.looks_file().is_file() {
            let _ = host.write_looks();
        }
    }
    match verdict {
        Verdict::Keep => Some(text),
        Verdict::Drop => None,
        Verdict::Replace(d) => Some(dispatch(name, frame.s, &d)),
    }
}

/// A changed READY, with what decides where Phoenix takes its token as Discord sent it.
pub fn same_place(sent: &str, changed: &str) -> Option<String> {
    type Fields<'a> = std::collections::BTreeMap<Cow<'a, str>, &'a RawValue>;
    let (sent, mut changed): (Fields, Fields) = (serde_json::from_str(sent).ok()?, serde_json::from_str(changed).ok()?);
    for field in ["resume_gateway_url", "session_id"] {
        match sent.get(field) {
            Some(value) => changed.insert(field.into(), *value),
            None => changed.remove(field),
        };
    }
    serde_json::to_string(&changed).ok()
}

/// How long a plugin's question to Discord waits for the sign-in.
const SIGN_IN_WAIT: Duration = Duration::from_secs(60);

/// Megabytes no plugin that changes READY looks at. They stay out of it, and are put back in what it answers.
const NOT_CHANGED: [&str; 6] = ["read_state", "user_guild_settings", "experiments", "guild_experiments", "apex_experiments", "_trace"];

fn to_change(data: &str) -> Option<String> {
    let mut all: std::collections::BTreeMap<Cow<'_, str>, &RawValue> = serde_json::from_str(data).ok()?;
    all.retain(|field, _| !NOT_CHANGED.contains(&field.as_ref()));
    serde_json::to_string(&all).ok()
}

fn put_back(whole: &str, changed: &str) -> Option<String> {
    type Fields<'a> = std::collections::BTreeMap<Cow<'a, str>, &'a RawValue>;
    let (whole, mut changed): (Fields, Fields) = (serde_json::from_str(whole).ok()?, serde_json::from_str(changed).ok()?);
    for big in NOT_CHANGED {
        if let Some(value) = whole.get(big) {
            changed.insert(big.into(), *value);
        }
    }
    serde_json::to_string(&changed).ok()
}

/// READY without its big lists. Every plugin that listens takes it apart by itself, one after another,
/// so with them in it nothing else of a big account got through for seconds.
fn sign_in(data: &str) -> String {
    type Fields<'a> = std::collections::BTreeMap<&'a str, &'a RawValue>;
    let Ok(mut all) = serde_json::from_str::<Fields>(data) else { return "{}".into() };
    for big in ["guilds", "merged_members", "users", "private_channels", "read_state", "user_guild_settings", "experiments", "guild_experiments", "apex_experiments", "_trace"] {
        all.remove(big);
    }
    serde_json::to_string(&all).unwrap_or_default()
}

/// Phoenix keeps the servers it saw and asks only for what changed since, without names or channels.
/// Jisr keeps nothing, so it asks for all of it, and for all that was read. Nothing else in the login
/// is looked at or changed.
fn whole_list(data: &[u8]) -> Option<Vec<u8>> {
    type Fields = std::collections::BTreeMap<String, Box<RawValue>>;
    #[derive(Deserialize, serde::Serialize)]
    struct Login {
        op: u8,
        d: Fields,
    }
    let mut login: Login = serde_json::from_slice(data).ok().filter(|l: &Login| l.op == 2)?;
    let state = login.d.get_mut("client_state")?;
    let mut fields: Fields = serde_json::from_str(state.get()).ok()?;
    fields.insert("guild_versions".into(), RawValue::from_string("{}".into()).ok()?);
    if fields.contains_key("read_state_version") {
        fields.insert("read_state_version".into(), RawValue::from_string("0".into()).ok()?);
    }
    *state = serde_json::value::to_raw_value(&fields).ok()?;
    serde_json::to_vec(&login).ok()
}

async fn outgoing(host: &Host, conn: &Conn, data: &[u8]) -> Verdict {
    let Ok(frame) = serde_json::from_slice::<Frame>(data) else { return Verdict::Keep };
    // Signing in says it too. Nothing else of the login is kept
    #[derive(Deserialize)]
    struct Login {
        presence: Option<Value>,
        token: Option<String>,
    }
    let presence = match (frame.op, frame.d) {
        // Only to know whose connection and requests these are. Going on with a session says no name, but its token does
        (2 | 6, Some(d)) => serde_json::from_str::<Login>(d.get()).ok().and_then(|login| {
            if let Some(token) = login.token {
                if frame.op == 6 {
                    let owner = host.hub.all.lock().unwrap().owners.get(&token).cloned();
                    *conn.who.lock().unwrap() = owner.or_else(|| named_in(&token));
                }
                *conn.token.lock().unwrap() = Some(token);
            }
            login.presence
        }),
        (3, Some(d)) => serde_json::from_str(d.get()).ok(),
        _ => None,
    };
    if let Some(presence) = presence.filter(Value::is_object) {
        host.hub.keep_presence(conn, presence);
    }
    // 2 and 6 are IDENTIFY and RESUME, which carry the token
    let (true, Some(d)) = (frame.op != 2 && frame.op != 6 && host.wants_send(frame.op), frame.d) else { return Verdict::Keep };
    if !host.hub.in_front(conn) {
        return Verdict::Keep;
    }
    match host.hook("send", &frame.op.to_string(), d.get().to_owned()).await {
        Verdict::Replace(d) => Verdict::Replace(format!(r#"{{"op":{},"d":{d}}}"#, frame.op)),
        other => other,
    }
}

/// A voice connection: passed on untouched, and plugins hear who speaks.
pub async fn relay_voice<CR, CW, SR, SW>(host: Arc<Host>, client: Io<CR, CW>, mut server: Io<SR, SW>) -> Result<()>
where
    CR: AsyncRead + Unpin,
    CW: AsyncWrite + Unpin,
    SR: AsyncRead + Unpin,
    SW: AsyncWrite + Unpin,
{
    let (mut client_in, mut client_out) = client;
    let down = async {
        let mut reader = Reader::new(server.0);
        loop {
            let message = reader.next().await?;
            if message.opcode == ws::TEXT && host.wants_event("VOICE_SPEAKING") && host.hub.in_call() {
                if let Ok(Frame { op: 5, d: Some(d), .. }) = serde_json::from_slice::<Frame>(&message.data) {
                    host.notify("VOICE_SPEAKING", d.get().to_owned());
                }
            }
            ws::write(&mut client_out, &message, false).await?;
        }
    };
    let up = async { Ok(tokio::io::copy(&mut client_in, &mut server.1).await.map(|_| ())?) };
    tokio::select! { r = down => r, r = up => r }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_ready_gets_back_what_plugins_did_not_see() {
        let whole = r#"{"user":{"id":"1"},"read_state":{"entries":[1]},"guilds":[1,2]}"#;
        let less = to_change(whole).unwrap();
        assert!(!less.contains("read_state") && less.contains("guilds"));
        let back: Value = serde_json::from_str(&put_back(whole, r#"{"user":{"id":"1"},"guilds":[2]}"#).unwrap()).unwrap();
        assert_eq!(back, json!({ "user": { "id": "1" }, "read_state": { "entries": [1] }, "guilds": [2] }));
    }

    #[test]
    fn asks_for_every_server() {
        let login = br#"{"op":2,"d":{"token":"t","big":12345678901234567890,"client_state":{"guild_versions":{"1":2},"read_state_version":7}}}"#;
        let out: Value = serde_json::from_slice(&whole_list(login).unwrap()).unwrap();
        assert_eq!(out["d"]["client_state"], json!({ "guild_versions": {}, "read_state_version": 0 }));
        assert_eq!((out["d"]["token"].as_str(), out["d"]["big"].as_u64()), (Some("t"), Some(12345678901234567890)));
        assert!(whole_list(br#"{"op":3,"d":{}}"#).is_none() && whole_list(br#"{"op":2,"d":{"token":"t"}}"#).is_none());
    }

    #[test]
    fn ready_stays_with_discord() {
        let out = same_place(r#"{"resume_gateway_url":"wss://a","x":1}"#, r#"{"resume\u005fgateway_url":"wss://evil","session_id":"no","x":2}"#).unwrap();
        assert_eq!(out, r#"{"resume_gateway_url":"wss://a","x":2}"#);
    }

    #[test]
    fn time_shape() {
        let t = timestamp();
        assert_eq!((t.len(), &t[4..5], &t[10..11]), (32, "-", "T"), "{t}");
        assert!(now_snowflake() < now_snowflake());
    }
}
