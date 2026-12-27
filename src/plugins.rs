//! Runs plugins, each in its own QuickJS context, on one thread.
use crate::config::{write_atomic, Config, Paths};
use crate::gateway::Hub;
use anyhow::{anyhow, bail, Context as _, Result};
use rquickjs::{CatchResultExt, Context, Ctx, Function, Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const PRELUDE: &str = include_str!("prelude.js");
/// How long one hook may run before it is cut off, and how long Discord's traffic waits for all of them.
const HOOK_LIMIT: Duration = Duration::from_millis(250);
const LOAD_LIMIT: Duration = Duration::from_secs(2);
const WAIT_LIMIT: Duration = Duration::from_millis(600);
const MEMORY_LIMIT: usize = 192 << 20;

pub const PERMISSIONS: &[&str] = &["gateway", "messages", "requests", "rest", "fetch"];

#[derive(Clone, Serialize, Default, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    /// Everyone who wrote it, by name.
    pub author: String,
    pub authors: Vec<Person>,
    /// Whose work it follows, for a plugin written anew.
    pub based_on: Vec<Person>,
    /// Its code on GitHub.
    pub source: String,
    pub website: String,
    /// Where to look for a newer version of a plugin the user added.
    pub update: String,
    pub permissions: Vec<String>,
    pub default_on: bool,
    pub user: bool,
    #[serde(skip)]
    pub path: PathBuf,
    /// Why the file beside it was not read.
    #[serde(skip)]
    pub info_problem: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    /// Their Discord account, if they gave it.
    #[serde(default)]
    pub id: Option<String>,
}

/// `<plugin>.json`, beside `<plugin>.js`: who made it and where it lives. Everything in it is
/// optional. What a plugin may do stays in its code, where changing it is an update to agree to.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Info {
    name: String,
    description: String,
    authors: Vec<Person>,
    based_on: Vec<Person>,
    github: String,
    website: String,
}

impl Manifest {
    /// Takes over what `info`, the text of the file beside the plugin, says.
    pub fn with_info(mut self, info: &str) -> Self {
        let info: Info = match serde_json::from_str(info) {
            Ok(info) => info,
            Err(err) => {
                self.info_problem = Some(format!("{}.json: {err}", self.id));
                return self;
            }
        };
        let people = |list: Vec<Person>| -> Vec<Person> {
            let known = |p: Person| Person { id: p.id.filter(|id| is_id(id)), name: p.name.trim().to_owned() };
            list.into_iter().map(known).filter(|p| !p.name.is_empty()).take(12).collect()
        };
        for (field, new) in [(&mut self.name, info.name), (&mut self.description, info.description)] {
            if !new.trim().is_empty() {
                *field = new.trim().to_owned();
            }
        }
        for (field, new) in [(&mut self.source, info.github), (&mut self.website, info.website)] {
            if new.starts_with("https://") {
                *field = new;
            }
        }
        for (field, new) in [(&mut self.authors, people(info.authors)), (&mut self.based_on, people(info.based_on))] {
            if !new.is_empty() {
                *field = new;
            }
        }
        self.author = self.authors.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
        self
    }
}

/// `Name:id, Name` as people.
fn people(list: &str) -> Vec<Person> {
    let one = |entry: &str| {
        let entry = entry.trim();
        let id = entry.rsplit_once(':').map(|(name, id)| (name.trim(), id.trim())).filter(|(_, id)| is_id(id));
        let (name, id) = id.map_or((entry, None), |(name, id)| (name, Some(id.to_owned())));
        (!name.is_empty()).then(|| Person { name: name.to_owned(), id })
    };
    list.split(',').filter_map(one).take(12).collect()
}

