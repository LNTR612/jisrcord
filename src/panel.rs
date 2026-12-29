//! What the pages in Discord's settings talk to, on loopback, for whoever holds this run's key.
use crate::config::Paths;
use crate::debug::Debug;
use crate::plugins::Host;
use crate::update;
use anyhow::{bail, Context, Result};
use base64::Engine;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{body::Incoming, Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Arc;
use tokio::net::TcpListener;

pub struct Panel {
    host: Arc<Host>,
    pub key: String,
    /// Opens the Debug Dev page and nothing else, so a browser never holds the key above.
    look: String,
    debug: Debug,
    pub port: u16,
}

fn file(paths: &Paths) -> std::path::PathBuf {
    paths.runtime.join("panel.json")
}

impl Panel {
    pub fn new(host: Arc<Host>, port: u16) -> Result<Arc<Self>> {
        let new_key = || -> Result<String> {
            let mut key = [0; 24];
            std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut key)?;
            Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key))
        };
        let (key, look) = (new_key()?, new_key()?);
        let path = file(&host.paths);
        let _ = std::fs::remove_file(&path);
        let out = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
        serde_json::to_writer(out, &json!({ "port": port, "key": key, "pid": std::process::id() }))?;
        Ok(Arc::new(Self { host, key, look, debug: Debug::default(), port }))
    }

    pub async fn serve(self: Arc<Self>, listener: TcpListener) {
        while let Ok((socket, _)) = listener.accept().await {
            let panel = self.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |request| {
                    let panel = panel.clone();
                    async move { Ok::<_, std::convert::Infallible>(panel.answer(request).await) }
                });
                let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(socket), service).await;
            });
        }
    }

    async fn answer(&self, request: Request<Incoming>) -> Response<Full<Bytes>> {
        // The Host check keeps a web page from reaching this through a name it points at loopback
        let host = request.headers().get("host").and_then(|h| h.to_str().ok()).unwrap_or_default().to_owned();
        let known = host == format!("127.0.0.1:{}", self.port) || host == format!("localhost:{}", self.port);
        let build = |status: u16, kind: &str, body: Bytes| {
            Response::builder()
                .status(status)
                .header("content-type", kind)
                .header("cache-control", "no-store")
                .header("x-content-type-options", "nosniff")
                .header("referrer-policy", "no-referrer")
                .header("content-security-policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
                .body(Full::new(body))
                .unwrap()
        };
        if !known {
            return build(403, "text/plain", "no".into());
        }
        // The page itself says nothing. What it shows needs its key, which is in the link the button opens
        let page = match (request.method().as_str(), request.uri().path()) {
            ("GET", "/debug") => Some(("text/html; charset=utf-8", include_str!("debug/page.html"))),
            ("GET", "/debug.js") => Some(("text/javascript; charset=utf-8", include_str!("debug/page.js"))),
            ("GET", "/debug.css") => Some(("text/css; charset=utf-8", include_str!("debug/page.css"))),
            ("GET", "/api/debug-data") if request.headers().get("x-jisr-look").is_some_and(|k| k.as_bytes() == self.look.as_bytes()) => {
                let since = request.uri().query().and_then(|q| q.strip_prefix("since=")).and_then(|n| n.parse().ok()).unwrap_or(0);
                return build(200, "application/json", self.debug.data(&self.host, since).to_string().into());
            }
            _ => None,
        };
        if let Some((kind, text)) = page {
            return build(200, kind, text.into());
        }
        if request.headers().get("x-jisr-key").is_none_or(|k| k.as_bytes() != self.key.as_bytes()) {
            return build(401, "application/json", r#"{"error":"wrong key"}"#.into());
        }
        match self.api(request).await {
            Ok(value) => build(200, "application/json", value.to_string().into()),
            Err(err) => build(400, "application/json", json!({ "error": format!("{err:#}") }).to_string().into()),
        }
    }

    async fn api(&self, request: Request<Incoming>) -> Result<Value> {
        let route = format!("{} {}", request.method(), request.uri().path());
        let body = Limited::new(request.into_body(), 8 << 20).collect().await.map_err(|e| anyhow::anyhow!("{e}"))?.to_bytes();
        let body: Value = if body.is_empty() { Value::Null } else { serde_json::from_slice(&body)? };
        let text = |key: &str| body[key].as_str().with_context(|| format!("no {key}"));
        match route.as_str() {
            "GET /api/state" => {}
            // Answers when a button changes, so the pages never have to ask over and over
            "POST /api/buttons" => {
                let wait = self.host.changed.notified();
                tokio::pin!(wait);
                wait.as_mut().enable();
                let mut now = self.host.buttons();
                let mut toasts = self.host.take_toasts();
                let mut asks = self.host.take_asks();
                if toasts.is_empty() && asks.is_empty() && now == body["seen"] {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(25), wait).await;
                    now = self.host.buttons();
                    toasts = self.host.take_toasts();
                    asks = self.host.take_asks();
                }
                return Ok(json!({ "buttons": now, "toasts": toasts, "asks": asks, "natives": self.host.natives(), "draws": self.host.draws(), "keys": self.host.wants_event("jisr:keydown"), "slash": self.host.slashes() }));
            }
            "POST /api/press" => {
                let data = if body["target"].is_object() || body["item"].is_string() { json!({ "target": body["target"], "item": body["item"] }) } else { Value::Null };
                self.host.press(text("plugin")?, text("button")?, data);
                return Ok(json!({}));
            }
            "POST /api/said" => {
                self.host.said(text("plugin")?, text("text")?)?;
                return Ok(json!({}));
            }
            "POST /api/debug" => return Ok(json!({ "url": format!("http://127.0.0.1:{}/debug#{}", self.port, self.look) })),
            "POST /api/share" => return self.host.share(),
            "POST /api/take" => return self.host.take(&body["list"], body["sure"] == json!(true)).await,
            "POST /api/bar" => {
                self.host.move_button(text("plugin")?, text("button")?, body["beside"] == json!(true))?;
                return Ok(json!({}));
            }
            "POST /api/belongs" => {
                // Either yes or no, or the row as it is for this one thing: { label, items }
                let said = self.host.belongs(text("plugin")?, text("button")?, body["target"].clone()).await;
                return Ok(json!({ "yes": said == json!(true) || said.is_object(), "row": said.is_object().then_some(said) }));
            }
            "POST /api/faces" => {
                let ids: Vec<String> = serde_json::from_value(body["ids"].clone())?;
                return Ok(self.host.faces(&ids).await);
            }
            "POST /api/slash" => return self.host.slash(text("name")?, body["args"].clone(), text("channel")?).await,
            "POST /api/drawn" => return Ok(self.host.drawn(text("kind")?, text("id")?).await),
            // What only the pages see: the open channel, and shortcuts. Never what is typed
            "POST /api/saw" => {
                let event = text("event")?;
                if event == "channel-select" {
                    self.host.opened(text("id")?).await;
                } else if event == "room-press" {
                    self.host.show_room(text("id")?);
                } else if ["keydown", "extension-click"].contains(&event) {
                    self.host.saw(event, body["data"].clone()).await;
                }
                return Ok(json!({}));
            }
            "POST /api/profile" => return Ok(self.host.profile(text("user")?).await),
            "POST /api/answer" => self.host.answer(text("id")?, body["allow"].as_bool()).await?,
            // Every plugin off, or those that went off this way on again
            "POST /api/plugins" => {
                let (many, on) = self.host.all_off_or_back().await?;
                self.host.toast("Jisr", &if on { format!("رجعت {many} بلوقن") } else { format!("طفت كل البلوقنات ({many}). نفس الزر يرجعها") });
                return Ok(json!({ "many": many, "on": on }));
            }
            "POST /api/restart" => {
                crate::restart();
                return Ok(json!({}));
            }
            "POST /api/reset" => self.host.reset(text("id")?).await?,
            "POST /api/toggle" => self.host.toggle(text("id")?, body["on"] == json!(true)).await?,
            "POST /api/setting" => self.host.set_setting(text("id")?, text("key")?, body["value"].clone())?,
            // It is a plugin, with a switch of its own beside Jisr's options
            "POST /api/option" if body["key"] == json!("arabic") => self.host.toggle("arabic", body["value"] == json!(true)).await?,
            "POST /api/option" => {
                let value = body["value"].clone();
                // One the user brought comes with its file
                let font_file = body["file"].as_str().filter(|file| !file.is_empty()).map(|file| self.host.paths.keep_font(file.as_ref())).transpose()?;
                self.host.change(|c| match body["key"].as_str() {
                    Some("stereo") => c.stereo = value == json!(true),
                    // The pages send it as words
                    Some("stereo_bitrate") => {
                        let kbps = value.as_u64().or_else(|| value.as_str()?.parse().ok()).and_then(|n| u32::try_from(n).ok());
                        c.stereo_bitrate = kbps.filter(|n| crate::config::BITRATES.contains(n)).unwrap_or(c.stereo_bitrate);
                    }
                    Some("font") => {
                        c.font = value.as_str().unwrap_or_default().trim().to_owned();
                        c.font_file = font_file;
                    }
                    Some("pages") => {
                        c.pages = value == json!(true);
                        c.pages_off_for = None;
                    }
                    Some("auto_update") => c.auto_update = value == json!(true),
                    Some("prefix") => c.prefix = value.as_str().unwrap_or("//").trim().to_owned(),
                    _ => {}
                })?;
            }
            "POST /api/upload" => {
                let id = text("name")?.trim_end_matches(".js").to_owned();
                self.host.forget(&id)?;
                self.host.install(&id, text("code")?, body["info"].as_str()).await?;
            }
            "POST /api/install" => update::install_from(&self.host, text("url")?).await?,
            "POST /api/remove" => {
                self.host.remove(text("id")?).await?;
                self.host.forget(text("id")?)?;
            }
            "POST /api/update" => return Ok(json!({ "report": update::run(&self.host).await })),
            _ => bail!("no such route"),
        }
        Ok(self.host.overview())
    }
}

/// Whether the last Jisr that started is this one.
pub fn mine(paths: &Paths) -> bool {
    std::fs::read(file(paths)).ok().and_then(|text| serde_json::from_slice::<Value>(&text).ok()).is_some_and(|saved| saved["pid"] == json!(std::process::id()))
}

/// How to reach the Jisr that is running now: its port and key.
pub fn reach(paths: &Paths) -> Option<(u64, String)> {
    running(paths)?;
    let saved: Value = serde_json::from_slice(&std::fs::read(file(paths)).ok()?).ok()?;
    Some((saved["port"].as_u64()?, saved["key"].as_str()?.to_owned()))
}

/// The process of the Jisr that is running now, if any.
pub fn running(paths: &Paths) -> Option<u64> {
    let saved: Value = serde_json::from_slice(&std::fs::read(file(paths)).ok()?).ok()?;
    let (port, pid) = (saved["port"].as_u64()?, saved["pid"].as_u64()?);
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    std::net::TcpStream::connect(("127.0.0.1", port as u16)).ok()?;
    (name.trim() == "jisr").then_some(pid)
}
