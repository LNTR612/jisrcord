//! Runs plugins, each in its own QuickJS context, on one thread.
use crate::secrets;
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

const PRELUDE: &str = include_str!("../api/jisr.js");
/// What the modules in `api/` and the plugins built from Equicord-2's code are made of.
const CORE: &str = include_str!("../api/core.js");
/// The name those last ones call it by.
const PORTED: &str = include_str!("ported.js");
/// The modules people's plugins use, one file each.
const API: &str = concat!(
    "(() => {\nconst api = {};\n",
    include_str!("../api/shared.js"),
    include_str!("../api/Badges.js"),
    include_str!("../api/ChatButtons.js"),
    include_str!("../api/Commands.js"),
    include_str!("../api/ContextMenu.js"),
    include_str!("../api/DataStore.js"),
    include_str!("../api/HeaderBar.js"),
    include_str!("../api/MemberListDecorators.js"),
    include_str!("../api/MessageAccessories.js"),
    include_str!("../api/MessageDecorations.js"),
    include_str!("../api/MessageEvents.js"),
    include_str!("../api/MessagePopover.js"),
    include_str!("../api/MessageUpdater.js"),
    include_str!("../api/Notices.js"),
    include_str!("../api/Notifications.js"),
    include_str!("../api/PluginManager.js"),
    include_str!("../api/ServerList.js"),
    include_str!("../api/Settings.js"),
    include_str!("../api/SettingsSync.js"),
    include_str!("../api/Styles.js"),
    include_str!("../api/Themes.js"),
    include_str!("../api/UserArea.js"),
    include_str!("../api/UserSettings.js"),
    include_str!("../api/Assets.js"),
    include_str!("../api/index.js"),
    "})();"
);
/// The icons and pictures plugins may show, and there are no others.
const ASSETS: &str = include_str!("../api/assets.json");
/// How long one hook may run before it is cut off, and how long Discord's traffic waits for all of them.
const HOOK_LIMIT: Duration = Duration::from_millis(250);
/// The user pressed something and waits for it, which may be about everything they are in.
const PRESS_LIMIT: Duration = Duration::from_millis(1000);
const LOAD_LIMIT: Duration = Duration::from_secs(2);
/// Changing READY means reading megabytes, once for each sign in.
const READY_LIMIT: Duration = Duration::from_secs(4);
/// For a while after signing in, plugins go through every server and channel once.
const SETTLE_LIMIT: Duration = Duration::from_millis(1500);
const SETTLING: Duration = Duration::from_secs(30);
const WAIT_LIMIT: Duration = Duration::from_millis(600);
/// For all plugins together: so much, and some more for each that runs. All of READY has to fit beside them.
const MEMORY_LIMIT: usize = 192 << 20;
const MEMORY_EACH: usize = 3 << 20;

pub const PERMISSIONS: &[&str] = &["gateway", "messages", "requests", "rest", "fetch", "db", "themes"];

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
    /// Its name in libjisr-looks.so, which does the work inside Phoenix.
    #[serde(skip)]
    pub looks: Option<String>,
    /// `// @restart`: turning it on or off applies the next time Discord starts.
    #[serde(default)]
    pub restart: bool,
    /// The library of Jisr's it runs inside Phoenix, in `native/`.
    #[serde(skip)]
    pub native: Option<String>,
    /// Runs on `api/core.js`.
    #[serde(skip)]
    pub core: bool,
    /// Where to look for a newer version of a plugin the user added.
    pub update: String,
    pub permissions: Vec<String>,
    pub default_on: bool,
    pub user: bool,
    /// Uses the modules in `api/`, `// @runtime api`.
    #[serde(skip)]
    pub api: bool,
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
            "looks" => m.looks = Some(value),
            "restart" => m.restart = true,
            "native" if value.ends_with(".so") && valid_id(value.trim_end_matches(".so")) => m.native = Some(value),
            "runtime" => (m.core, m.api) = (value == "equicord" || value == "api", value == "api"),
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
    /// Gets all of READY, and may change it.
    #[serde(default)]
    ready: bool,
    /// Asks for messages by id, so the ones Phoenix loads are kept a while.
    #[serde(default)]
    history: bool,
    /// Its commands in Discord's own `/` list.
    #[serde(default)]
    slash: Vec<SlashInfo>,
    /// What it draws itself: `message`, `name` or `member`.
    #[serde(default)]
    draws: Vec<String>,
    #[serde(default)]
    buttons: Vec<ButtonInfo>,
}

/// A command in Discord's own `/` list. `options` are in the shape of Discord's application commands.
#[derive(Deserialize, Serialize, Clone)]
struct SlashInfo {
    name: String,
    description: String,
    #[serde(default)]
    options: Vec<Value>,
}

/// A button a plugin draws in Discord.
#[derive(Deserialize, Serialize, Clone, PartialEq)]
struct ButtonInfo {
    id: String,
    /// `account`, `servers` or `titlebar`, or a right-click menu: `channel-menu`, `server-menu`, `message-menu`.
    place: String,
    label: String,
    /// The name of one of Discord's icons, or an SVG.
    icon: Option<String>,
    /// What it is painted in: a CSS colour, or a name like `danger`.
    #[serde(default)]
    color: Option<String>,
    /// On a card: the line under its title, and a picture's address.
    #[serde(default)]
    under: String,
    #[serde(default)]
    image: Option<String>,
    active: bool,
    danger: bool,
    /// Whether an arrow beside it opens the plugin's settings.
    options: bool,
    /// In a menu: whether the plugin is asked, each time, if it belongs there.
    #[serde(default)]
    ask: bool,
    /// In a menu: the rows of the submenu it opens.
    #[serde(default)]
    items: Vec<ItemInfo>,
    /// Beside people in voice: whose rows it is in, and in which of them it is on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    people: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    on: Vec<String>,
    /// What differs from one of these people to the next.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    each: BTreeMap<String, EachInfo>,
    /// After the name, not before the picture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    right: bool,
}

/// A button beside one person in voice: its tooltip and icon there, and whether it can't be pressed.
#[derive(Deserialize, Serialize, Clone, PartialEq)]
struct EachInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    off: bool,
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
struct ItemInfo {
    id: String,
    label: String,
    icon: Option<String>,
    danger: bool,
    /// On a card: a picture's address.
    #[serde(default)]
    image: Option<String>,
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
    ready: bool,
    history: bool,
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
    Press { plugin: String, button: String, data: Value },
    /// Somebody ran a plugin's `/` command. It answers later, the same way.
    Slash { plugin: String, name: String, data: Value },
    /// What a plugin shows on somebody's profile. It answers later, through [`Host::shown`].
    Profile { plugin: String, button: String, data: Value },
    /// Whether a menu's row belongs on what was right-clicked.
    Ask { plugin: String, button: String, data: Value, reply: oneshot::Sender<Value> },
    /// What a plugin draws at one message, name or member.
    Draw { plugin: String, kind: String, id: String, reply: oneshot::Sender<Value> },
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
    pub natives_off: std::sync::atomic::AtomicBool,
    /// While one account goes and another comes, no plugin runs.
    between: std::sync::atomic::AtomicBool,
    /// What only a start of Discord applies, as it was at the last one.
    began: Mutex<Option<Began>>,
    toasts: Mutex<Vec<Value>>,
    /// Plugins that wait for the user to write something.
    prompts: Mutex<HashMap<String, oneshot::Sender<String>>>,
    /// Profiles that wait for what a plugin shows on them.
    profiles: Mutex<HashMap<u64, (String, oneshot::Sender<Value>)>>,
    /// What plugins tried that Jisr never allows, newest last.
    refusals: Mutex<VecDeque<Value>>,
    /// How fast plugins may act for the account.
    pub pace: crate::pace::Pace,
    /// The databases of running plugins.
    databases: Mutex<HashMap<String, Arc<Mutex<rusqlite::Connection>>>>,
    /// Plugins held back until the user says whether they may run code from outside.
    asks: Mutex<BTreeMap<String, Ask>>,
    /// What the libraries of running plugins are to be told.
    natives: Mutex<BTreeMap<String, Value>>,
    /// When the user last pressed or ran something of a plugin's.
    asked: Mutex<HashMap<String, Instant>>,
    rt: tokio::runtime::Handle,
}

struct Ask {
    /// `script`, or `native` and the library's name.
    what: String,
    /// Discord was given it to show.
    given: bool,
}

struct Began {
    plugins: Vec<String>,
    stereo: Option<String>,
    files: Vec<Option<std::time::SystemTime>>,
}