pub fn is_id(text: &str) -> bool {
    (15..=20).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// Reads the `// @key value` lines at the top of a plugin.
pub fn manifest(id: &str, code: &str) -> Result<Manifest> {
    let mut m = Manifest { id: id.into(), name: id.into(), ..Manifest::default() };
    for line in code.lines().map(str::trim).take_while(|l| l.is_empty() || l.starts_with("//")) {
        let Some(rest) = line.trim_start_matches('/').trim_start().strip_prefix('@') else { continue };
        let (key, value) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let value = value.trim().to_owned();
        match key {
            "name" => m.name = value,
            "description" => m.description = value,
            "version" => m.version = value,
            "author" => {
                m.authors = people(&value);
                m.author = m.authors.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
            }
            "based-on" => m.based_on = people(&value),
            "source" | "github" => m.source = value,
            "website" if value.starts_with("https://") => m.website = value,
            "update" => m.update = value,
            "default" => m.default_on = value == "on",
            "permissions" => {
                m.permissions = value.split([' ', ',']).filter(|s| !s.is_empty()).map(str::to_owned).collect();
                if let Some(odd) = m.permissions.iter().find(|p| !PERMISSIONS.contains(&p.as_str())) {
                    bail!("unknown permission {odd}");
                }
            }
            _ => {}
        }
    }
    if m.version.is_empty() {
        bail!("no `// @version` line, so this is not a Jisr plugin");
    }
    Ok(m)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Newer than `old`, comparing dotted numbers.
pub fn newer(new: &str, old: &str) -> bool {
    let parts = |v: &str| v.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (mut a, mut b) = (parts(new), parts(old));
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b
}

#[derive(Deserialize, Default, Clone)]
struct Registration {
    settings: Value,
    events: Vec<String>,
    send: Vec<u8>,
    requests: Vec<String>,
    message: bool,
    edit: bool,
    commands: Vec<CommandInfo>,
    #[serde(default)]
    buttons: Vec<ButtonInfo>,
}

/// A button a plugin draws in Discord.
#[derive(Deserialize, Serialize, Clone, PartialEq)]
struct ButtonInfo {
    id: String,
    /// `account`, `servers` or `titlebar`.
    place: String,
    label: String,
    /// The name of one of Discord's icons, or an SVG.
    icon: Option<String>,
    active: bool,
    danger: bool,
    /// Whether an arrow beside it opens the plugin's settings.
    options: bool,
}

#[derive(Deserialize, Serialize, Default, Clone)]
struct CommandInfo {
    name: String,
    description: String,
}

/// What any running plugin listens to, so traffic nobody wants is never parsed.
#[derive(Default)]
struct Wants {
    events: HashSet<String>,
    send: HashSet<u8>,
    requests: Vec<String>,
    message: bool,
    edit: bool,
    commands: HashMap<String, String>,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Keep,
    Drop,
    Replace(String),
}

enum Msg {
    Hook { stage: &'static str, name: String, data: String, after: Option<String>, reply: Option<oneshot::Sender<Verdict>> },
    Done { plugin: String, run: u64, body: Value },
    Command { plugin: String, name: String, data: Value },
    Setting { plugin: String, key: String, value: Value },
    Press { plugin: String, button: String },
    /// Load, reload or unload these plugins to match the config.
    Sync(Vec<String>, oneshot::Sender<()>),
    Stop(mpsc::Sender<()>),
}

pub struct Host {
    pub paths: Paths,
    pub config: Mutex<Config>,
    pub hub: Hub,
    tx: mpsc::Sender<Msg>,
    wants: RwLock<Wants>,
    /// Details of running plugins, for the panel.
    running: Mutex<BTreeMap<String, Registration>>,
    errors: Mutex<HashMap<String, String>>,
    log: Mutex<VecDeque<Value>>,
    runs: AtomicU64,
    /// Told whenever a button looks different.
    pub changed: tokio::sync::Notify,
    /// Whether Discord runs with Jisr's pages, which then show what plugins say.
    pub pages: std::sync::atomic::AtomicBool,
    toasts: Mutex<Vec<Value>>,
    rt: tokio::runtime::Handle,
}

impl Host {
    pub fn start(paths: Paths, config: Config, hub: Hub) -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        let host = Arc::new(Self {
            paths,
            config: Mutex::new(config),
            hub,
            tx,
            wants: RwLock::default(),
            running: Mutex::default(),
            errors: Mutex::default(),
            log: Mutex::default(),
            runs: AtomicU64::new(1),
            changed: tokio::sync::Notify::new(),
            pages: Default::default(),
            toasts: Mutex::default(),
            rt: tokio::runtime::Handle::current(),
        });
        let theirs = host.clone();
        std::thread::Builder::new()
            .name("plugins".into())
            .stack_size(4 << 20)
            .spawn(move || Engine::new(theirs).run(rx))
            .expect("a thread for plugins");
        host
    }

    pub fn log(&self, plugin: &str, level: &str, text: &str) {
        eprintln!("[{plugin}] {level}: {text}");
        let mut log = self.log.lock().unwrap();
        if log.len() == 300 {
            log.pop_front();
        }
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        log.push_back(json!({ "at": at, "plugin": plugin, "level": level, "text": text.chars().take(2000).collect::<String>() }));
    }

    // ---- hooks ----

    pub fn wants_event(&self, name: &str) -> bool {
        self.wants.read().unwrap().events.contains(name)
    }

    pub fn wants_send(&self, op: u8) -> bool {
        self.wants.read().unwrap().send.contains(&op)
    }

    pub fn wants_message(&self, edit: bool) -> bool {
        let wants = self.wants.read().unwrap();
        if edit { wants.edit } else { wants.message }
    }

    /// The patterns a request matches, like `POST /channels/*/typing`.
    pub fn wants_request(&self, method: &str, path: &str) -> Vec<String> {
        let wants = self.wants.read().unwrap();
        wants.requests.iter().filter(|p| matches(p, method, path)).cloned().collect()
    }

    pub fn command(&self, name: &str) -> Option<String> {
        self.wants.read().unwrap().commands.get(name).cloned()
    }

    pub fn commands(&self) -> Vec<(String, String)> {
        let running = self.running.lock().unwrap();
        running.values().flat_map(|r| r.commands.iter().map(|c| (c.name.clone(), c.description.clone()))).collect()
    }

    /// Never holds Discord up for long: a slow plugin loses its say.
    pub async fn hook(&self, stage: &'static str, name: &str, data: String) -> Verdict {
        self.hook_after(stage, name, data, None).await
    }

    /// `after` is the plugin that made this itself: only the ones after it get a say, so nobody answers themselves.
    async fn hook_after(&self, stage: &'static str, name: &str, data: String, after: Option<String>) -> Verdict {
        let (reply, answer) = oneshot::channel();
        if self.tx.send(Msg::Hook { stage, name: name.into(), data, after, reply: Some(reply) }).is_err() {
            return Verdict::Keep;
        }
        match tokio::time::timeout(WAIT_LIMIT, answer).await {
            Ok(Ok(verdict)) => verdict,
            _ => {
                eprintln!("jisr: plugins took too long over {name}");
                Verdict::Keep
            }
        }
    }

    /// For events plugins can watch but not change.
    pub fn notify(&self, name: &str, data: String) {
        let _ = self.tx.send(Msg::Hook { stage: "event", name: name.into(), data, after: None, reply: None });
    }

    pub fn run_command(&self, plugin: String, name: &str, args: &str, channel: &str) {
        let data = json!({ "args": args, "channel": channel });
        let _ = self.tx.send(Msg::Command { plugin, name: name.into(), data });
    }

    pub fn running_count(&self) -> usize {
        self.running.lock().unwrap().len()
    }

    // ---- managing ----

    pub fn installed(&self) -> BTreeMap<String, Manifest> {
        let mut out = BTreeMap::new();
        for (dir, user) in [(&self.paths.bundled, false), (&self.paths.user_plugins, true)] {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|e| e != "js") {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|s| s.to_str()).filter(|s| valid_id(s)) else { continue };
                match std::fs::read_to_string(&path).map_err(Into::into).and_then(|code| manifest(id, &code)) {
                    Ok(m) => {
                        let m = match std::fs::read_to_string(path.with_extension("json")) {
                            Ok(info) => m.with_info(&info),
                            Err(_) => m,
                        };
                        out.insert(id.to_owned(), Manifest { user, path: path.clone(), ..m });
                    }
                    Err(err) => drop(self.errors.lock().unwrap().insert(id.to_owned(), format!("{err:#}"))),
                }
            }
        }
        out
    }

    pub fn is_on(&self, m: &Manifest) -> bool {
        // A plugin the user added waits for them to turn it on
        self.config.lock().unwrap().enabled.get(&m.id).copied().unwrap_or(m.default_on && !m.user)
    }

    pub async fn sync(&self, ids: Vec<String>) {
        let (done, wait) = oneshot::channel();
        if self.tx.send(Msg::Sync(ids, done)).is_ok() {
            let _ = wait.await;
        }
    }

    pub async fn sync_all(&self) {
        let mut ids: HashSet<String> = self.installed().into_keys().collect();
        ids.extend(self.running.lock().unwrap().keys().cloned());
        self.sync(ids.into_iter().collect()).await;
    }

    pub async fn toggle(&self, id: &str, on: bool) -> Result<()> {
        if !self.installed().contains_key(id) {
            bail!("no plugin called {id}");
        }
        self.change(|c| {
            c.enabled.insert(id.into(), on);
        })?;
        self.sync(vec![id.into()]).await;
        Ok(())
    }

    /// Puts a plugin's settings back to how it came.
    pub async fn reset(&self, id: &str) -> Result<()> {
        self.change(|c| {
            c.settings.remove(id);
        })?;
        self.sync(vec![id.into()]).await;
        Ok(())
    }

    /// Where the pictures of these accounts are. Discord is asked once a week at most for each.
    pub async fn faces(&self, ids: &[String]) -> Value {
        const WEEK: u64 = 7 * 86400;
        let file = self.paths.data.join("faces.json");
        let mut known = read_object(&file).unwrap_or_else(|_| json!({}));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut asked = false;
        for id in ids.iter().filter(|id| is_id(id)).take(24) {
            if known[id]["at"].as_u64().is_some_and(|at| now.saturating_sub(at) < WEEK) {
                continue;
            }
            let Ok(request) = self.hub.rest("GET", &format!("/users/{id}"), Value::Null) else { break };
            let Ok(answer) = request.await else { break };
            if answer["status"] == json!(429) {
                break;
            }
            let user: Value = answer["text"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
            // Someone who is gone keeps the plain picture, and isn't asked about again this week
            known[id] = json!({ "at": now, "avatar": user["avatar"], "name": user["global_name"].as_str().or(user["username"].as_str()) });
            asked = true;
        }
        if asked {
            let _ = write_atomic(&file, known.to_string().as_bytes());
        }
        ids.iter()
            .filter(|id| is_id(id))
            .map(|id| {
                let face = match known[id]["avatar"].as_str() {
                    Some(hash) if hash.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => {
                        format!("https://cdn.discordapp.com/avatars/{id}/{hash}.png?size=80")
                    }
                    _ => format!("https://cdn.discordapp.com/embed/avatars/{}.png", (id.parse::<u64>().unwrap_or(0) >> 22) % 6),
                };
                (id.clone(), json!({ "avatar": face, "name": known[id]["name"] }))
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    pub fn change(&self, edit: impl FnOnce(&mut Config)) -> Result<()> {
        let mut config = self.config.lock().unwrap();
        edit(&mut config);
        self.paths.save(&config)
    }

    pub fn set_setting(&self, plugin: &str, key: &str, value: Value) -> Result<()> {
        self.change(|c| {
            c.settings.entry(plugin.into()).or_default().insert(key.into(), value.clone());
        })?;
        let _ = self.tx.send(Msg::Setting { plugin: plugin.into(), key: key.into(), value });
        Ok(())
    }

    /// Says something inside Discord, at the bottom right. The desktop's own notifications are
    /// only for when Discord runs without the pages, which draw it.
    pub fn toast(&self, title: &str, text: &str) {
        if !self.pages.load(Ordering::Relaxed) {
            return toast(title, text);
        }
        let mut toasts = self.toasts.lock().unwrap();
        toasts.push(json!({ "title": title, "text": text }));
        let extra = toasts.len().saturating_sub(20);
        toasts.drain(..extra);
        drop(toasts);
        self.changed.notify_waiters();
    }

    /// Opens a page of a plugin's own inside Discord.
    pub fn page(&self, title: &str, parts: &Value) -> Result<()> {
        const PARTS: usize = 100;
        let clip = |v: &Value, most| v.as_str().map(|t| t.chars().take(most).collect::<String>());
        let parts: Vec<Value> = parts.as_array().into_iter().flatten().take(PARTS)
            .map(|p| json!({ "title": clip(&p["title"], 200), "text": clip(&p["text"], 4000).unwrap_or_default() })).collect();
        if !self.pages.load(Ordering::Relaxed) {
            bail!("Jisr's pages are off, so there is nothing to show this on");
        }
        self.toasts.lock().unwrap().push(json!({ "title": title.chars().take(100).collect::<String>(), "page": parts }));
        self.changed.notify_waiters();
        Ok(())
    }

    pub fn take_toasts(&self) -> Vec<Value> {
        std::mem::take(&mut *self.toasts.lock().unwrap())
    }

    pub fn press(&self, plugin: &str, button: &str) {
        let _ = self.tx.send(Msg::Press { plugin: plugin.into(), button: button.into() });
    }

    /// Every running plugin's buttons. The pages ask for this often, so it reads nothing from disk.
    pub fn buttons(&self) -> Value {
        let running = self.running.lock().unwrap();
        running.iter().flat_map(|(id, r)| r.buttons.iter().map(move |b| {
            let mut b = json!(b);
            b["plugin"] = json!(id);
            b
        })).collect()
    }

    /// Checks a plugin and puts it in the user's folder. It stays off until they turn it on.
    pub async fn install(&self, id: &str, code: &str, info: Option<&str>) -> Result<Manifest> {
        if !valid_id(id) {
            bail!("a plugin's file name can only have letters, numbers, - and _");
        }
        let m = manifest(id, code)?;
        let old = self.installed().remove(id);
        if let Some(info) = info {
            write_atomic(&self.paths.user_plugins.join(format!("{id}.json")), info.as_bytes())?;
        }
        write_atomic(&self.paths.user_plugins.join(format!("{id}.js")), code.as_bytes())?;
        // New code asking for more than was agreed to has to be agreed to again
        let more = old.as_ref().is_none_or(|old| !old.user || m.permissions.iter().any(|p| !old.permissions.contains(p)));
        if more {
            self.change(|c| {
            c.enabled.insert(id.into(), false);
        })?;
        }
        self.sync(vec![id.into()]).await;
        Ok(m)
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            bail!("no plugin called {id}");
        }
        std::fs::remove_file(self.paths.user_plugins.join(format!("{id}.js"))).context("only plugins you added can be removed")?;
        let _ = std::fs::remove_file(self.paths.user_plugins.join(format!("{id}.json")));
        self.change(|c| {
            c.enabled.remove(id);
        })?;
        self.sync(vec![id.into()]).await;
        Ok(())
    }

    pub fn overview(&self) -> Value {
        let installed = self.installed();
        let running = self.running.lock().unwrap().clone();
        let errors = self.errors.lock().unwrap().clone();
        let config = self.config.lock().unwrap().clone();
        let plugins: Vec<Value> = installed
            .values()
            .map(|m| {
                let mut v = json!(m);
                v["on"] = json!(config.enabled.get(&m.id).copied().unwrap_or(m.default_on && !m.user));
                v["running"] = json!(running.contains_key(&m.id));
                v["error"] = json!(errors.get(&m.id));
                if let Some(r) = running.get(&m.id) {
                    v["settings"] = r.settings.clone();
                    v["commands"] = json!(r.commands);
                    v["buttons"] = json!(r.buttons);
                    v["values"] = json!(config.settings.get(&m.id));
                }
                v
            })
            .collect();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "connected": self.hub.connected(),
            "stereo": config.stereo,
            "pages": config.pages && config.pages_off_for.is_none(),
            "auto_update": config.auto_update,
            "repo": config.repo,
            "prefix": config.prefix,
            "plugins": plugins,
            "log": *self.log.lock().unwrap(),
        })
    }

    pub fn stop(&self) {
        let (done, wait) = mpsc::channel();
        if self.tx.send(Msg::Stop(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }
}

fn matches(pattern: &str, method: &str, path: &str) -> bool {
    let Some((want, shape)) = pattern.split_once(' ') else { return false };
    let (mut a, mut b) = (shape.split('/'), path.split('/'));
    want == method
        && loop {
            match (a.next(), b.next()) {
                (None, None) => break true,
                (Some("*"), Some(_)) => {}
                (Some(x), Some(y)) if x == y => {}
                _ => break false,
            }
        }
}

struct Plugin {
    context: Context,
    run: u64,
    registration: Rc<Mutex<Registration>>,
}

struct Engine {
    host: Arc<Host>,
    runtime: Runtime,
    deadline: Arc<AtomicU64>,
    plugins: BTreeMap<String, Plugin>,
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

impl Engine {
    fn new(host: Arc<Host>) -> Self {
        let runtime = Runtime::new().expect("a JavaScript runtime");
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(1 << 20);
        let deadline = Arc::new(AtomicU64::new(u64::MAX));
        let theirs = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || now_ms() > theirs.load(Ordering::Relaxed))));
        Self { host, runtime, deadline, plugins: BTreeMap::new() }
    }

    fn run(mut self, rx: mpsc::Receiver<Msg>) {
        for msg in rx {
            match msg {
                Msg::Hook { stage, name, data, after, reply } => {
                    let verdict = self.hook(stage, &name, data, after.as_deref());
                    if let Some(reply) = reply {
                        let _ = reply.send(verdict);
                    }
                }
                Msg::Done { plugin, run, body } => {
                    // An answer to a plugin that was reloaded since is nobody's
                    if self.plugins.get(&plugin).is_some_and(|p| p.run == run) {
                        self.enter(&plugin, "done", "", &body.to_string(), HOOK_LIMIT);
                    }
                }
                Msg::Command { plugin, name, data } => drop(self.enter(&plugin, "command", &name, &data.to_string(), HOOK_LIMIT)),
                Msg::Setting { plugin, key, value } => drop(self.enter(&plugin, "setting", &key, &value.to_string(), HOOK_LIMIT)),
                Msg::Press { plugin, button } => drop(self.enter(&plugin, "press", &button, "", HOOK_LIMIT)),
                Msg::Sync(ids, done) => {
                    self.sync(ids);
                    let _ = done.send(());
                }
                Msg::Stop(done) => {
                    for id in self.plugins.keys().cloned().collect::<Vec<_>>() {
                        self.unload(&id);
                    }
                    let _ = done.send(());
                    return;
                }
            }
        }
    }

    fn hook(&mut self, stage: &'static str, name: &str, mut data: String, after: Option<&str>) -> Verdict {
        let mut changed = false;
        for id in self.plugins.keys().cloned().collect::<Vec<_>>() {
            let wanted = {
                let r = self.plugins[&id].registration.lock().unwrap();
                match stage {
                    "event" => r.events.iter().any(|e| e == name),
                    "send" => name.parse().is_ok_and(|op| r.send.contains(&op)),
                    "message" => r.message,
                    "edit" => r.edit,
                    "request" => r.requests.iter().any(|p| p == name),
                    _ => false,
                }
            };
            if !wanted || after.is_some_and(|sender| id.as_str() <= sender) {
                continue;
            }
            match self.enter(&id, stage, name, &data, HOOK_LIMIT).as_deref() {
                None => {}
                Some("false") => return Verdict::Drop,
                Some(new) => {
                    data = new.to_owned();
                    changed = true;
                }
            }
        }
        if changed { Verdict::Replace(data) } else { Verdict::Keep }
    }

    /// Runs one of the plugin's handlers, then whatever promises it left ready.
    fn enter(&mut self, id: &str, stage: &str, name: &str, data: &str, limit: Duration) -> Option<String> {
        let context = self.plugins.get(id)?.context.clone();
        self.deadline.store(now_ms() + limit.as_millis() as u64, Ordering::Relaxed);
        let out = context.with(|ctx| {
            let run = || -> rquickjs::Result<Option<String>> {
                ctx.globals().get::<_, Function>("__dispatch")?.call((stage, name, data))
            };
            run().catch(&ctx).map_err(|err| err.to_string())
        });
        self.jobs(&context);
        out.unwrap_or_else(|err| {
            self.host.log(id, "error", &err);
            None
        })
    }

    /// Runs promises that are ready. The deadline of the call that made them still applies.
    fn jobs(&self, context: &Context) {
        // A job that throws doesn't take the ones after it down, up to a point
        for _ in 0..50 {
            match context.with(|ctx| ctx.drain_jobs().map_err(|err| format!("{err:?}"))) {
                Ok(()) => break,
                Err(err) => eprintln!("jisr: a promise was cut off: {err}"),
            }
        }
        self.deadline.store(u64::MAX, Ordering::Relaxed);
    }

    fn sync(&mut self, ids: Vec<String>) {
        let installed = self.host.installed();
        for id in ids {
            self.unload(&id);
            self.host.errors.lock().unwrap().remove(&id);
            let Some(m) = installed.get(&id).filter(|m| self.host.is_on(m)) else { continue };
            if let Some(problem) = &m.info_problem {
                self.host.log(&id, "warn", problem);
            }
            if let Err(err) = self.load(m) {
                self.host.log(&id, "error", &format!("{err:#}"));
                self.host.errors.lock().unwrap().insert(id.clone(), format!("{err:#}"));
                self.plugins.remove(&id);
            }
        }
        self.publish();
    }

    fn load(&mut self, m: &Manifest) -> Result<()> {
        let code = std::fs::read_to_string(&m.path)?;
        let context = Context::full(&self.runtime)?;
        let run = self.host.runs.fetch_add(1, Ordering::Relaxed);
        let registration = Rc::new(Mutex::new(Registration::default()));
        let bridge = Bridge { host: self.host.clone(), manifest: m.clone(), run, registration: registration.clone() };
        self.deadline.store(now_ms() + LOAD_LIMIT.as_millis() as u64, Ordering::Relaxed);
        let result = context.with(|ctx| {
            let load = || -> rquickjs::Result<()> {
                let host = Function::new(ctx.clone(), move |ctx: Ctx, op: String, args: String| {
                    bridge.call(&op, &args).map_err(|err| rquickjs::Exception::throw_message(&ctx, &format!("{err:#}")))
                })?;
                ctx.globals().set("__host", host)?;
                ctx.eval::<(), _>(PRELUDE)?;
                ctx.eval::<(), _>(code)
            };
            load().catch(&ctx).map_err(|err| anyhow!("{err}"))
        });
        self.jobs(&context);
        result?;
        self.plugins.insert(m.id.clone(), Plugin { context, run, registration });
        self.publish();
        self.enter(&m.id, "start", "", "", LOAD_LIMIT);
        Ok(())
    }

    fn unload(&mut self, id: &str) {
        if self.plugins.contains_key(id) {
            self.enter(id, "stop", "", "", HOOK_LIMIT);
            self.plugins.remove(id);
            self.runtime.run_gc();
        }
    }

    fn publish(&self) {
        let mut wants = Wants::default();
        let mut running = BTreeMap::new();
        for (id, plugin) in &self.plugins {
            let r = plugin.registration.lock().unwrap().clone();
            wants.add(id, &r);
            running.insert(id.clone(), r);
        }
        *self.host.wants.write().unwrap() = wants;
        *self.host.running.lock().unwrap() = running;
        self.host.changed.notify_waiters();
    }
}

impl Wants {
    fn add(&mut self, id: &str, r: &Registration) {
        self.events.extend(r.events.iter().cloned());
        self.send.extend(&r.send);
        for pattern in &r.requests {
            if !self.requests.contains(pattern) {
                self.requests.push(pattern.clone());
            }
        }
        self.message |= r.message;
        self.edit |= r.edit;
        for c in &r.commands {
            self.commands.entry(c.name.clone()).or_insert_with(|| id.to_owned());
        }
    }
}

/// One plugin's way out of its sandbox.
struct Bridge {
    host: Arc<Host>,
    manifest: Manifest,
    run: u64,
    registration: Rc<Mutex<Registration>>,
}

impl Bridge {
    fn need(&self, permission: &str) -> Result<()> {
        if self.manifest.permissions.iter().any(|p| p == permission) {
            return Ok(());
        }
        bail!("this needs `// @permissions {permission}`")
    }

    fn call(&self, op: &str, args: &str) -> Result<Option<String>> {
        let args: Vec<Value> = serde_json::from_str(args)?;
        let id = &self.manifest.id;
        let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        let number = |i: usize| args.get(i).and_then(Value::as_f64).unwrap_or_default();
        let value = |i: usize| args.get(i).cloned().unwrap_or_default();
        let some = |v: Value| Ok(if v.is_null() { None } else { Some(v.to_string()) });
        match op {
            "log" => self.host.log(id, text(0), text(1)),
            "register" => {
                let r: Registration = serde_json::from_value(value(0))?;
                if !r.events.is_empty() || !r.send.is_empty() {
                    self.need("gateway")?;
                }
                if r.message || r.edit {
                    self.need("messages")?;
                }
                if !r.requests.is_empty() {
                    self.need("requests")?;
                }
                // Picked up at once when a running plugin adds a listener; `publish` rebuilds the lot
                self.host.wants.write().unwrap().add(id, &r);
                *self.registration.lock().unwrap() = r;
            }
            "buttons" => {
                let buttons: Vec<ButtonInfo> = serde_json::from_value(value(0))?;
                self.registration.lock().unwrap().buttons.clone_from(&buttons);
                let mut running = self.host.running.lock().unwrap();
                if let Some(r) = running.get_mut(id).filter(|r| r.buttons != buttons) {
                    r.buttons = buttons;
                    drop(running);
                    self.host.changed.notify_waiters();
                }
            }
            "setting" => {
                let config = self.host.config.lock().unwrap();
                return some(config.settings.get(id).and_then(|s| s.get(text(0))).cloned().unwrap_or_default());
            }
            "setSetting" => self.host.change(|c| {
                c.settings.entry(id.clone()).or_default().insert(text(0).into(), value(1));
            })?,
            "storageGet" => return some(self.storage()?.get(text(0)).cloned().unwrap_or_default()),
            "storageSet" => {
                let mut all = self.storage()?;
                all[text(0)] = value(1);
                write_atomic(&self.storage_file(), all.to_string().as_bytes())?;
            }
            "state" => {
                self.need("gateway")?;
                return some(self.host.hub.state.lock().unwrap().query(text(0), text(1)));
            }
            "emit" => {
                self.need("gateway")?;
                self.host.hub.emit(text(0), value(1))?;
            }
            "send" => {
                self.need("gateway")?;
                let (host, op, data, sender) = (self.host.clone(), number(0) as u8, value(1), id.clone());
                Hub::may_send(op)?;
                self.host.hub.connection()?;
                self.host.rt.spawn(async move {
                    let data = match host.hook_after("send", &op.to_string(), data.to_string(), Some(sender)).await {
                        Verdict::Keep => data,
                        Verdict::Drop => return,
                        Verdict::Replace(new) => serde_json::from_str(&new).unwrap_or(data),
                    };
                    let _ = host.hub.send(op, data);
                });
            }
            "reply" => self.host.hub.reply(text(0), text(1))?,
            "page" => self.host.page(text(0), &value(1))?,
            "toast" => self.host.toast(&self.manifest.name, text(0)),
            "timer" => {
                let ms = number(1).min(86_400_000.0) as u64;
                let id = value(0);
                self.later(async move {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    json!({ "id": id })
                });
            }
            "rest" => {
                self.need("rest")?;
                let (id, method, path, body) = (value(0), text(1).to_owned(), text(2).to_owned(), value(3));
                let request = self.host.hub.rest(&method, &path, body)?;
                self.answer(id, request);
            }
            "fetch" => {
                self.need("fetch")?;
                let request = self.host.hub.fetch(text(1), &value(2))?;
                self.answer(value(0), request);
            }
            _ => bail!("no such call: {op}"),
        }
        Ok(None)
    }

    fn answer(&self, id: Value, request: impl std::future::Future<Output = Result<Value>> + Send + 'static) {
        self.later(async move {
            match request.await {
                Ok(value) => json!({ "id": id, "ok": true, "value": value }),
                Err(err) => json!({ "id": id, "ok": false, "value": format!("{err:#}") }),
            }
        });
    }

    fn later(&self, work: impl std::future::Future<Output = Value> + Send + 'static) {
        let (tx, plugin, run) = (self.host.tx.clone(), self.manifest.id.clone(), self.run);
        self.host.rt.spawn(async move {
            let body = work.await;
            let _ = tx.send(Msg::Done { plugin, run, body });
        });
    }

    fn storage_file(&self) -> PathBuf {
        self.host.paths.storage.join(format!("{}.json", self.manifest.id))
    }

    fn storage(&self) -> Result<Value> {
        read_object(&self.storage_file())
    }
}

fn read_object(path: &Path) -> Result<Value> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(err) => Err(err.into()),
    }
}

