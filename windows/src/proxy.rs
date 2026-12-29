//! Where Phoenix's connections arrive. Discord's API and gateways are opened up for plugins;
//! everything else goes straight through, still encrypted end to end.
use crate::codec::Kind;
use crate::gateway::{self, now_snowflake, timestamp, Whose};
use crate::names;
use crate::makers;
use crate::secrets::is_private;
use crate::plugins::{Host, Verdict};
use crate::tls::Authority;
use anyhow::{bail, Context, Result};
use bytes::Bytes;
use futures_util::TryStreamExt;
use http_body_util::{combinators::UnsyncBoxBody, BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

type Body = UnsyncBoxBody<Bytes, reqwest::Error>;
trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

pub struct Proxy {
    pub host: Arc<Host>,
    pub authority: Authority,
    pub tls: Arc<rustls::ClientConfig>,
}

#[cfg(feature = "test-upstream")]
fn mock() -> Option<String> {
    std::env::var("JISR_TEST_UPSTREAM").ok()
}

/// The address to use for a path on a Discord host, and the Host header when it has to be set by hand.
pub fn address(host: &str, path: &str) -> (String, Option<String>) {
    #[cfg(feature = "test-upstream")]
    if let Some(mock) = mock() {
        return (format!("http://{mock}{path}"), Some(host.to_owned()));
    }
    (format!("https://{host}{path}"), None)
}

fn opens_up(host: &str) -> bool {
    // The QR sign-in's own gateway stays closed: nothing in it is a plugin's business
    host != "remote-auth-gateway.discord.gg"
        && (host == "discord.com" || host.ends_with(".discord.gg") || host.ends_with(".discord.media") || host == "discord.media")
}

fn full(status: u16, body: impl Into<Bytes>) -> Response<Body> {
    let mut response = Response::new(Full::new(body.into()).map_err(|never| match never {}).boxed_unsync());
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    response.headers_mut().insert("content-type", "application/json".parse().unwrap());
    response
}

impl Proxy {
    pub async fn serve(self: Arc<Self>, listener: TcpListener) {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            let _ = socket.set_nodelay(true);
            let proxy = self.clone();
            tokio::spawn(async move {
                if let Err(err) = proxy.accept(socket).await {
                    if std::env::var_os("JISR_DEBUG").is_some() {
                        eprintln!("jisr: connection: {err:#}");
                    }
                }
            });
        }
    }

    async fn accept(self: Arc<Self>, mut socket: TcpStream) -> Result<()> {
        let head = tokio::time::timeout(Duration::from_secs(10), read_head(&mut socket)).await??;
        let line = head.lines().next().unwrap_or_default();
        if std::env::var_os("JISR_DEBUG").is_some() {
            eprintln!("jisr: {line}");
        }
        let Some(target) = line.strip_prefix("CONNECT ").and_then(|l| l.split(' ').next()) else {
            socket.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n").await?;
            return Ok(());
        };
        let (name, port) = target.rsplit_once(':').context("no port")?;
        let (name, port) = (name.trim_matches(['[', ']']).to_ascii_lowercase(), port.parse::<u16>()?);

        if opens_up(&name) {
            socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
            // The browser inside Phoenix keeps its own list of authorities and would refuse ours
            if !is_browser(&socket).await? {
                self.host.hub.arrived();
                let config = self.authority.server_config(&name)?;
                let tls = tokio_rustls::TlsAcceptor::from(config).accept(socket).await.context("Phoenix refused Jisr's certificate")?;
                return self.http(tls, name, port).await;
            }
            let mut upstream = TcpStream::connect((name.as_str(), port)).await?;
            tokio::io::copy_bidirectional(&mut socket, &mut upstream).await?;
            return Ok(());
        }
        match tokio::time::timeout(Duration::from_secs(15), TcpStream::connect((name.as_str(), port))).await {
            Ok(Ok(mut upstream)) => {
                let _ = upstream.set_nodelay(true);
                socket.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
                tokio::io::copy_bidirectional(&mut socket, &mut upstream).await?;
            }
            _ => socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await?,
        }
        Ok(())
    }

    async fn http(self: Arc<Self>, io: impl Io + 'static, name: String, port: u16) -> Result<()> {
        let service = hyper::service::service_fn(move |request| {
            let (proxy, name) = (self.clone(), name.clone());
            async move {
                let upgrade = request.headers().contains_key("sec-websocket-key");
                let answer = if upgrade { proxy.upgrade(request, name, port).await } else { proxy.request(request, &name).await };
                Ok::<_, std::convert::Infallible>(answer.unwrap_or_else(|err| {
                    eprintln!("jisr: Discord could not be reached: {err:#}");
                    full(502, r#"{"message":"Jisr could not reach Discord","code":0}"#)
                }))
            }
        });
        hyper::server::conn::http1::Builder::new().preserve_header_case(true).serve_connection(TokioIo::new(io), service).with_upgrades().await?;
        Ok(())
    }

    // ---- WebSockets ----

    async fn dial(&self, name: &str, port: u16) -> Result<Box<dyn Io>> {
        #[cfg(feature = "test-upstream")]
        if let Some(mock) = mock() {
            return Ok(Box::new(TcpStream::connect(mock).await?));
        }
        let tcp = TcpStream::connect((name, port)).await?;
        tcp.set_nodelay(true)?;
        let server = rustls::pki_types::ServerName::try_from(name.to_owned())?;
        Ok(Box::new(tokio_rustls::TlsConnector::from(self.tls.clone()).connect(server, tcp).await?))
    }

    async fn upgrade(&self, mut request: Request<Incoming>, name: String, port: u16) -> Result<Response<Body>> {
        let upstream = tokio::time::timeout(Duration::from_secs(15), self.dial(&name, port)).await??;
        let path = request.uri().path_and_query().map_or("/", |p| p.as_str()).to_owned();
        let key = request.headers().get("sec-websocket-key").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
        let upgraded = hyper::upgrade::on(&mut request);

        // The request goes on as Phoenix wrote it, down to the capitals in header names: Discord's
        // firewall refuses `origin` where it expects `Origin`
        let (mut head, _) = request.into_parts();
        // Without extensions, frames hold exactly what was sent
        head.headers.remove("sec-websocket-extensions");
        let (mut sender, connection) = hyper::client::conn::http1::Builder::new()
            .preserve_header_case(true)
            .handshake(TokioIo::new(upstream))
            .await?;
        tokio::spawn(connection.with_upgrades());
        let mut answer =
            tokio::time::timeout(Duration::from_secs(15), sender.send_request(Request::from_parts(head, Full::<Bytes>::default()))).await??;
        if answer.status() != StatusCode::SWITCHING_PROTOCOLS {
            self.host.log("jisr", "warn", &format!("{name} refused the connection: {}", answer.status()));
            return Ok(full(answer.status().as_u16(), ""));
        }
        let upstream = hyper::upgrade::on(&mut answer);

        let (host, query) = (self.host.clone(), path.split_once('?').map_or("", |(_, q)| q).to_owned());
        tokio::spawn(async move {
            let run = async {
                let upstream = TokioIo::new(upstream.await?);
                let client = tokio::io::split(TokioIo::new(upgraded.await?));
                if name.ends_with("discord.media") {
                    return gateway::relay_voice(host, client, tokio::io::split(upstream)).await;
                }
                match Kind::from_query(&query) {
                    Some(kind) => gateway::relay(host, kind, client, tokio::io::split(upstream)).await,
                    None => {
                        eprintln!("jisr: this Discord speaks a gateway format Jisr can't read ({query}); plugins are off");
                        let (mut a, mut b) = (client.0.unsplit(client.1), upstream);
                        Ok(tokio::io::copy_bidirectional(&mut a, &mut b).await.map(|_| ())?)
                    }
                }
            };
            if let Err(err) = run.await {
                if err.downcast_ref::<std::io::Error>().is_none() {
                    eprintln!("jisr: gateway closed: {err:#}");
                }
            }
        });

        let mut response = full(101, "");
        let headers = response.headers_mut();
        headers.clear();
        headers.insert("upgrade", "websocket".parse()?);
        headers.insert("connection", "Upgrade".parse()?);
        headers.insert("sec-websocket-accept", crate::ws::accept_key(&key).parse()?);
        Ok(response)
    }

    // ---- API requests ----

    /// Writes down what Discord turned away, and each try to join a server, so there is something to look at after.
    async fn request(&self, request: Request<Incoming>, name: &str) -> Result<Response<Body>> {
        let (method, path) = (request.method().clone(), request.uri().path().to_owned());
        let answer = self.pass(request, name).await?;
        let api = path.strip_prefix("/api/v").and_then(|rest| rest.find('/').map(|at| &rest[at..])).unwrap_or("");
        let status = answer.status().as_u16();
        if !api.is_empty() && (matches!(status, 401 | 403 | 429) || method == "POST" && api.starts_with("/invites/")) {
            self.host.pace.note("Discord", &format!("{method} {}", crate::pace::masked(api)), &status.to_string());
        }
        Ok(answer)
    }

    async fn pass(&self, request: Request<Incoming>, name: &str) -> Result<Response<Body>> {
        let path = request.uri().path().to_owned();
        if let Some(png) = (name == "discord.com").then(|| makers::picture(&path)).flatten() {
            let mut picture = full(200, png);
            picture.headers_mut().insert("content-type", "image/png".parse()?);
            return Ok(picture);
        }
        let api = path.strip_prefix("/api/v").and_then(|rest| rest.find('/').map(|at| rest[at..].to_owned()));
        let (Some(api), "discord.com") = (api, name) else { return self.forward(request, name).await };
        let whose = self.host.hub.learn(request.headers());
        let method = request.method().as_str().to_owned();
        let parts: Vec<&str> = api.split('/').skip(1).collect();
        // Where a name is changed
        let renames = matches!((method.as_str(), parts.as_slice()),
            ("PATCH", ["users", "@me"] | ["users", "@me", "profile"] | ["guilds", _, "members", _] | ["users", "@me", "relationships", _]));
        if is_private(&api) {
            if renames && !request.headers().contains_key("content-encoding") {
                let (head, body) = request.into_parts();
                let bytes = body.collect().await?.to_bytes();
                return self.pass_on(head, Outgoing::Whole(names::plain(&bytes).map_or(bytes, Bytes::from)), name).await;
            }
            return self.forward(request, name).await;
        }

        let json_body = request.headers().get("content-type").is_some_and(|v| v.as_bytes().starts_with(b"application/json"))
            && !request.headers().contains_key("content-encoding");
        let message = match (method.as_str(), parts.as_slice()) {
            // Plugins have no say in what another account does behind the one in front
            _ if !whose.front => None,
            ("POST", ["channels", channel, "messages"]) if json_body => Some((*channel, false)),
            ("PATCH", ["channels", channel, "messages", _]) if json_body => Some((*channel, true)),
            _ => None,
        };
        let patterns = if whose.front { self.host.wants_request(&method, &api) } else { Vec::new() };
        let mut page = None;
        if let ("GET", ["channels", channel, "messages"]) = (method.as_str(), parts.as_slice()) {
            let host = self.host.clone();
            let opened = (*channel).to_owned();
            if whose.front {
                tokio::spawn(async move { host.opened(&opened).await });
            } else {
                self.host.hub.of(&whose, |state| state.active = Some(opened));
            }
            page = self.host.wants_history().then_some(*channel);
        }
        let badge = match (method.as_str(), parts.as_slice()) {
            ("GET", ["users", user, "profile"]) => makers::badge_of(user),
            _ => None,
        };
        let acks = method == "POST" && api == "/read-states/ack-bulk" && json_body;
        let named = match (method.as_str(), parts.as_slice()) {
            ("GET", ["channels", _, "messages" | "pins", ..] | ["guilds", _, "messages" | "threads" | "members", ..] | ["users", _] | ["users", _, "profile" | "relationships" | "channels"]) => true,
            _ => message.is_some(),
        };
        let query = request.uri().query().unwrap_or_default().to_owned();
        let mut request = request;
        if page.is_some() || badge.is_some() || named {
            request.headers_mut().insert("accept-encoding", "identity".parse()?);
        }
        if message.is_none() && patterns.is_empty() && page.is_none() && badge.is_none() && !named && !(renames && json_body) && !acks {
            return self.forward(request, name).await;
        }

        let (head, body) = request.into_parts();
        let mut bytes = body.collect().await?.to_bytes();
        if let Some((channel, edit)) = message {
            match self.message(channel, edit, &bytes).await {
                Sent::Keep => {}
                Sent::Changed(new) => bytes = new,
                Sent::Swallowed(answer) => return Ok(full(200, answer)),
            }
        }
        for pattern in patterns {
            let body = if json_body { serde_json::from_slice(&bytes).unwrap_or(Value::Null) } else { Value::Null };
            let seen = json!({ "method": method, "path": api, "body": body });
            match self.host.hook("request", &pattern, seen.to_string()).await {
                Verdict::Keep => {}
                Verdict::Drop => {
                    let mut response = full(204, "");
                    response.headers_mut().clear();
                    return Ok(response);
                }
                Verdict::Replace(new) => {
                    let new: Value = serde_json::from_str(&new)?;
                    if let Some(answer) = new.get("respond") {
                        return Ok(full(answer["status"].as_u64().unwrap_or(200) as u16, answer["body"].to_string()));
                    }
                    if json_body {
                        bytes = new["body"].to_string().into();
                    }
                }
            }
        }
        if renames && json_body {
            bytes = names::plain(&bytes).map_or(bytes, Bytes::from);
        }
        let read = acks.then(|| bytes.clone());
        let answer = self.pass_on(head, if method == "GET" { Outgoing::Nothing } else { Outgoing::Whole(bytes) }, name).await?;
        if let Some(read) = read.filter(|_| answer.status().is_success()) {
            self.host.hub.of(&whose, |state| state.acked(&read));
        }
        let answer = match (badge, page) {
            (Some(badge), _) => self.with_badge(answer, badge).await?,
            (_, Some(channel)) => self.history(answer, channel, &query, &whose).await?,
            _ => answer,
        };
        if named { self.with_names(answer).await } else { Ok(answer) }
    }

    /// Passes an answer on with names that Phoenix lays out right.
    async fn with_names(&self, answer: Response<Body>) -> Result<Response<Body>> {
        let (mut head, body) = answer.into_parts();
        if !head.status.is_success() || head.headers.contains_key("content-encoding") {
            return Ok(Response::from_parts(head, body));
        }
        let mut bytes = body.collect().await?.to_bytes();
        if let Some(new) = names::marked(&bytes) {
            bytes = new.into();
            head.headers.remove("content-length");
            head.headers.remove("etag");
        }
        Ok(Response::from_parts(head, Full::new(bytes).map_err(|never| match never {}).boxed_unsync()))
    }

    async fn message(&self, channel: &str, edit: bool, bytes: &Bytes) -> Sent {
        let Ok(mut body) = serde_json::from_slice::<Value>(bytes) else { return Sent::Keep };
        let content = body["content"].as_str().unwrap_or_default().to_owned();
        if !edit {
            let prefix = self.host.config.lock().unwrap().prefix.clone();
            if let Some(line) = content.strip_prefix(&prefix).filter(|_| !prefix.is_empty()) {
                let (name, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                if name == "jisr" {
                    self.help(channel, args.trim(), &prefix);
                    return self.swallow(channel, &body);
                }
                if let Some(plugin) = self.host.command(name) {
                    self.host.run_command(plugin, name, args.trim(), channel);
                    return self.swallow(channel, &body);
                }
            }
        }
        if !self.host.wants_message(edit) || !body.is_object() {
            return Sent::Keep;
        }
        body["channel_id"] = json!(channel);
        match self.host.hook(if edit { "edit" } else { "message" }, channel, body.to_string()).await {
            Verdict::Keep => Sent::Keep,
            Verdict::Drop if edit => Sent::Keep,
            Verdict::Drop => self.swallow(channel, &body),
            Verdict::Replace(new) => match serde_json::from_str::<Value>(&new) {
                Ok(mut new) => {
                    new.as_object_mut().map(|o| o.shift_remove("channel_id"));
                    Sent::Changed(new.to_string().into())
                }
                Err(_) => Sent::Keep,
            },
        }
    }

    /// Tells Phoenix the message went out, then takes it off the screen. Discord never sees it.
    fn swallow(&self, channel: &str, body: &Value) -> Sent {
        let id = now_snowflake();
        let me = self.host.hub.state.lock().unwrap().query("me", "");
        let answer = json!({
            "id": id, "channel_id": channel, "type": 0, "flags": 64, "content": body["content"], "nonce": body["nonce"], "author": me,
            "timestamp": timestamp(), "edited_timestamp": null, "tts": false, "mention_everyone": false, "pinned": false,
            "mentions": [], "mention_roles": [], "attachments": [], "embeds": [], "components": [],
        });
        let (host, channel) = (self.host.clone(), channel.to_owned());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            let guild = host.hub.state.lock().unwrap().query("channel", &channel)["guild_id"].clone();
            let mut gone = json!({ "id": id, "channel_id": channel });
            if !guild.is_null() {
                gone["guild_id"] = guild;
            }
            let _ = host.hub.emit("MESSAGE_DELETE", gone);
        });
        Sent::Swallowed(answer.to_string())
    }

    /// `;jisr` itself. It still works when the pages in Discord's settings don't.
    fn help(&self, channel: &str, args: &str, prefix: &str) {
        let (host, channel) = (self.host.clone(), channel.to_owned());
        let (verb, name) = args.split_once(' ').map_or((args, ""), |(verb, name)| (verb, name.trim()));
        let (verb, name, prefix) = (verb.to_owned(), name.to_lowercase(), prefix.to_owned());
        tokio::spawn(async move {
            let text = match verb.as_str() {
                "on" | "off" => {
                    let found = host.installed().into_values().find(|m| m.name.to_lowercase() == name || m.id == name);
                    match found {
                        Some(m) => match host.toggle(&m.id, verb == "on").await {
                            Ok(()) => format!("{} is {verb}.", m.name),
                            Err(err) => format!("{err:#}"),
                        },
                        None => format!("No plugin called {name}."),
                    }
                }
                "allow" | "deny" => match host.answer(&name, Some(verb == "allow")).await {
                    Ok(()) => format!("{name}: {verb}."),
                    Err(err) => format!("{err:#}"),
                },
                "pages" => match host.change(|c| (c.pages, c.pages_off_for) = (true, None)) {
                    Ok(()) => "The pages in Discord's settings are back the next time Jisr starts.".into(),
                    Err(err) => format!("{err:#}"),
                },
                _ => {
                    let mut lines: Vec<_> = host.commands().into_iter().map(|(n, d)| format!("`{prefix}{n}` {d}")).collect();
                    lines.push(format!("`{prefix}jisr on` or `off` <plugin>"));
                    for id in host.waiting() {
                        lines.push(format!("{id} wants to run outside code: `{prefix}jisr allow {id}` or `{prefix}jisr deny {id}`"));
                    }
                    lines.join("\n")
                }
            };
            // With many plugins on, the list is longer than one message can be
            let mut part = String::new();
            for line in text.lines() {
                if !part.is_empty() && part.chars().count() + line.chars().count() > 1800 {
                    let _ = host.hub.reply(&channel, &std::mem::take(&mut part));
                }
                part.push_str(line);
                part.push('\n');
            }
            let _ = host.hub.reply(&channel, part.trim_end());
        });
    }

    /// Passes a page of messages on, and remembers it. The deleted ones a plugin keeps go back in it.
    async fn history(&self, answer: Response<Body>, channel: &str, query: &str, whose: &Whose) -> Result<Response<Body>> {
        let (mut head, body) = answer.into_parts();
        let mut bytes = body.collect().await?.to_bytes();
        if head.status == StatusCode::OK && !head.headers.contains_key("content-encoding") {
            let whole = self.host.hub.of(whose, |state| {
                state.history(channel, &bytes);
                let saved = |from, to| self.host.saved(|all| all.between(state.me["id"].as_str().unwrap_or_default(), channel, from, to)).unwrap_or_default();
                state.with_gone(channel, query, &bytes, saved)
            });
            if let Some(whole) = whole {
                bytes = whole.into();
                head.headers.remove("content-length");
            }
            if whose.front {
                let (host, channel) = (self.host.clone(), channel.to_owned());
                tokio::spawn(async move { host.saw("messages-loaded", json!({ "channelId": channel })).await });
            }
        }
        Ok(Response::from_parts(head, Full::new(bytes).map_err(|never| match never {}).boxed_unsync()))
    }

    /// Passes on the profile of somebody who made or supports Jisr, with their badge.
    async fn with_badge(&self, answer: Response<Body>, badge: &makers::Badge) -> Result<Response<Body>> {
        let (mut head, body) = answer.into_parts();
        let mut bytes = body.collect().await?.to_bytes();
        if head.status == StatusCode::OK && !head.headers.contains_key("content-encoding") {
            let arabic = self.host.installed().get("arabic").is_some_and(|m| self.host.is_on(m));
            if let Some(new) = makers::with_badge(&bytes, badge, arabic) {
                bytes = new.into();
                head.headers.remove("content-length");
                head.headers.remove("etag");
            }
        }
        Ok(Response::from_parts(head, Full::new(bytes).map_err(|never| match never {}).boxed_unsync()))
    }

    async fn forward(&self, request: Request<Incoming>, name: &str) -> Result<Response<Body>> {
        let (head, body) = request.into_parts();
        self.pass_on(head, Outgoing::Stream(body), name).await
    }

    async fn pass_on(&self, head: hyper::http::request::Parts, body: Outgoing, name: &str) -> Result<Response<Body>> {
        let path = head.uri.path_and_query().map_or("/", |p| p.as_str());
        let (url, host) = address(name, path);
        let mut out = self.host.hub.http.request(head.method, url);
        for (header, value) in &head.headers {
            let hop = ["host", "connection", "proxy-connection", "keep-alive", "transfer-encoding", "te", "upgrade"];
            if !hop.contains(&header.as_str()) && !(matches!(body, Outgoing::Whole(_)) && header == "content-length") {
                out = out.header(header, value);
            }
        }
        if let Some(host) = host {
            out = out.header("host", host);
        }
        match body {
            Outgoing::Whole(bytes) => out = out.body(bytes),
            Outgoing::Nothing => {}
            Outgoing::Stream(body) => {
                if head.headers.contains_key("content-length") || head.headers.contains_key("transfer-encoding") {
                    out = out.body(reqwest::Body::wrap_stream(body.into_data_stream()));
                }
            }
        }
        let answer = out.send().await.map_err(|err| err.without_url())?;
        let mut response = Response::builder().status(answer.status());
        for (header, value) in answer.headers() {
            if !["connection", "transfer-encoding", "keep-alive", "alt-svc"].contains(&header.as_str()) {
                response = response.header(header, value);
            }
        }
        Ok(response.body(StreamBody::new(answer.bytes_stream().map_ok(Frame::data)).boxed_unsync())?)
    }
}