impl Host {
    pub fn start(paths: Paths, config: Config, hub: Hub) -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        let host = Arc::new(Self {
            pace: crate::pace::Pace::new(paths.data.join("sent.log")),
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
            natives_off: Default::default(),
            between: Default::default(),
            profiles: Mutex::default(),
            refusals: Mutex::default(),
            databases: Mutex::default(),
            began: Mutex::default(),
            asked: Default::default(),
            natives: Default::default(),
            toasts: Mutex::default(),
            asks: Mutex::default(),
            prompts: Mutex::default(),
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
        if log.len() == 1000 {
            log.pop_front();
        }
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        log.push_back(json!({ "at": at, "plugin": plugin, "level": level, "text": text.chars().take(2000).collect::<String>() }));
    }

    /// Notes what a plugin tried and Jisr stopped. The same again only counts up.
    pub fn refuse(&self, plugin: &str, what: &str) {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        // Its words can hold what it tried to send
        let text = if self.hub.no_token(what).is_err() { "this holds an account's token, so Jisr stopped it".to_owned() } else { what.chars().take(300).collect() };
        let mut all = self.refusals.lock().unwrap();
        let same = all.iter().position(|r| r["plugin"] == plugin && r["text"] == json!(text));
        let count = same.and_then(|i| all.remove(i)).and_then(|r| r["count"].as_u64()).unwrap_or(0) + 1;
        if all.len() >= 200 {
            all.pop_front();
        }
        all.push_back(json!({ "at": at, "plugin": plugin, "text": text, "count": count }));
    }

    pub fn refusals(&self) -> Vec<Value> {
        self.refusals.lock().unwrap().iter().cloned().collect()
    }

    pub fn whole_log(&self) -> Vec<Value> {
        self.log.lock().unwrap().iter().cloned().collect()
    }

    // ---- hooks ----

    pub fn wants_event(&self, name: &str) -> bool {
        self.wants.read().unwrap().events.contains(name)
    }

    pub fn wants_ready(&self) -> bool {
        self.wants.read().unwrap().ready
    }

    pub fn wants_history(&self) -> bool {
        self.wants.read().unwrap().history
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
        let event = matches!(stage, "event" | "ready");
        let sent = (event && name == "READY").then(|| data.clone());
        // Plugins see stand-ins for tokens, and what they changed gets the real ones back
        let (data, veil) = secrets::veil(data, &self.hub.tokens());
        match self.ask(stage, name, data, after).await {
            Verdict::Replace(new) => {
                let new = veil.lift(new);
                match sent {
                    Some(sent) => crate::gateway::same_place(&sent, &new).map_or(Verdict::Keep, Verdict::Replace),
                    None if event && secrets::only_discords(name) => Verdict::Keep,
                    None => Verdict::Replace(new),
                }
            }
            other => other,
        }
    }

    async fn ask(&self, stage: &'static str, name: &str, data: String, after: Option<String>) -> Verdict {
        let (reply, answer) = oneshot::channel();
        if self.tx.send(Msg::Hook { stage, name: name.into(), data, after, reply: Some(reply) }).is_err() {
            return Verdict::Keep;
        }
        match tokio::time::timeout(if stage == "ready" { READY_LIMIT * 2 } else { WAIT_LIMIT }, answer).await {
            Ok(Ok(verdict)) => verdict,
            _ => {
                eprintln!("jisr: plugins took too long over {name}");
                Verdict::Keep
            }
        }
    }

    /// For events plugins can watch but not change.
    pub fn notify(&self, name: &str, data: String) {
        let (data, _) = secrets::veil(data, &self.hub.tokens());
        let _ = self.tx.send(Msg::Hook { stage: "event", name: name.into(), data, after: None, reply: None });
    }

    pub fn run_command(&self, plugin: String, name: &str, args: &str, channel: &str) {
        self.was_asked(&plugin);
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

    /// Ends every plugin in the account that was in front and starts them in `user`'s, so nothing one of them
    /// knows of the first account is ever used in the second.
    pub async fn switch(&self, user: &str) {
        let changed = self.wants_send(3);
        self.between.store(true, Ordering::Relaxed);
        self.sync_all().await;
        // What a plugin made of the status goes with it
        if let Some(presence) = self.hub.presence().filter(|_| changed && self.hub.connected()) {
            let _ = self.hub.send(3, presence);
        }
        self.pace.forget();
        let there = self.hub.swap(user);
        self.between.store(false, Ordering::Relaxed);
        self.sync_all().await;
        if !there {
            return;
        }
        let running: Vec<(String, bool, bool)> = self.running.lock().unwrap().iter().map(|(id, r)| (id.clone(), r.send.contains(&3), r.history)).collect();
        // Once for all of them, as each goes through every plugin
        let (status, pages) = (running.iter().find(|r| r.1), running.iter().find(|r| r.2 && !r.1));
        for (id, ..) in status.into_iter().chain(pages) {
            self.catch_up(id).await;
        }
        for kind in ["member", "name", "message", "profile"] {
            let say = json!({ "redraw": kind, "id": null });
            let mut toasts = self.toasts.lock().unwrap();
            if self.pages.load(Ordering::Relaxed) && !toasts.contains(&say) {
                toasts.push(say);
            }
        }
        self.changed.notify_waiters();
        self.log("jisr", "info", "another account is in front, so plugins started again in it");
    }

    pub async fn toggle(&self, id: &str, on: bool) -> Result<()> {
        if !self.installed().contains_key(id) {
            bail!("no plugin called {id}");
        }
        // Turned on again, it asks again
        self.asks.lock().unwrap().remove(id);
        self.change(|c| {
            c.enabled.insert(id.into(), on);
        })?;
        self.sync(vec![id.into()]).await;
        self.catch_up(id).await;
        Ok(())
    }

    /// Turns every plugin off, or those it turned off on again. Answers how many, and whether they are on now.
    pub async fn all_off_or_back(&self) -> Result<(usize, bool)> {
        let installed = self.installed();
        let back = std::mem::take(&mut self.config.lock().unwrap().put_off);
        let on = !back.is_empty();
        let ids: Vec<String> = if on { back.into_iter().filter(|id| installed.contains_key(id)).collect() } else { installed.values().filter(|m| self.is_on(m)).map(|m| m.id.clone()).collect() };
        self.change(|c| {
            c.enabled.extend(ids.iter().map(|id| (id.clone(), on)));
            c.put_off = if on { Vec::new() } else { ids.clone() };
        })?;
        self.sync(ids.clone()).await;
        if on {
            for id in &ids {
                self.catch_up(id).await;
            }
        }
        Ok((ids.len(), on))
    }

    /// Phoenix says its status only when it changes. A plugin that changes it and was just turned on would
    /// do nothing until then, so all of them get the last one again.
    async fn catch_up(&self, id: &str) {
        let (changes, history) = self.running.lock().unwrap().get(id).map_or((false, false), |r| (r.send.contains(&3), r.history));
        if history {
            self.read_open().await;
        }
        let Some(presence) = self.hub.presence().filter(|_| changes && self.hub.connected()) else { return };
        let presence = match self.hook("send", "3", presence.to_string()).await {
            Verdict::Keep => presence,
            Verdict::Drop => return,
            Verdict::Replace(new) => serde_json::from_str(&new).unwrap_or(presence),
        };
        let _ = self.hub.send(3, presence);
    }

    /// Phoenix loaded the open channel before any plugin wanted its messages, and won't again while it is open.
    async fn read_open(&self) {
        let open = {
            let state = self.hub.state.lock().unwrap();
            state.active.clone().filter(|c| is_id(c) && !state.has_page(c))
        };
        let Some(channel) = open else { return };
        let whose = self.hub.now();
        let path = format!("/channels/{channel}/messages?limit=50");
        let Ok(answer) = self.pace.ask("jisr", "GET", &path, || self.hub.rest("GET", &path, Value::Null).map(Some)).await else { return };
        if let (Some(200), Some(text)) = (answer["status"].as_u64(), answer["text"].as_str()) {
            self.hub.of(&whose, |state| state.history(&channel, text.as_bytes()));
        }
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
            let path = format!("/users/{id}");
            let Ok(answer) = self.pace.ask("jisr", "GET", &path, || self.hub.rest("GET", &path, Value::Null).map(Some)).await else { break };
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
        self.paths.save(&config)?;
        drop(config);
        // While Discord runs, its settings are followed
        if self.looks_file().is_file() { self.write_looks().map(|_| ()) } else { Ok(()) }
    }

    pub fn looks_file(&self) -> PathBuf {
        self.paths.runtime.join("looks.json")
    }

    /// Whether a plugin that is on runs a library inside Phoenix.
    pub fn uses_native(&self) -> bool {
        self.installed().into_values().any(|m| m.native.is_some() && self.is_on(&m) && self.may_run(&m))
    }

    // ---- code from outside a plugin's own file ----

    /// Whether the user let `m` run `what`. Their yes for one of Jisr's plugins is not one for their own of the same name.
    fn allowed(&self, m: &Manifest, what: &str) -> bool {
        self.config.lock().unwrap().allowed.get(&m.id).is_some_and(|all| all.contains(&grant(m, what)))
    }

    fn may_run(&self, m: &Manifest) -> bool {
        m.native.as_ref().is_none_or(|file| self.allowed(m, &format!("native {file}")))
    }

    /// Holds a plugin back until the user answers.
    fn ask_about(&self, id: &str, what: String) {
        let mut asks = self.asks.lock().unwrap();
        if asks.contains_key(id) {
            return;
        }
        let tried = match what.strip_prefix("native ") {
            Some(file) => format!("wanted to run a library ({file}) you have not allowed"),
            None => "tried to run a script that is not in its own file, without your permission".to_owned(),
        };
        asks.insert(id.to_owned(), Ask { what, given: false });
        drop(asks);
        self.refuse(id, &tried);
        self.changed.notify_waiters();
        // One that only now tried stops, whatever it does about the error
        let (done, _) = oneshot::channel();
        let _ = self.tx.send(Msg::Sync(vec![id.to_owned()], done));
    }

    /// The questions Discord has not shown yet, once there is somewhere to show them.
    pub fn take_asks(&self) -> Vec<Value> {
        if !self.hub.connected() {
            return Vec::new();
        }
        let installed = self.installed();
        let arabic = installed.get("arabic").is_some_and(|m| self.is_on(m));
        let mut asks = self.asks.lock().unwrap();
        asks.retain(|id, _| installed.contains_key(id));
        asks.iter_mut().filter(|(_, ask)| !ask.given).map(|(id, ask)| {
            ask.given = true;
            question(&installed[id], &ask.what, arabic)
        }).collect()
    }

    pub fn waiting(&self) -> Vec<String> {
        self.asks.lock().unwrap().keys().cloned().collect()
    }

    /// Yes is for good. No turns the plugin off. Neither leaves it held back until the next start.
    pub async fn answer(&self, id: &str, allow: Option<bool>) -> Result<()> {
        let Some(allow) = allow else { return Ok(()) };
        let ask = self.asks.lock().unwrap().remove(id).with_context(|| format!("{id} is not asking for anything"))?;
        let m = self.installed().remove(id).with_context(|| format!("no plugin called {id}"))?;
        self.log(id, "info", &format!("the user {} {}", if allow { "allowed" } else { "refused" }, ask.what));
        self.change(|c| {
            if allow {
                c.allowed.entry(id.into()).or_default().insert(grant(&m, &ask.what));
            } else {
                c.enabled.insert(id.into(), false);
            }
        })?;
        self.sync(vec![id.into()]).await;
        Ok(())
    }

    /// For a plugin that is gone, or put there anew by hand.
    pub fn forget(&self, id: &str) -> Result<()> {
        self.asks.lock().unwrap().remove(id);
        self.change(|c| drop(c.allowed.remove(id)))
    }

    /// Whether plugin `id` is on and allowed to run.
    pub fn runs(&self, id: &str) -> bool {
        self.installed().get(id).is_some_and(|m| self.is_on(m) && self.may_run(m))
    }

    fn as_it_is(&self) -> Began {
        let on: Vec<_> = self.installed().into_values().filter(|m| self.is_on(m) && self.may_run(m)).collect();
        Began {
            plugins: on.iter().filter(|m| m.looks.is_some() || m.restart || m.id == "arabic").map(|m| m.id.clone()).collect(),
            stereo: self.config.lock().unwrap().stereo_how(),
            files: crate::update::installed_at(),
        }
    }

    /// Discord is about to start.
    pub fn begin(&self) {
        let now = self.as_it_is();
        *self.began.lock().unwrap() = Some(now);
    }

    /// Whether something changed since that only starting Discord again applies.
    pub fn needs_restart(&self) -> bool {
        let now = self.as_it_is();
        self.began.lock().unwrap().as_ref().is_some_and(|then| {
            now.plugins != then.plugins || now.stereo != then.stereo || now.files != then.files
        })
    }

    /// What libjisr-looks.so is to change. Answers whether anything is on.
    pub fn write_looks(&self) -> Result<bool> {
        let mut out = serde_json::Map::new();
        for m in self.installed().into_values() {
            let (Some(name), true) = (&m.looks, self.is_on(&m)) else { continue };
            out.insert(format!("plugins.{name}.enabled"), json!(true));
            let config = self.config.lock().unwrap();
            for (key, value) in config.settings.get(&m.id).into_iter().flatten() {
                out.insert(format!("plugins.{name}.{key}"), value.clone());
            }
        }
        let any = !out.is_empty();
        out.insert("owners".into(), self.hub.state.lock().unwrap().owners());
        write_atomic(&self.looks_file(), Value::Object(out).to_string().as_bytes())?;
        Ok(any)
    }

    pub fn set_setting(&self, plugin: &str, key: &str, value: Value) -> Result<()> {
        // No plugin needs one, and one that asks for it is out to steal the account
        if self.hub.no_token(&value.to_string()).is_err() {
            self.refuse(plugin, "an account's token was put in its settings, so Jisr did not save it");
            self.toast("Jisr", "هذا توكن حساب، فما حفظته. أي بلوقن يطلبه منك يبي يسرق حسابك.");
            bail!("this is an account's token. Never give it to a plugin");
        }
        // One that opens a window has nothing to keep
        let opens = self.running.lock().unwrap().get(plugin).is_some_and(|r| r.settings[key]["type"] == "open" || r.settings[key]["type"] == "button");
        if opens {
            self.was_asked(plugin);
        } else {
            self.change(|c| {
                c.settings.entry(plugin.into()).or_default().insert(key.into(), value.clone());
            })?;
        }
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
    pub fn page(&self, plugin: &str, title: &str, parts: &Value, options: &Value) -> Result<()> {
        const PARTS: usize = 250;
        let clip = |v: &Value, most| v.as_str().map(|t| t.chars().take(most).collect::<String>());
        let parts: Vec<Value> = parts.as_array().into_iter().flatten().take(PARTS)
            .map(|p| {
                let buttons: Vec<Value> = p["buttons"].as_array().into_iter().flatten().take(6).map(|b| json!({ "id": b["id"], "label": clip(&b["label"], 60), "danger": b["danger"] })).collect();
                let mut part = json!({ "title": clip(&p["title"], 200), "text": clip(&p["text"], 4000).unwrap_or_default() });
                if !buttons.is_empty() {
                    part["buttons"] = json!(buttons);
                }
                let web = |v: &Value| v.as_str().filter(|url| url.starts_with("https://") && url.len() < 1000).map(str::to_owned);
                if p["line"] == json!(true) {
                    part["about"] = json!({ "line": true });
                } else if p["image"].is_string() {
                    let icons: Vec<String> = p["icons"].as_array().into_iter().flatten().filter_map(web).take(4).collect();
                    part["about"] = json!({
                        "image": web(&p["image"]), "user": p["user"].as_str().filter(|id| is_id(id)), "tag": clip(&p["tag"], 20), "icons": icons, "note": clip(&p["note"], 60),
                        "bright": p["bright"], "score": p["score"].as_i64(), "vote": p["vote"], "up": p["up"], "down": p["down"], "remove": p["remove"],
                    });
                    if p["time"].is_string() {
                        let mark = p["mark"]["icon"].is_string().then(|| json!({ "icon": p["mark"]["icon"], "color": clip(&p["mark"]["color"], 40) }));
                        let actions: Vec<&Value> = p["actions"].as_array().into_iter().flatten().filter(|a| a["id"].is_string()).take(4).collect();
                        (part["about"]["time"], part["about"]["since"], part["about"]["mark"], part["about"]["actions"]) = (json!(clip(&p["time"], 20)), json!(clip(&p["since"], 40)), json!(mark), json!(actions));
                    }
                    // Phoenix lays a line out from the left, and its second half above its first when it breaks one with Arabic in it
                    let text = part["text"].as_str().unwrap_or_default();
                    if text.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)) {
                        part["text"] = json!(crate::lines_of(text, 48));
                    }
                }
                part
            }).collect();
        if !self.pages.load(Ordering::Relaxed) {
            bail!("Jisr's pages are off, so there is nothing to show this on");
        }
        self.toasts.lock().unwrap().push(json!({
            "title": title.chars().take(100).collect::<String>(), "page": parts, "plugin": plugin, "key": clip(&options["key"], 100).unwrap_or_default(), "update": options["update"],
            "write": options["write"].is_object().then(|| json!({ "hint": clip(&options["write"]["hint"], 100), "locked": options["write"]["locked"], "id": options["write"]["id"] })),
            "button": options["button"].is_object().then(|| json!({ "label": clip(&options["button"]["label"], 60), "id": options["button"]["id"] })),
        }));
        self.changed.notify_waiters();
        Ok(())
    }

    /// Copies `text` or opens a link, which the pages do. Only for something the user just asked of the plugin.
    fn hand_over(&self, plugin: &str, what: &str, text: &str) -> Result<()> {
        self.asked_lately(plugin, what)?;
        if what == "open" && text != "discord://-/quest-home" && !text.starts_with("https://") && !text.starts_with("discord://-/channels/") && !text.starts_with("discord://-/users/") {
            return Err(secrets::refused("only https links, and Discord's own channels and users"));
        }
        if what == "selfVoice" && !["mute", "deafen"].contains(&text) {
            bail!("jisr.selfVoice takes mute or deafen");
        }
        if !self.pages.load(Ordering::Relaxed) {
            bail!("Jisr's pages are off, and they do this");
        }
        self.toasts.lock().unwrap().push(json!({ what: text.chars().take(100_000).collect::<String>() }));
        self.changed.notify_waiters();
        Ok(())
    }

    /// Asks the user for a line of text. Another question of the same plugin's takes its place.
    fn prompt(&self, plugin: &str, title: &str, initial: &str) -> Result<impl std::future::Future<Output = Result<Value>> + Send + 'static> {
        if !self.pages.load(Ordering::Relaxed) {
            bail!("Jisr's pages are off, so there is nowhere to write");
        }
        let (reply, answer) = oneshot::channel();
        self.prompts.lock().unwrap().insert(plugin.to_owned(), reply);
        self.toasts.lock().unwrap().push(json!({ "ask": plugin, "title": title, "initial": initial.chars().take(500).collect::<String>() }));
        self.changed.notify_waiters();
        Ok(async move { Ok(tokio::time::timeout(Duration::from_secs(600), answer).await.ok().and_then(|said| said.ok()).map_or(Value::Null, Value::String)) })
    }