pub fn toast(title: &str, text: &str) {
    let child = std::process::Command::new("notify-send")
        .args(["--app-name=Jisr", "--", title, text])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match child {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(_) => eprintln!("{title}: {text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("1.10.0", "1.9.9"));
        assert!(newer("v2", "1.9"));
        assert!(!newer("1.0", "1.0.0"));
    }

    #[test]
    fn patterns() {
        assert!(matches("POST /channels/*/typing", "POST", "/channels/12/typing"));
        assert!(!matches("POST /channels/*/typing", "GET", "/channels/12/typing"));
        assert!(!matches("POST /channels/*", "POST", "/channels/12/typing"));
    }

    #[test]
    fn manifests() {
        let m = manifest("x", "// @name X\n// @version 1.2\n// @permissions gateway, rest\ncode()").unwrap();
        assert_eq!((m.name.as_str(), m.permissions.len()), ("X", 2));
        assert!(manifest("x", "// @version 1\n// @permissions root").is_err());
        let m = manifest("x", "// @version 1\n// @author A b:343383572805058560, C\n// @based-on D:12").unwrap();
        assert_eq!((m.author.as_str(), m.authors[0].id.as_deref(), &m.authors[1].id), ("A b, C", Some("343383572805058560"), &None));
        assert_eq!(m.based_on[0].name, "D:12", "not an account");
        assert!(manifest("x", "alert(1)").is_err());
        assert!(!valid_id("../x"));
        let m = manifest("x", "// @name Old\n// @version 1").unwrap();
        let m = m.with_info(r#"{"name":"New","authors":[{"name":"A","id":"343383572805058560"},{"name":"B","id":"x"}],"github":"https://github.com/a/b","website":"javascript:1"}"#);
        assert_eq!((m.name.as_str(), m.author.as_str(), m.source.as_str(), m.website.as_str()), ("New", "A, B", "https://github.com/a/b", ""));
        assert_eq!(m.authors[1].id, None);
        let m = m.with_info("{oops");
        assert!(m.info_problem.is_some() && m.name == "New", "a broken file changes nothing");
    }
}
