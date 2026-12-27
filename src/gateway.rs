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
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

/// Sent again on the requests Jisr makes, so they look like the client's own. Memory only.
const KEPT_HEADERS: &[&str] = &[
    "authorization", "user-agent", "x-super-properties", "x-discord-locale", "x-discord-timezone", "x-debug-options",
    "x-installation-id", "accept-language",
];
/// Paths plugins can neither call nor watch: they carry passwords, codes, payments or grants.
const PRIVATE: &[&str] = &["/auth", "/mfa", "/users/@me/mfa", "/users/@me/billing", "/users/@me/remote-auth", "/oauth2", "/users/disable"];

#[derive(Clone)]
struct Conn {
    id: u64,
    to_client: UnboundedSender<Vec<u8>>,
    to_server: UnboundedSender<Message>,
    seq: Arc<AtomicU64>,
}

pub struct Hub {
    pub state: Mutex<State>,
    conn: Mutex<Option<Conn>>,
    headers: Mutex<HeaderMap>,
    pub http: reqwest::Client,
    next: AtomicU64,
    reached: AtomicBool,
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

fn dispatch(name: &str, seq: u64, data: &str) -> Vec<u8> {
    format!(r#"{{"t":{},"s":{seq},"op":0,"d":{data}}}"#, json!(name)).into_bytes()
}

pub fn is_private(path: &str) -> bool {
    path == "/users/@me" || PRIVATE.iter().any(|p| path == *p || path.strip_prefix(p).is_some_and(|rest| rest.starts_with('/')))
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
        Self { state: Mutex::default(), conn: Mutex::default(), headers: Mutex::default(), http, next: AtomicU64::new(1), reached: AtomicBool::new(false) }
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

    pub fn learn(&self, headers: &hyper::HeaderMap) {
        if !headers.contains_key("authorization") {
            return;
        }
        let mut kept = HeaderMap::new();
        for name in KEPT_HEADERS {
            if let Some(value) = headers.get(*name).and_then(|v| HeaderValue::from_bytes(v.as_bytes()).ok()) {
                kept.insert(HeaderName::from_static(name), value);
            }
        }
        *self.headers.lock().unwrap() = kept;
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
        let _ = conn.to_client.send(dispatch(event, conn.seq.load(Ordering::Relaxed), &data));
        Ok(())
    }

    pub fn connection(&self) -> Result<()> {
        self.conn().map(|_| ())
    }

    pub fn may_send(op: u8) -> Result<()> {
        // Presence, voice state, and the requests for members and channels. Never a login.
        if ![3, 4, 8, 13, 14, 37].contains(&op) {
            bail!("plugins can't send gateway op {op}");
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
        let bare = path.split(['?', '#']).next().unwrap_or_default();
        if !path.starts_with('/') || path.contains("..") || path.contains(['\\', '%']) && is_private(&bare.to_lowercase().replace('%', "/")) {
            bail!("not a Discord API path: {path}");
        }
        if is_private(bare) && !(method == "GET" && bare == "/users/@me") {
            bail!("plugins can't use {bare}");
        }
        let headers = self.headers.lock().unwrap().clone();
        if headers.is_empty() {
            bail!("Discord is not signed in yet");
        }
        let (url, host) = crate::proxy::address("discord.com", &format!("/api/v9{path}"));
        let mut request = self.http.request(method.parse()?, url).headers(headers).timeout(Duration::from_secs(20));
        if let Some(host) = host {
            request = request.header("host", host);
        }
        if !body.is_null() {
            request = request.header("content-type", "application/json").body(body.to_string());
        }
        Ok(async move {
            for _ in 0..2 {
                let answer = request.try_clone().context("request")?.send().await.map_err(|e| e.without_url())?;
                let wait = answer.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<f64>().ok());
                match (answer.status().as_u16(), wait) {
                    (429, Some(wait)) if wait <= 10.0 => tokio::time::sleep(Duration::from_secs_f64(wait.max(0.1))).await,
                    _ => return read(answer).await,
                }
            }
            read(request.send().await.map_err(|e| e.without_url())?).await
        })
    }

    pub fn fetch(&self, url: &str, options: &Value) -> Result<impl Future<Output = Result<Value>> + Send + 'static> {
        let parsed: reqwest::Url = url.parse()?;
        if !["http", "https"].contains(&parsed.scheme()) {
            bail!("only http and https");
        }
        let method = options["method"].as_str().unwrap_or("GET").parse()?;
        let mut request = self.http.request(method, parsed).timeout(Duration::from_secs(20));
        for (name, value) in options["headers"].as_object().into_iter().flatten() {
            request = request.header(name, value.as_str().unwrap_or_default());
        }
        if let Some(body) = options["body"].as_str() {
            request = request.body(body.to_owned());
        }
        Ok(async move { read(request.send().await?).await })
    }
}

async fn read(answer: reqwest::Response) -> Result<Value> {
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
    let conn = Conn { id: hub.next.fetch_add(1, Ordering::Relaxed), to_client: emit_tx, to_server: server_tx.clone(), seq: Arc::default() };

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
                match outgoing(&host, &message.data).await {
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
    let mut active = hub.conn.lock().unwrap();
    if active.as_ref().is_some_and(|c| c.id == conn.id) {
        *active = None;
    }
    result
}

async fn incoming(host: &Host, conn: &Conn, text: Vec<u8>) -> Option<Vec<u8>> {
    let Ok(frame) = serde_json::from_slice::<Frame>(&text) else { return Some(text) };
    let (0, Some(name), Some(d)) = (frame.op, frame.t.as_deref(), frame.d) else { return Some(text) };
    let seq = frame.s.unwrap_or_else(|| conn.seq.load(Ordering::Relaxed));
    conn.seq.store(seq, Ordering::Relaxed);
    if name == "READY" || name == "RESUMED" {
        *host.hub.conn.lock().unwrap() = Some(conn.clone());
        // Signing in passes through many megabytes once, which the allocator would hold on to
        tokio::task::spawn_blocking(|| {
            std::thread::sleep(Duration::from_secs(8));
            // SAFETY: malloc_trim only hands unused memory back
            unsafe { libc::malloc_trim(0) };
        });
    }
    let verdict = if host.wants_event(name) { host.hook("event", name, d.get().to_owned()).await } else { Verdict::Keep };
    // After the plugins, so while they run `state` still holds what was there before
    if state::EVENTS.contains(&name) {
        let mut state = host.hub.state.lock().unwrap();
        state.event(name, d.get());
    }
    match verdict {
        Verdict::Keep => Some(text),
        Verdict::Drop => None,
        Verdict::Replace(d) => Some(dispatch(name, seq, &d)),
    }
}

async fn outgoing(host: &Host, data: &[u8]) -> Verdict {
    let Ok(frame) = serde_json::from_slice::<Frame>(data) else { return Verdict::Keep };
    // 2 and 6 are IDENTIFY and RESUME, which carry the token
    let (true, Some(d)) = (frame.op != 2 && frame.op != 6 && host.wants_send(frame.op), frame.d) else { return Verdict::Keep };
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
            if message.opcode == ws::TEXT && host.wants_event("VOICE_SPEAKING") {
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
    fn private_paths() {
        for path in ["/auth/login", "/users/@me", "/users/@me/billing/payments", "/oauth2/authorize"] {
            assert!(is_private(path), "{path}");
        }
        for path in ["/channels/1/messages", "/users/@me/settings", "/authors", "/users/@me/channels"] {
            assert!(!is_private(path), "{path}");
        }
    }

    #[test]
    fn time_shape() {
        let t = timestamp();
        assert_eq!((t.len(), &t[4..5], &t[10..11]), (32, "-", "T"), "{t}");
        assert!(now_snowflake() < now_snowflake());
    }
}