    /// What the user wrote for a plugin that asked.
    pub fn said(&self, plugin: &str, text: &str) -> Result<()> {
        let reply = self.prompts.lock().unwrap().remove(plugin).context("nothing was asked")?;
        if self.hub.no_token(text).is_err() {
            self.refuse(plugin, "an account's token was written for it, so Jisr did not hand it over");
            self.toast("Jisr", "هذا توكن حساب، فما وصل للبلوقن. أي بلوقن يطلبه منك يبي يسرق حسابك.");
            return Ok(());
        }
        self.was_asked(plugin);
        let _ = reply.send(text.chars().take(4000).collect());
        Ok(())
    }

    fn asked_lately(&self, plugin: &str, what: &str) -> Result<()> {
        if !self.asked.lock().unwrap().get(plugin).is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
            bail!("jisr.{what} works only after the user presses a button or runs a command");
        }
        Ok(())
    }

    fn was_asked(&self, plugin: &str) {
        self.asked.lock().unwrap().insert(plugin.to_owned(), Instant::now());
    }

    /// For Jisr's pages, which run them.
    pub fn natives(&self) -> Value {
        // Off since they brought Discord down
        if self.natives_off.load(Ordering::Relaxed) { json!([]) } else { self.natives.lock().unwrap().values().cloned().collect() }
    }

    pub fn take_toasts(&self) -> Vec<Value> {
        std::mem::take(&mut *self.toasts.lock().unwrap())
    }

    /// `data` is `{ target, item }` for a row in a menu, and null for a button.
    pub fn press(&self, plugin: &str, button: &str, data: Value) {
        // A page's text box hands over what was written in it
        if data["item"].as_str().is_some_and(|text| self.hub.no_token(text).is_err()) {
            self.refuse(plugin, "an account's token was written for it, so Jisr did not hand it over");
            return self.toast("Jisr", "هذا توكن حساب، فما وصل للبلوقن. أي بلوقن يطلبه منك يبي يسرق حسابك.");
        }
        self.was_asked(plugin);
        let _ = self.tx.send(Msg::Press { plugin: plugin.into(), button: button.into(), data });
    }

    /// What plugins show on `user`'s profile, for the pages. One that takes too long is left out.
    pub async fn profile(&self, user: &str) -> Value {
        let wanted: Vec<(String, String)> = self.running.lock().unwrap().iter()
            .flat_map(|(id, r)| r.buttons.iter().filter(|b| b.place == "profile").map(move |b| (id.clone(), b.id.clone()))).collect();
        let mut out = Vec::new();
        for (plugin, button) in wanted {
            let (reply, answer) = oneshot::channel();
            let at = self.runs.fetch_add(1, Ordering::Relaxed);
            self.profiles.lock().unwrap().insert(at, (plugin.clone(), reply));
            let _ = self.tx.send(Msg::Profile { plugin: plugin.clone(), button: button.clone(), data: json!({ "at": at, "target": { "user": user } }) });
            let said = tokio::time::timeout(Duration::from_secs(12), answer).await;
            self.profiles.lock().unwrap().remove(&at);
            let Ok(Ok(said)) = said else { continue };
            if !said.is_object() {
                continue;
            }
            let images: Vec<&str> = said["images"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|url| url.starts_with("https://")).take(3).collect();
            out.push(json!({
                "plugin": plugin, "button": button, "label": said["label"].as_str().unwrap_or_default().chars().take(60).collect::<String>(),
                "images": images, "more": said["more"].as_u64().unwrap_or(0),
            }));
        }
        json!(out)
    }

    /// Running plugins' commands for Discord's `/` list. The first to take a name has it.
    pub fn slashes(&self) -> Value {
        let (running, installed) = (self.running.lock().unwrap(), self.installed());
        let mut taken = HashSet::new();
        json!(running.iter()
            .flat_map(|(id, r)| r.slash.iter().map(move |s| (id, s)))
            .filter(|(_, s)| taken.insert(s.name.clone()))
            .map(|(id, s)| json!({ "plugin": installed.get(id).map_or(id, |m| &m.name), "name": s.name, "description": s.description, "options": s.options }))
            .collect::<Vec<_>>())
    }

    /// Runs `/name`, and answers what is to be sent, if anything.
    pub async fn slash(&self, name: &str, args: Value, channel: &str) -> Result<Value> {
        self.hub.no_token(&args.to_string())?;
        let plugin = self.running.lock().unwrap().iter().find(|(_, r)| r.slash.iter().any(|s| s.name == name)).map(|(id, _)| id.clone()).context("no such command")?;
        self.was_asked(&plugin);
        let (reply, answer) = oneshot::channel();
        let at = self.runs.fetch_add(1, Ordering::Relaxed);
        self.profiles.lock().unwrap().insert(at, (plugin.clone(), reply));
        let _ = self.tx.send(Msg::Slash { plugin, name: name.into(), data: json!({ "at": at, "args": args, "channel": channel }) });
        let said = tokio::time::timeout(Duration::from_secs(120), answer).await;
        self.profiles.lock().unwrap().remove(&at);
        let said = said.ok().and_then(Result::ok).unwrap_or_default();
        self.hub.no_token(&said.to_string())?;
        Ok(json!({ "send": said["send"].as_str().map(|text| text.chars().take(4000).collect::<String>()) }))
    }

    /// The kinds of things running plugins draw, for the pages.
    pub fn draws(&self) -> Value {
        let running = self.running.lock().unwrap();
        json!(running.values().flat_map(|r| r.draws.iter().cloned()).collect::<std::collections::BTreeSet<_>>())
    }

    /// What plugins draw at one message, name or member.
    pub async fn drawn(&self, kind: &str, id: &str) -> Value {
        let wanted: Vec<String> = self.running.lock().unwrap().iter().filter(|(_, r)| r.draws.iter().any(|d| d == kind)).map(|(id, _)| id.clone()).collect();
        let (mut out, mut late) = (Vec::new(), self.between.load(Ordering::Relaxed));
        for plugin in wanted {
            let (reply, answer) = oneshot::channel();
            let _ = self.tx.send(Msg::Draw { plugin: plugin.clone(), kind: kind.into(), id: id.into(), reply });
            match tokio::time::timeout(Duration::from_secs(2), answer).await {
                Ok(Ok(Value::Array(pieces))) => out.extend(pieces.into_iter().take(12).map(|mut piece| {
                    // Whose button it is
                    if piece["press"].is_string() {
                        piece["plugin"] = json!(plugin);
                    }
                    piece
                })),
                Ok(_) => {}
                Err(_) => late = true,
            }
        }
        // The pages keep what they hear, so they must not take one that is late for nothing
        if late { json!({ "late": true }) } else { json!(out) }
    }

    /// Hands the pages something to show, change or close for a plugin.
    fn show(&self, plugin: &str, mut say: Value) -> Result<()> {
        let kind = ["window", "close", "notice", "redraw"].into_iter().find(|k| !say[*k].is_null()).context("nothing to show")?;
        if kind != "redraw" {
            say[kind]["plugin"] = json!(plugin);
        }
        if !self.pages.load(Ordering::Relaxed) {
            if kind == "window" {
                bail!("Jisr's pages are off, so there is nothing to show this on");
            }
            // One from a plugin's start waits for Discord to draw
            if kind == "notice" {
                let mut toasts = self.toasts.lock().unwrap();
                if toasts.iter().filter(|t| !t["notice"].is_null()).count() < 10 {
                    toasts.push(say);
                }
            }
            return Ok(());
        }
        let mut toasts = self.toasts.lock().unwrap();
        if kind == "redraw" && toasts.contains(&say) {
            return Ok(());
        }
        // Only the newest look of a window matters
        if kind == "window" && say["window"]["update"] == json!(true) {
            toasts.retain(|t| t["window"]["plugin"] != say["window"]["plugin"] || t["window"]["id"] != say["window"]["id"] || t["window"]["update"] != json!(true));
        }
        if toasts.len() > 500 {
            return Ok(());
        }
        toasts.push(say);
        drop(toasts);
        self.changed.notify_waiters();
        Ok(())
    }

    /// Opens a voice room's page without joining it, for a press VoiceChatDoubleClick held back.
    pub fn show_room(&self, channel: &str) {
        let guild = self.hub.state.lock().unwrap().query("channel", channel)["guild_id"].take();
        if let (Some(guild), true) = (guild.as_str(), self.runs("voice-chat-double-click")) {
            self.toasts.lock().unwrap().push(json!({ "open": format!("discord://-/channels/{guild}/{channel}") }));
            self.changed.notify_waiters();
        }
    }

    /// Discord shows `channel` now.
    pub async fn opened(&self, channel: &str) {
        if !self.hub.opened(channel) {
            return;
        }
        let (was, guild) = {
            let mut state = self.hub.state.lock().unwrap();
            let was = state.active.replace(channel.to_owned());
            (was, state.query("channel", channel)["guild_id"].take())
        };
        if was.as_deref() != Some(channel) {
            self.saw("channel-select", json!({ "channelId": channel, "guildId": guild })).await;
        }
    }

    /// Something Jisr or its pages saw, for the plugins that listen to it.
    pub async fn saw(&self, event: &str, data: Value) {
        let event = format!("jisr:{event}");
        if self.wants_event(&event) {
            self.hook("event", &event, data.to_string()).await;
        }
    }

    fn shown(&self, plugin: &str, at: u64, what: Value) {
        let mut waiting = self.profiles.lock().unwrap();
        if waiting.get(&at).is_some_and(|(whose, _)| whose == plugin) {
            if let Some((_, reply)) = waiting.remove(&at) {
                let _ = reply.send(what);
            }
        }
    }

    /// The user's sign-in to a website, which `m` may act with. None has more than one plugin.
    fn site(&self, m: &Manifest, name: &str) -> Result<&'static crate::accounts::Site> {
        let site = crate::accounts::site(name)?;
        if m.user || m.id != site.plugin {
            return Err(secrets::refused(format!("only the {} plugin acts with your {} account", site.plugin, site.title)));
        }
        Ok(site)
    }

    fn accounts_file(&self) -> PathBuf {
        self.paths.data.join("accounts.json")
    }

    /// `user` is the Discord account it is for.
    fn keep_account(&self, site: &crate::accounts::Site, user: &str, token: Option<String>) -> Result<()> {
        let mut all = self.hub.accounts.lock().unwrap();
        crate::accounts::put(&mut all, site, user, token);
        crate::accounts::save(&self.accounts_file(), &all)
    }

    fn database(&self, id: &str) -> Result<Arc<Mutex<rusqlite::Connection>>> {
        let mut all = self.databases.lock().unwrap();
        if let Some(open) = all.get(id) {
            return Ok(open.clone());
        }
        let fresh = Arc::new(Mutex::new(crate::sql::open(&self.paths.storage.join(format!("{id}.sqlite")))?));
        all.insert(id.to_owned(), fresh.clone());
        Ok(fresh)
    }

    pub async fn belongs(&self, plugin: &str, button: &str, target: Value) -> Value {
        let (reply, answer) = oneshot::channel();
        let _ = self.tx.send(Msg::Ask { plugin: plugin.into(), button: button.into(), data: target, reply });
        answer.await.unwrap_or_default()
    }

    /// Every running plugin's buttons. The pages ask for this often, so it reads nothing from disk.
    pub fn buttons(&self) -> Value {
        static ICONS: std::sync::OnceLock<HashMap<&str, &str>> = std::sync::OnceLock::new();
        let icons = ICONS.get_or_init(|| serde_json::from_str(include_str!("menu-icons.json")).unwrap_or_default());
        let running = self.running.lock().unwrap();
        let mut all: Vec<Value> = running.iter().flat_map(|(id, r)| r.buttons.iter().map(move |b| {
            let mut b = json!(b);
            b["plugin"] = json!(id);
            // Without an icon every plugin's row has the same puzzle piece
            if b["icon"].is_null() && b["place"].as_str().is_some_and(|place| place.ends_with("-menu")) {
                b["icon"] = json!(icons.get(id.as_str()));
            }
            b
        })).collect();
        drop(running);
        let config = self.config.lock().unwrap();
        let shown = beside_mute(&all, &config);
        drop(config);
        for b in all.iter_mut().filter(|b| b["place"] == "account") {
            b["aside"] = json!(!shown.contains(&button_name(b)));
        }
        json!(all)
    }

    /// Moves a button beside Mute, or behind the arrow there. The others stay where they are now.
    pub fn move_button(&self, plugin: &str, button: &str, beside: bool) -> Result<()> {
        let all = self.buttons();
        let all = all.as_array().map(Vec::as_slice).unwrap_or_default();
        let moved = format!("{plugin}/{button}");
        let names: Vec<String> = all.iter().filter(|b| b["place"] == "account").map(button_name).collect();
        if !names.contains(&moved) {
            bail!("no such button beside Mute");
        }
        self.change(|c| {
            let mut bar = beside_mute(all, c);
            bar.retain(|n| *n != moved);
            if beside {
                bar.push(moved);
                // Full: the one that was put there first makes room
                let extra = bar.len().saturating_sub(BESIDE_MUTE);
                bar.drain(..extra);
            }
            c.bar.retain(|n| !names.contains(n));
            c.aside.retain(|n| !names.contains(n));
            c.aside.extend(names.iter().filter(|n| !bar.contains(n)).cloned());
            c.bar.extend(bar);
        })?;
        self.changed.notify_waiters();
        Ok(())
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

    /// The plugins that are on with their settings, for another computer or a friend. One the user added
    /// brings its code. What was allowed and what plugins stored stay here.
    pub fn share(&self) -> Result<Value> {
        let settings = self.config.lock().unwrap().settings.clone();
        let mut plugins = Vec::new();
        for m in self.installed().into_values().filter(|m| self.is_on(m)) {
            let mut one = json!({ "id": m.id, "name": m.name });
            if let Some(set) = settings.get(&m.id).filter(|set| !set.is_empty()) {
                one["settings"] = json!(set);
            }
            if m.user {
                one["code"] = json!(std::fs::read_to_string(&m.path)?);
                if let Ok(info) = std::fs::read_to_string(m.path.with_extension("json")) {
                    one["info"] = json!(info);
                }
            }
            plugins.push(one);
        }
        let list = json!({ "jisr": LIST_VERSION, "plugins": plugins });
        self.hub.no_token(&list.to_string())?;
        Ok(json!({ "count": plugins.len(), "list": list }))
    }

    /// Reads what [`Host::share`] made: turns its plugins on with their settings, and leaves the others as they
    /// are. Code in it is only added, and never over a plugin that is here: the user turns it on themselves.
    /// Without `sure` nothing changes, and the answer is what to ask the user.
    pub async fn take(&self, list: &Value, sure: bool) -> Result<Value> {
        let version = list["jisr"].as_u64().filter(|_| list["plugins"].is_array()).context("this file is not a list of Jisr plugins")?;
        if version > LIST_VERSION {
            bail!("this list is from a newer Jisr. Update first");
        }
        self.hub.no_token(&list.to_string())?;
        let installed = self.installed();
        let mut seen = HashSet::new();
        let (mut on, mut added, mut missing, mut settings) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for one in list["plugins"].as_array().into_iter().flatten() {
            let Some(id) = one["id"].as_str().filter(|id| valid_id(id)) else { continue };
            if !seen.insert(id) {
                continue;
            }
            if let Some(m) = installed.get(id) {
                on.push((id, shown(&m.name)));
            } else if let Some(m) = one["code"].as_str().and_then(|code| manifest(id, code).ok()) {
                let m = one["info"].as_str().map_or_else(|| m.clone(), |info| m.clone().with_info(info));
                added.push((id, shown(&m.name), one));
            } else {
                missing.push(id);
                continue;
            }
            let plain = one["settings"].as_object().into_iter().flatten().filter(|(_, v)| v.is_boolean() || v.is_number() || v.is_string());
            settings.push((id, plain.map(|(k, v)| (k.clone(), v.clone())).collect::<BTreeMap<_, _>>()));
        }
        if on.is_empty() && added.is_empty() {
            bail!("this list has no plugin that works here");
        }
        let arabic = installed.get("arabic").is_some_and(|m| self.is_on(m));
        let names = |all: Vec<&str>| {
            let more = all.len().saturating_sub(12);
            let shown = all[..all.len() - more].join(if arabic { "، " } else { ", " });
            if more == 0 { shown } else if arabic { format!("{shown} و{more} غيرها") } else { format!("{shown} and {more} more") }
        };
        let mut parts = Vec::new();
        let mut say = |all: Vec<&str>, ar: &str, en: &str| {
            if !all.is_empty() {
                parts.push(format!("{} ({}): {}", if arabic { ar } else { en }, all.len(), names(all)));
            }
        };
        say(on.iter().map(|(_, name)| name.as_str()).collect(), "تشتغل بإعداداتها", "Turned on, with their settings");
        say(added.iter().map(|(_, name, _)| name.as_str()).collect(), "تنضاف وما تشتغل لين تشغلها أنت", "Added, and off until you turn them on");
        say(missing.clone(), "مو موجودة هنا", "Not available here");
        let text = parts.iter().map(|p| if arabic { crate::lay_out(p) } else { p.clone() }).collect::<Vec<_>>().join("\n");
        if !sure {
            return Ok(if arabic {
                json!({ "title": "تستورد هالبلوقنات؟", "text": text, "yes": "استيراد", "no": "إلغاء" })
            } else {
                json!({ "title": "Import these plugins?", "text": text, "yes": "Import", "no": "Cancel" })
            });
        }
        self.change(|c| {
            for (id, set) in settings {
                if !set.is_empty() {
                    c.settings.entry(id.into()).or_default().extend(set);
                }
            }
            c.enabled.extend(on.iter().map(|(id, _)| ((*id).to_owned(), true)));
        })?;
        for (id, _, one) in &added {
            self.forget(id)?;
            self.install(id, one["code"].as_str().unwrap_or_default(), one["info"].as_str()).await?;
        }
        for (id, _) in &on {
            // Turned on again, it asks again
            self.asks.lock().unwrap().remove(*id);
        }
        self.sync(on.iter().map(|(id, _)| (*id).to_owned()).collect()).await;
        Ok(json!({ "on": on.len(), "added": added.len(), "missing": missing }))
    }

    pub fn overview(&self) -> Value {
        let restart = self.needs_restart();
        let installed = self.installed();
        let running = self.running.lock().unwrap().clone();
        let errors = self.errors.lock().unwrap().clone();
        let config = self.config.lock().unwrap().clone();
        let arabic = installed.get("arabic").is_some_and(|m| config.enabled.get(&m.id).copied().unwrap_or(false));
        // `name` stays what it is, as the pages know a plugin by it. `title` is what they show
        let titles: HashMap<String, String> = if arabic { serde_json::from_str(include_str!("../lang/plugins.ar.json")).unwrap_or_default() } else { HashMap::new() };
        let plugins: Vec<Value> = installed
            .values()
            .map(|m| {
                let mut v = json!(m);
                v["description"] = json!(said(&m.description, arabic));
                v["title"] = json!(titles.get(&m.id).map_or_else(|| m.name.clone(), |title| crate::lay_out(title)));
                v["on"] = json!(config.enabled.get(&m.id).copied().unwrap_or(m.default_on && !m.user));
                v["running"] = json!(running.contains_key(&m.id));
                v["error"] = json!(errors.get(&m.id));
                if let Some(r) = running.get(&m.id) {
                    v["settings"] = r.settings.clone();
                    for (_, setting) in v["settings"].as_object_mut().into_iter().flatten() {
                        if let Some(text) = setting["description"].as_str() {
                            setting["description"] = json!(said(text, arabic));
                        }
                    }
                    v["commands"] = json!(r.commands);
                    v["buttons"] = json!(r.buttons);
                    v["values"] = json!(config.settings.get(&m.id));
                }
                v
            })
            .collect();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "arabic": arabic,
            "restart": restart,
            "asks": self.waiting(),
            "connected": self.hub.connected(),
            "stereo": config.stereo,
            "stereo_bitrate": config.stereo_bitrate,
            "stereo_status": std::fs::read_to_string(self.paths.runtime.join("stereo")).unwrap_or_default(),
            "font": config.font,
            "font_file": config.font_file,
            "pages": config.pages && config.pages_off_for.is_none(),
            "auto_update": config.auto_update,
            "prefix": config.prefix,
            "plugins": plugins,
            "log": self.whole_log().split_off(self.log.lock().unwrap().len().saturating_sub(300)),
        })
    }

    pub fn stop(&self) {
        let (done, wait) = mpsc::channel();
        if self.tx.send(Msg::Stop(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }
}

/// A plugin says what it does as "Arabic · English". This is the half for the language Discord shows.
fn said(text: &str, arabic: bool) -> String {
    let is_arabic = |s: &str| s.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c));
    let half = match text.split_once(" · ") {
        Some((a, b)) if is_arabic(a) && !is_arabic(b) => if arabic { a } else { b },
        _ => text,
    };
    if is_arabic(half) { crate::lay_out(half) } else { half.to_owned() }
}

