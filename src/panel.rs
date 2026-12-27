//! What the pages in Discord's settings talk to, on loopback, for whoever holds this run's key.
use crate::config::Paths;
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
    pub port: u16,
}

fn file(paths: &Paths) -> std::path::PathBuf {
    paths.runtime.join("panel.json")
}

impl Panel {
    pub fn new(host: Arc<Host>, port: u16) -> Result<Arc<Self>> {
        let mut key = [0; 24];
        std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut key)?;
        let key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key);
        let path = file(&host.paths);
        let _ = std::fs::remove_file(&path);
        let out = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
        serde_json::to_writer(out, &json!({ "port": port, "key": key, "pid": std::process::id() }))?;
        Ok(Arc::new(Self { host, key, port }))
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
                .body(Full::new(body))
                .unwrap()
        };
        if !known {
            return build(403, "text/plain", "no".into());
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
                if toasts.is_empty() && now == body["seen"] {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(25), wait).await;
                    now = self.host.buttons();
                    toasts = self.host.take_toasts();
                }
                return Ok(json!({ "buttons": now, "toasts": toasts }));
            }
            "POST /api/press" => {
                self.host.press(text("plugin")?, text("button")?);
                return Ok(json!({}));
            }
            "POST /api/faces" => {
                let ids: Vec<String> = serde_json::from_value(body["ids"].clone())?;
                return Ok(self.host.faces(&ids).await);
            }
            "POST /api/reset" => self.host.reset(text("id")?).await?,
            "POST /api/toggle" => self.host.toggle(text("id")?, body["on"] == json!(true)).await?,
            "POST /api/setting" => self.host.set_setting(text("id")?, text("key")?, body["value"].clone())?,
            "POST /api/option" => {
                let value = body["value"].clone();
                self.host.change(|c| match body["key"].as_str() {
                    Some("stereo") => c.stereo = value == json!(true),
                    Some("pages") => {
                        c.pages = value == json!(true);
                        c.pages_off_for = None;
                    }
                    Some("auto_update") => c.auto_update = value == json!(true),
                    Some("prefix") => c.prefix = value.as_str().unwrap_or("//").trim().to_owned(),
                    Some("repo") => c.repo = value.as_str().map(|s| s.trim().trim_start_matches("https://github.com/").trim_matches('/').to_owned()).filter(|s| !s.is_empty()),
                    _ => {}
                })?;
            }
            "POST /api/upload" => {
                let id = text("name")?.trim_end_matches(".js").to_owned();
                self.host.install(&id, text("code")?, body["info"].as_str()).await?;
            }
            "POST /api/install" => drop(update::install_from(&self.host, text("url")?).await?),
            "POST /api/remove" => self.host.remove(text("id")?).await?,
            "POST /api/update" => return Ok(json!({ "report": update::run(&self.host).await })),
            _ => bail!("no such route"),
        }
        Ok(self.host.overview())
    }
}

/// The process of the Jisr that is running now, if any.
pub fn running(paths: &Paths) -> Option<u64> {
    let saved: Value = serde_json::from_slice(&std::fs::read(file(paths)).ok()?).ok()?;
    let (port, pid) = (saved["port"].as_u64()?, saved["pid"].as_u64()?);
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    std::net::TcpStream::connect(("127.0.0.1", port as u16)).ok()?;
    (name.trim() == "jisr").then_some(pid)
}