enum Outgoing {
    Nothing,
    Stream(Incoming),
    Whole(Bytes),
}

enum Sent {
    Keep,
    Changed(Bytes),
    Swallowed(String),
}

async fn read_head(io: &mut (impl AsyncRead + Unpin + ?Sized)) -> Result<String> {
    let mut head = Vec::with_capacity(512);
    // One byte at a time, so nothing after the head is lost; heads are short
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 << 10 {
            bail!("an endless HTTP head");
        }
        head.push(io.read_u8().await?);
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// Chromium starts its cipher list with a reserved value like 0x?A?A; Phoenix's own TLS doesn't.
async fn is_browser(socket: &TcpStream) -> Result<bool> {
    let mut hello = [0; 160];
    for _ in 0..200 {
        let n = socket.peek(&mut hello).await?;
        if n == 0 {
            bail!("closed before TLS");
        }
        let at = 44 + hello[43] as usize + 2;
        if n >= at + 2 && n > 43 {
            return Ok(hello[at] == hello[at + 1] && hello[at] & 0xf == 0xa);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_opens_up() {
        for host in ["discord.com", "gateway.discord.gg", "gateway-us-east1-b.discord.gg", "c-ams01.discord.media"] {
            assert!(opens_up(host), "{host}");
        }
        for host in ["cdn.discordapp.com", "remote-auth-gateway.discord.gg", "evildiscord.com", "discord.com.evil.net", "example.com"] {
            assert!(!opens_up(host), "{host}");
        }
    }
}