fn matches(pattern: &str, method: &str, path: &str) -> bool {
    if pattern == "*" {
        return true;
    }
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
    /// How long each plugin ran lately, by what it did.
    times: HashMap<String, (Duration, u32)>,
    since: Instant,
    /// When READY last came.
    signed_in: Option<Instant>,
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
        Self { host, runtime, deadline, plugins: BTreeMap::new(), times: HashMap::new(), since: Instant::now(), signed_in: None }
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
                Msg::Press { plugin, button, data } => drop(self.enter(&plugin, "press", &button, &data.to_string(), PRESS_LIMIT)),
                Msg::Slash { plugin, name, data } => drop(self.enter(&plugin, "slash", &name, &data.to_string(), HOOK_LIMIT)),
                Msg::Profile { plugin, button, data } => drop(self.enter(&plugin, "profile", &button, &data.to_string(), HOOK_LIMIT)),
                Msg::Ask { plugin, button, data, reply } => {
                    let said = self.enter(&plugin, "visible", &button, &data.to_string(), HOOK_LIMIT);
                    let _ = reply.send(said.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default());
                }
                Msg::Draw { plugin, kind, id, reply } => {
                    let drawn = self.enter(&plugin, "draw", &kind, &json!(id).to_string(), HOOK_LIMIT);
                    let _ = reply.send(drawn.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default());
                }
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
                    // Those that get all of it were asked already
                    "event" => r.events.iter().any(|e| e == name) && !(name == "READY" && r.ready),
                    "ready" => r.ready,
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
            let (stage, limit) = if stage == "ready" { ("event", READY_LIMIT) } else { (stage, HOOK_LIMIT) };
            match self.enter(&id, stage, name, &data, limit).as_deref() {
                None => {}
                // What another plugin sends was the user's press on that one. It can be changed, not stopped
                Some("false") if stage == "send" && after.is_some() => {}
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
        let began = Instant::now();
        if name == "READY" {
            self.signed_in = Some(began);
        }
        let settling = self.signed_in.is_some_and(|at| at.elapsed() < SETTLING) && (stage == "done" || name == "READY_SUPPLEMENTAL");
        let limit = if settling { limit.max(SETTLE_LIMIT) } else { limit };
        self.deadline.store(now_ms() + limit.as_millis() as u64, Ordering::Relaxed);
        let out = context.with(|ctx| {
            let run = || -> rquickjs::Result<Option<String>> {
                ctx.globals().get::<_, Function>("__dispatch")?.call((stage, name, data))
            };
            run().catch(&ctx).map_err(|err| err.to_string())
        });
        self.jobs(&context);
        self.busy(id, stage, name, began.elapsed());
        out.unwrap_or_else(|err| {
            // An interrupted plugin can be out of time for its own error too
            let err = if err == "null" { "stopped for taking too long".to_owned() } else { err };
            self.host.log(id, "error", &err);
            None
        })
    }

    /// Every plugin waits for the one that runs. When they are at it for most of two seconds, says which.
    fn busy(&mut self, id: &str, stage: &str, name: &str, took: Duration) {
        let one = self.times.entry(format!("{id} {stage} {}", name.chars().take(40).collect::<String>())).or_default();
        (one.0, one.1) = (one.0 + took, one.1 + 1);
        if self.since.elapsed() < Duration::from_secs(2) {
            return;
        }
        let all: Duration = self.times.values().map(|t| t.0).sum();
        if all > Duration::from_secs(1) {
            let mut most: Vec<_> = self.times.iter().collect();
            most.sort_by_key(|(_, t)| std::cmp::Reverse(t.0));
            let most: Vec<_> = most.iter().take(6).map(|(what, (took, times))| format!("{what}: {} ms in {times}", took.as_millis())).collect();
            eprintln!("jisr: plugins were busy for {} of {} ms. {}", all.as_millis(), self.since.elapsed().as_millis(), most.join(", "));
        }
        self.times.clear();
        self.since = Instant::now();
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
        self.runtime.set_memory_limit(MEMORY_LIMIT + MEMORY_EACH * (self.plugins.len() + ids.len()));
        for id in ids {
            self.unload(&id);
            self.host.errors.lock().unwrap().remove(&id);
            let Some(m) = installed.get(&id).filter(|m| self.host.is_on(m) && !self.host.between.load(Ordering::Relaxed)) else { continue };
            if let Some(problem) = &m.info_problem {
                self.host.log(&id, "warn", problem);
            }
            if let Err(err) = self.load(m) {
                let err = format!("{err:#}");
                // A plugin that waits for an answer is not broken
                let waits = self.host.asks.lock().unwrap().contains_key(&id);
                self.host.log(&id, if waits { "info" } else { "error" }, &err);
                self.host.errors.lock().unwrap().insert(id.clone(), format!("{err:#}"));
                self.plugins.remove(&id);
            }
        }
        self.publish();
    }

    fn load(&mut self, m: &Manifest) -> Result<()> {
        if let Some(file) = m.native.as_ref().filter(|_| !self.host.may_run(m)) {
            self.host.ask_about(&m.id, format!("native {file}"));
        }
        if self.host.asks.lock().unwrap().contains_key(&m.id) {
            bail!("{WAITS}");
        }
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
                if m.api {
                    // What the ported ones say beside their code, read out of it here
                    let has = |any: &[&str]| any.iter().any(|word| code.contains(word));
                    let uses = json!({
                        "history": has(&["MessagePopover", "messagePopover", "MessageAccessor", "MessageDecoration", "updateMessage", "stores.message"]),
                        "send": has(&["MessagePreSend", "MessagePreEdit"]), "presence": has(&["stores.presence", "stores.status"]), "profile": has(&["stores.profile"]),
                    });
                    ctx.eval::<(), _>(format!("globalThis.__api = true; globalThis.__uses = {uses};"))?;
                }
                if m.core {
                    ctx.eval::<(), _>(CORE)?;
                    ctx.eval::<(), _>(if m.api { API } else { PORTED })?;
                }
                ctx.eval::<(), _>(code)
            };
            load().catch(&ctx).map_err(|err| anyhow!("{err}"))
        });
        self.jobs(&context);
        result?;
        self.plugins.insert(m.id.clone(), Plugin { context, run, registration });
        self.publish();
        self.enter(&m.id, "start", "", "", LOAD_LIMIT);
        let has = |many: usize, what: &str| if many == 0 { String::new() } else { format!(" · {many} {what}{}", if many == 1 { "" } else { "s" }) };
        let about = self.plugins.get(&m.id).map(|p| {
            let r = p.registration.lock().unwrap();
            format!("{}{}{}", has(r.settings.as_object().map_or(0, |s| s.len()), "setting"), has(r.buttons.len(), "button"), has(r.commands.len() + r.slash.len(), "command"))
        });
        self.host.log(&m.id, "info", &format!("Started {}{}", m.version, about.unwrap_or_default()));
        Ok(())
    }

    fn unload(&mut self, id: &str) {
        if self.plugins.contains_key(id) {
            self.enter(id, "stop", "", "", HOOK_LIMIT);
            if self.host.natives.lock().unwrap().remove(id).is_some() {
                self.host.changed.notify_waiters();
            }
            self.plugins.remove(id);
            self.host.databases.lock().unwrap().remove(id);
            self.runtime.run_gc();
            self.host.log(id, "info", "Stopped");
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

/// What the system knows of a time zone at a time. An empty name is this computer's own.
fn time_zone(name: &str, ms: f64) -> Value {
    let zones = std::path::Path::new("/usr/share/zoneinfo");
    let own = || std::fs::canonicalize("/etc/localtime").ok().and_then(|p| p.strip_prefix(zones).ok().map(|p| p.to_string_lossy().into_owned())).unwrap_or_else(|| "UTC".into());
    let name = if name.is_empty() { own() } else { name.to_owned() };
    let plain = name.len() < 64 && !name.contains("..") && !name.starts_with('/') && name.chars().all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c));
    if !plain || !(name == "UTC" || zones.join(&name).is_file()) {
        return json!({ "valid": false });
    }
    let said = std::process::Command::new("date").env("TZ", &name).env("LC_ALL", "C").args(["-d", &format!("@{}", (ms / 1000.0).floor() as i64), "+%z %Z"]).output();
    let said = said.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned()).unwrap_or_default();
    let (offset, short) = said.split_once(' ').unwrap_or(("+0000", "UTC"));
    let digits: i64 = offset[1..].parse().unwrap_or(0);
    let seconds = (digits / 100 * 3600 + digits % 100 * 60) * if offset.starts_with('-') { -1 } else { 1 };
    json!({ "valid": true, "timeZone": name, "offsetSeconds": seconds, "abbreviation": short })
}

/// How many plugins' buttons fit beside Mute.
const BESIDE_MUTE: usize = 2;

fn button_name(b: &Value) -> String {
    format!("{}/{}", b["plugin"].as_str().unwrap_or_default(), b["id"].as_str().unwrap_or_default())
}

/// The buttons beside Mute: those the user put there, then ones they never moved while there is room.
fn beside_mute(all: &[Value], config: &Config) -> Vec<String> {
    let names: Vec<String> = all.iter().filter(|b| b["place"] == "account").map(button_name).collect();
    let mut shown: Vec<String> = config.bar.iter().filter(|n| names.contains(n)).cloned().collect();
    shown.drain(..shown.len().saturating_sub(BESIDE_MUTE));
    for name in names {
        if shown.len() < BESIDE_MUTE && !shown.contains(&name) && !config.aside.contains(&name) {
            shown.push(name);
        }
    }
    shown
}

/// The form of the file plugins are shared in.
const LIST_VERSION: u64 = 1;

const WAITS: &str = "waits for you to allow the code it wants to run";

fn grant(m: &Manifest, what: &str) -> String {
    format!("{}{what}", if m.user { "own " } else { "" })
}

/// A plugin's name as a question shows it, with nothing in it that could change how the rest reads.
fn shown(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && !"{}()[]".contains(*c) && !('\u{202a}'..='\u{202e}').contains(c) && !('\u{2066}'..='\u{2069}').contains(c)).take(40).collect()
}

/// What the user is asked, in the words Discord shows.
fn question(m: &Manifest, what: &str, arabic: bool) -> Value {
    let name = shown(&m.name);
    let library = what.strip_prefix("native ");
    let (title, lines, yes, no) = if arabic {
        let mut lines = match library {
            Some(file) => vec![
                format!("{name} يبي يشغّل مكتبة خارجية داخل Discord:"), format!("{file}، وهي جاية مع Jisr."), String::new(),
                "المكتبة تقدر تسوي أي شي يقدر عليه Discord: تقرا رسايلك وتوكنك، وتتصرف باسمك، وتشغّل برامج على جهازك.".into(),
            ],
            None => vec![
                format!("{name} حاول يشغّل سكربت مو مكتوب في ملفه، فوقفناه."), String::new(),
                "السكربت يشتغل بصلاحيات البلوقن، وما يوصل للتوكن.".into(), "بس صاحبه يقدر يغيّره بأي وقت بدون تحديث.".into(),
            ],
        };
        lines.extend([String::new(), "اسمح له بس إذا تثق في اللي سواه.".into(), "السماح يبقى دايم، والرفض يطفي البلوقن.".into()]);
        (format!("تسمح لـ {name} يشغّل كود خارجي؟"), lines, "سماح", "رفض")
    } else {
        let mut lines = match library {
            Some(file) => vec![
                format!("{name} wants to run native code inside Discord: {file}, which comes with Jisr."), String::new(),
                "Native code can do anything Discord can: read your messages and token, act as you, and run programs on this device.".into(),
            ],
            None => vec![
                format!("{name} tried to run a script that is not in its own file, and was stopped."), String::new(),
                "The script gets the plugin's permissions and not your token. Whoever made it can change it at any time without an update.".into(),
            ],
        };
        lines.extend([String::new(), "Allow it only if you trust whoever made it. Allow is for good, and Deny turns the plugin off.".into()]);
        (format!("Let {name} run outside code?"), lines, "Allow", "Deny")
    };
    let body = if arabic { crate::lines_of(&lines.join("\n"), 40) } else { lines.join("\n") };
    json!({ "id": m.id, "title": crate::from_right(&title), "text": body, "allow": yes, "deny": no })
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
        self.ready |= r.ready;
        self.history |= r.history || r.draws.iter().any(|d| d != "member");
        for c in &r.commands {
            self.commands.entry(c.name.clone()).or_insert_with(|| id.to_owned());
        }
    }
}

fn assets() -> &'static Value {
    static ALL: OnceLock<Value> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(ASSETS).expect("api/assets.json"))
}

/// The first drawing under an `icon` in `value` that is not Jisr's.
fn foreign_icon(value: &Value) -> Option<&str> {
    match value {
        Value::Array(all) => all.iter().find_map(foreign_icon),
        Value::Object(all) => all.iter().find_map(|(key, value)| match value {
            Value::String(icon) if key == "icon" && icon.trim_start().starts_with('<') => {
                let ours = assets()["jisr"].as_object().is_some_and(|all| all.values().any(|one| one == icon));
                (!ours).then_some(icon.as_str())
            }
            value => foreign_icon(value),
        }),
        _ => None,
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
        Err(secrets::refused(format!("this needs `// @permissions {permission}`")))
    }

    fn call(&self, op: &str, args: &str) -> Result<Option<String>> {
        let done = self.act(op, args);
        if let Err(err) = &done {
            if let Some(refused) = err.downcast_ref::<secrets::Refused>() {
                self.host.refuse(&self.manifest.id, &refused.0);
            }
        }
        done
    }

    fn act(&self, op: &str, args: &str) -> Result<Option<String>> {
        let args_text = args;
        let args: Vec<Value> = serde_json::from_str(args)?;
        let id = &self.manifest.id;
        let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        // A plugin somebody wrote draws with what is in Jisr
        if self.manifest.user && matches!(op, "register" | "buttons" | "show" | "shown") {
            if let Some(icon) = args.iter().find_map(foreign_icon) {
                bail!("a plugin can't bring its own icon ({}…). Take one from jisr.assets.icon(name)", icon.chars().take(24).collect::<String>());
            }
        }
        let number = |i: usize| args.get(i).and_then(Value::as_f64).unwrap_or_default();
        let value = |i: usize| args.get(i).cloned().unwrap_or_default();
        let some = |v: Value| Ok(if v.is_null() { None } else { Some(v.to_string()) });
        match op {
            "script" => {
                if !self.host.allowed(&self.manifest, "script") {
                    self.host.ask_about(id, "script".into());
                    bail!("{WAITS}");
                }
            }
            "log" => self.host.log(id, text(0), text(1)),
            "register" => {
                let r: Registration = serde_json::from_value(value(0))?;
                if !r.events.is_empty() || !r.send.is_empty() {
                    self.need("gateway")?;
                }
                if r.message || r.edit {
                    self.need("messages")?;
                }
                for s in &r.slash {
                    if s.name.is_empty() || s.name.chars().count() > 32 || !s.name.chars().all(|c| (c.is_alphanumeric() || c == '-' || c == '_') && !c.is_uppercase()) {
                        bail!("a command's name is up to 32 small letters, numbers, - and _: {}", s.name);
                    }
                }
                if !r.requests.is_empty() {
                    self.need("requests")?;
                }
                for pattern in &r.requests {
                    if pattern.split_once(' ').is_some_and(|(_, path)| secrets::is_private(&path.replace('*', "x"))) {
                        self.host.refuse(id, &format!("wanted to watch {pattern}, which Jisr never shows to a plugin"));
                    }
                }
                // Picked up at once when a running plugin adds a listener; `publish` rebuilds the lot
                self.host.wants.write().unwrap().add(id, &r);
                if let Some(running) = self.host.running.lock().unwrap().get_mut(id) {
                    running.clone_from(&r);
                    self.host.changed.notify_waiters();
                }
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
                let found = self.host.hub.state.lock().unwrap().query(text(0), text(1));
                // It keeps what Discord sent as it was, so a message or a status may hold a token
                return Ok(some(found)?.map(|text| secrets::veil(text, &self.host.hub.tokens()).0));
            }
            "emit" => {
                self.need("gateway")?;
                if secrets::only_discords(text(0)) {
                    return Err(secrets::refused(format!("only Discord sends {}", text(0))));
                }
                self.host.hub.emit(text(0), value(1))?;
            }
            "keepMessage" => {
                self.need("gateway")?;
                self.host.hub.state.lock().unwrap().keep_gone(Some(text(0)).filter(|id| !id.is_empty()), text(1));
            }
            "forgetMessage" => {
                self.need("gateway")?;
                self.host.hub.state.lock().unwrap().forget_gone(text(0));
            }
            "send" => {
                self.need("gateway")?;
                let (host, op, data, sender, id) = (self.host.clone(), number(0) as u8, value(1), id.clone(), id.clone());
                Hub::may_send(op)?;
                self.host.hub.connection()?;
                let number = self.host.pace.number();
                self.host.rt.spawn(async move {
                    let data = match host.hook_after("send", &op.to_string(), data.to_string(), Some(sender)).await {
                        Verdict::Keep => data,
                        Verdict::Drop => return,
                        Verdict::Replace(new) => serde_json::from_str(&new).unwrap_or(data),
                    };
                    let me = host.hub.me();
                    host.pace.send(&id, number, op, data, |data| {
                        // Not for another account that came to the front meanwhile
                        if host.hub.me() == me {
                            let _ = host.hub.send(op, data);
                        }
                    }).await;
                });
            }
            "reply" => self.host.hub.reply(text(0), text(1))?,
            "page" => self.host.page(id, text(0), &value(1), &value(2))?,
            "ask" => {
                self.host.asked_lately(id, op)?;
                let title = format!("{}: {}", self.manifest.name, text(1));
                let said = self.host.prompt(id, &title.chars().take(200).collect::<String>(), text(2))?;
                self.answer(value(0), said);
            }
            "show" => {
                self.host.hub.no_token(args_text)?;
                if args_text.len() > 2 << 20 {
                    bail!("that is too much to show");
                }
                self.host.show(id, value(0))?;
            }
            "toast" => self.host.toast(&self.manifest.name, text(0)),
            "save" => {
                self.host.asked_lately(id, op)?;
                let file = save(&self.host.paths.downloads, text(0), text(1), value(2) == json!(true))?;
                self.host.toast(&self.manifest.name, &format!("{}", file.display()));
            }
            "theme" => {
                // Only the newest matters
                let mut toasts = self.host.toasts.lock().unwrap();
                toasts.retain(|t| t["css"].is_null());
                toasts.push(json!({ "css": text(0) }));
                drop(toasts);
                self.host.changed.notify_waiters();
            }
            // Something small Jisr's pages can change in Discord by themselves
            "native" if value(0)["tweak"].is_string() => {
                let tweak = value(0)["tweak"].take();
                if tweak != "spotify" && tweak != "volume" && tweak != "join-twice" {
                    bail!("no such tweak: {tweak}");
                }
                self.host.natives.lock().unwrap().insert(id.clone(), json!({ "plugin": id, "tweak": tweak }));
                self.host.changed.notify_waiters();
            }
            "native" => {
                let file = self.manifest.native.as_deref().context("no `// @native` line")?;
                let path = self.host.paths.data.join("native").join(file);
                if !path.is_file() {
                    bail!("{file} is missing");
                }
                // Or its button would only light up
                if self.host.natives_off.load(Ordering::Relaxed) && self.host.asked_lately(id, op).is_ok() {
                    self.host.toast(&self.manifest.name, "مطفي لأن Discord كرّش قبل. يرجع يشتغل مع أول تحديث لـJisr");
                }
                let mut say = value(0);
                (say["plugin"], say["file"]) = (json!(id), json!(path));
                self.host.natives.lock().unwrap().insert(id.clone(), say);
                self.host.changed.notify_waiters();
            }
            "speak" => run_quietly("spd-say", &["-r", text(1), "--", text(0)])?,
            "play" => {
                let request = self.host.hub.fetch(text(0), &json!({ "base64": true }))?;
                let volume = (number(1) / 100.0).clamp(0.0, 1.0);
                self.host.rt.spawn(async move { request.await.and_then(|answer| play(&answer, volume)).unwrap_or_else(|err| eprintln!("jisr: sound: {err:#}")) });
            }
            // Discord's own Mark As Read, on each of these servers
            "markRead" => {
                self.need("gateway")?;
                self.host.asked_lately(id, "markRead")?;
                if !self.host.pages.load(Ordering::Relaxed) {
                    bail!("Jisr's pages are off, and they do this");
                }
                let servers: Vec<String> = value(0).as_array().into_iter().flatten().filter_map(|id| id.as_str()).filter(|id| id.parse::<u64>().is_ok()).map(str::to_owned).collect();
                self.host.toasts.lock().unwrap().push(json!({ "read": servers }));
                self.host.changed.notify_waiters();
            }
            "copy" | "open" | "write" | "selfVoice" => {
                self.host.hub.no_token(text(0))?;
                self.host.hand_over(id, op, text(0))?;
            }
            "arabic" => return some(json!(self.host.installed().get("arabic").is_some_and(|m| self.host.is_on(m)))),
            "os" => return some(json!(if cfg!(windows) { "windows" } else { "linux" })),
            "assets" => {
                let all = assets();
                let name = text(1);
                return some(match text(0) {
                    "icon" if all["jisr"][name].is_string() => all["jisr"][name].clone(),
                    "icon" if all["discord"].as_array().is_some_and(|names| names.iter().any(|one| one == name)) => json!(name),
                    "image" if all["images"].as_array().is_some_and(|names| names.iter().any(|one| one == name)) => json!(format!("https://discord.com{}{name}.png", crate::makers::ASSETS)),
                    "list" => json!({ "icons": all["discord"].as_array().into_iter().flatten().cloned().chain(all["jisr"].as_object().into_iter().flatten().map(|(name, _)| json!(name))).collect::<Vec<_>>(), "images": all["images"] }),
                    what => bail!("Jisr has no {what} called {name}. jisr.assets.list() names them all"),
                });
            }
            // Names, and whether they are on. Turning one on is the user's to do
            "plugins" => return some(json!(self.host.installed().values().map(|m| json!({ "id": m.id, "name": m.name, "version": m.version, "on": self.host.is_on(m) })).collect::<Vec<_>>())),
            "themes" => {
                self.need("themes")?;
                let folder = &self.host.paths.themes;
                let plain = |name: &str| !name.is_empty() && name.len() < 80 && !name.starts_with('.') && name.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c));
                let named = |name: &str| if plain(name) { Ok(folder.join(format!("{}.css", name.trim_end_matches(".css")))) } else { Err(anyhow!("a theme's name is letters, numbers, spaces, - and _")) };
                // A plugin's own carry its id, so it can't change or remove what the user made
                let own = |name: &str| named(&format!("{id}-{}", name.trim_start_matches(&format!("{id}-"))));
                match text(0) {
                    "list" => {
                        let mut all: Vec<String> = std::fs::read_dir(folder)?.flatten().filter_map(|f| f.file_name().to_str().and_then(|n| n.strip_suffix(".css")).map(str::to_owned)).collect();
                        all.sort();
                        return some(json!(all));
                    }
                    "read" => return some(json!(std::fs::read_to_string(named(text(1))?).with_context(|| format!("no theme called {}", text(1)))?)),
                    "write" => {
                        self.host.hub.no_token(text(2))?;
                        if text(2).len() > 1 << 20 {
                            bail!("a theme is 1 MB at most");
                        }
                        let file = own(text(1))?;
                        write_atomic(&file, text(2).as_bytes())?;
                        return some(json!(file.file_stem().map(|n| n.to_string_lossy())));
                    }
                    "delete" => return some(json!(std::fs::remove_file(own(text(1))?).is_ok())),
                    what => bail!("no such call: themes {what}"),
                }
            }
            "timeZone" => return some(time_zone(text(0), number(1))),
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
                // Whether it may at all, it hears at once
                drop(self.host.hub.rest(&method, &path, body.clone())?);
                let settings = method == "GET" && path == "/users/@me/settings-proto/1";
                let (host, whose) = (self.host.clone(), self.host.hub.now());
                let (who, me) = (self.manifest.id.clone(), self.host.hub.me());
                self.answer(id, async move {
                    let ask = || if host.hub.me() == me { host.hub.rest(&method, &path, body.clone()).map(Some) } else { Ok(None) };
                    let answer = host.pace.ask(&who, &method, &path, ask).await?;
                    if let (true, Some(text)) = (settings && answer["ok"] == json!(true), answer["text"].as_str()) {
                        host.hub.of(&whose, |state| state.asked_settings(text));
                    }
                    Ok(answer)
                });
            }
            "db" => {
                self.need("db")?;
                let (how, sql, params) = (text(1).to_owned(), text(2).to_owned(), args.get(3).and_then(Value::as_array).cloned().unwrap_or_default());
                self.host.hub.no_token(args_text)?;
                let (db, known) = (self.host.database(id)?, self.host.hub.tokens());
                self.answer(value(0), async move {
                    let rows = tokio::task::spawn_blocking(move || crate::sql::query(&db.lock().unwrap_or_else(|e| e.into_inner()), &how, &sql, &params)).await??;
                    Ok(serde_json::from_str(&secrets::veil(rows.to_string(), &known).0)?)
                });
            }
            "shown" => self.host.shown(id, number(0) as u64, value(1)),
            "signedIn" => {
                let site = self.host.site(&self.manifest, text(0))?;
                return some(json!(self.host.hub.sign_in_on(site).is_some()));
            }
            "signOut" => {
                let site = self.host.site(&self.manifest, text(0))?;
                self.host.keep_account(site, &self.host.hub.me(), None)?;
            }
            "accepts" => {
                let site = self.host.site(&self.manifest, text(1))?;
                let request = self.host.hub.accepts(site)?;
                self.answer(value(0), async move { Ok(json!(request.await?)) });
            }
            // Signs in at once, when the user has just agreed to it
            "link" => {
                let site = self.host.site(&self.manifest, text(1))?;
                self.host.asked_lately(id, "account.link")?;
                let (request, user, host) = (self.host.hub.authorize(site)?, self.host.hub.me(), self.host.clone());
                self.answer(value(0), async move {
                    host.keep_account(site, &user, Some(request.await?))?;
                    Ok(json!(true))
                });
            }
            "signIn" => {
                let site = self.host.site(&self.manifest, text(1))?;
                self.host.hand_over(id, "open", site.sign_in)?;
                // Under a name no plugin can have, so what is written comes here and not to the plugin
                let said = self.host.prompt(&format!("jisr:{}", site.name), &format!("{}: {}", site.title, text(2).chars().take(150).collect::<String>()), "")?;
                let (host, user) = (self.host.clone(), self.host.hub.me());
                self.answer(value(0), async move {
                    let Some(token) = said.await?.as_str().and_then(|text| site.token(text)) else { return Ok(json!(false)) };
                    host.keep_account(site, &user, Some(token))?;
                    Ok(json!(true))
                });
            }
            "fetch" => {
                self.need("fetch")?;
                if let Some(name) = value(2)["account"].as_str() {
                    self.host.site(&self.manifest, name)?;
                }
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

/// Writes a file a plugin made to the downloads folder, never over another. Answers where.
fn save(folder: &Path, name: &str, data: &str, base64: bool) -> Result<PathBuf> {
    let name: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(120).collect();
    let name = name.trim_start_matches('.');
    let name = if name.is_empty() { "jisr" } else { name };
    let bytes = if base64 { crate::codec::unbase64(data)? } else { data.as_bytes().to_vec() };
    std::fs::create_dir_all(folder)?;
    let (stem, end) = name.rsplit_once('.').map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
    for n in 1..1000 {
        let path = folder.join(if n == 1 { name.to_owned() } else { format!("{stem} ({n}){end}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                std::io::Write::write_all(&mut file, &bytes)?;
                return Ok(path);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.into()),
        }
    }
    bail!("too many files called {name}")
}

fn run_quietly(program: &str, args: &[&str]) -> Result<()> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().with_context(|| format!("{program} is not installed"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Plays a sound that was fetched.
fn play(answer: &Value, volume: f64) -> Result<()> {
    let bytes = crate::codec::unbase64(answer["base64"].as_str().context("no sound")?)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!("jisr-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&path, bytes)?;
    let child = std::process::Command::new("pw-play").arg(format!("--volume={volume}")).arg(&path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    std::thread::spawn(move || {
        if let Ok(mut child) = child {
            let _ = child.wait();
        }
        let _ = std::fs::remove_file(path);
    });
    Ok(())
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

#[cfg(test)]
#[test]
fn question_lines() {
    let m = Manifest { id: "x".into(), name: "Evil\n{Name}\u{202e}".into(), ..Manifest::default() };
    for what in ["script", "native libx.so"] {
        let q = question(&m, what, true);
        assert!(q["title"].as_str().unwrap().contains("EvilName"), "{q}");
        assert!(q["text"].as_str().unwrap().lines().all(|l| l.chars().count() <= 52), "{q}");
        println!("{}\n{}\n", q["title"].as_str().unwrap(), q["text"].as_str().unwrap());
    }
}
