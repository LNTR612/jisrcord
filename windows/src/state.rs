//! What Jisr remembers about the session, so plugins can ask without keeping copies.
use serde::Deserialize;
use serde_json::{json, value::RawValue, Value};
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    pub me: Value,
    pub session_id: String,
    guilds: HashMap<String, Value>,
    /// As JSON text. There are thousands, and parsed they would take ten times the room.
    channels: HashMap<Box<str>, Box<str>>,
    relationships: HashMap<String, i64>,
    /// Friend -> since when.
    since: HashMap<Box<str>, Box<str>>,
    /// Friend -> what Discord last said of their status, as JSON text. Only friends: servers have thousands.
    presences: HashMap<Box<str>, Box<str>>,
    /// Channel -> the newest message read in it. Those with mentions waiting are left out.
    read: HashMap<Box<str>, Box<str>>,
    voice: HashMap<String, Value>,
    users: HashMap<Box<str>, Box<str>>,
    /// The channel Phoenix last loaded messages of.
    pub active: Option<String>,
    /// The account's own settings, as Discord sends them: base64 of a protobuf.
    settings: String,
    /// Whether that is all of them. An account can have none.
    settings_known: bool,
    /// Server -> its roles, as JSON text, and the roles I have in it.
    roles: HashMap<String, (Box<str>, Vec<String>)>,
    /// The newest messages seen, kept only while a plugin asks for them: (channel, id, JSON text).
    messages: Messages,
    /// The same for the channels Phoenix opened lately, apart so that busy servers don't push out what is on screen.
    pages: Messages,
    opened: std::collections::VecDeque<Box<str>>,
    /// Deleted messages a plugin keeps on screen. Discord's pages come without them.
    gone: Messages,
    guild_settings: Option<Box<str>>,
}

type Messages = std::collections::VecDeque<(Box<str>, Box<str>, Box<str>)>;

/// The lists stay text, to be read one entry at a time: whole, they take hundreds of megabytes.
#[derive(Deserialize)]
struct Ready<'a> {
    user: Value,
    session_id: String,
    #[serde(default, borrow)]
    guilds: Vec<&'a RawValue>,
    #[serde(default, borrow)]
    private_channels: Vec<&'a RawValue>,
    #[serde(default, borrow)]
    relationships: Vec<&'a RawValue>,
    #[serde(default, borrow)]
    users: Vec<&'a RawValue>,
    #[serde(default, borrow)]
    merged_members: Vec<Vec<&'a RawValue>>,
    #[serde(default, borrow)]
    read_state: Option<&'a RawValue>,
    #[serde(borrow, default)]
    user_guild_settings: Option<&'a RawValue>,
    #[serde(default)]
    user_settings_proto: Option<String>,
}

#[derive(Deserialize)]
struct ReadStates {
    #[serde(default)]
    entries: Vec<ReadState>,
}

#[derive(Deserialize)]
struct ReadState {
    id: Value,
    #[serde(default)]
    last_message_id: Value,
    #[serde(default)]
    read_state_type: Option<i64>,
    #[serde(default)]
    mention_count: Option<i64>,
}

/// Events `State::event` reads.
pub const EVENTS: &[&str] = &[
    "READY", "READY_SUPPLEMENTAL", "GUILD_CREATE", "GUILD_UPDATE", "GUILD_DELETE", "CHANNEL_CREATE", "CHANNEL_UPDATE",
    "CHANNEL_DELETE", "THREAD_CREATE", "RELATIONSHIP_ADD", "RELATIONSHIP_UPDATE", "RELATIONSHIP_REMOVE",
    "VOICE_STATE_UPDATE", "VOICE_STATE_UPDATE_BATCH", "USER_UPDATE", "GUILD_MEMBER_UPDATE", "GUILD_ROLE_CREATE", "GUILD_ROLE_UPDATE",
    "GUILD_ROLE_DELETE", "PASSIVE_UPDATE_V1", "PASSIVE_UPDATE_V2", "CHANNEL_UNREAD_UPDATE",
    "MESSAGE_CREATE", "MESSAGE_ACK", "PRESENCE_UPDATE", "USER_SETTINGS_PROTO_UPDATE",
];

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

/// Whose status this is, without reading the rest.
fn presence_of(raw: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Who {
        user: Id,
    }
    #[derive(Deserialize)]
    struct Id {
        id: String,
    }
    serde_json::from_str::<Who>(raw).ok().map(|who| who.user.id)
}

/// An id as the number it is, 0 without one.
fn number(id: &Value) -> u64 {
    id.as_str().and_then(|id| id.parse().ok()).unwrap_or(0)
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_default()
}

fn pick(value: &Value, keys: &[&str]) -> Value {
    keys.iter().filter_map(|k| Some(((*k).to_owned(), value.get(*k)?.clone()))).collect::<serde_json::Map<_, _>>().into()
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Where a field of a protobuf ends, and its number.
fn field(bytes: &[u8]) -> Option<(u64, usize)> {
    let number = |at: &mut usize| {
        let (mut value, mut shift) = (0u64, 0);
        loop {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 127).checked_shl(shift)?;
            shift += 7;
            if byte < 128 {
                return Some(value);
            }
        }
    };
    let mut at = 0;
    let key = number(&mut at)?;
    match key & 7 {
        0 => drop(number(&mut at)?),
        1 => at += 8,
        2 => {
            let size = usize::try_from(number(&mut at)?).ok()?;
            at = at.checked_add(size)?;
        }
        5 => at += 4,
        _ => return None,
    }
    (at <= bytes.len()).then_some((key >> 3, at))
}

/// `old` with the groups that `new` has in place of its own. Both are base64.
fn overlay(old: &str, new: &str) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let (Ok(old), Ok(new)) = (STANDARD.decode(old), STANDARD.decode(new)) else { return old.to_owned() };
    let split = |mut bytes: &[u8]| {
        let mut out = Vec::new();
        while let Some((number, end)) = field(bytes) {
            out.push((number, bytes[..end].to_vec()));
            bytes = &bytes[end..];
        }
        out
    };
    let new = split(&new);
    let kept = split(&old).into_iter().filter(|(number, _)| !new.iter().any(|(other, _)| other == number)).chain(new.iter().cloned());
    STANDARD.encode(kept.flat_map(|(_, bytes)| bytes).collect::<Vec<_>>())
}

const ROLE: &[&str] = &["id", "name", "permissions", "color", "position"];
const USER: &[&str] = &["id", "username", "global_name", "avatar", "bot"];

impl State {
    pub fn event(&mut self, name: &str, raw: &str) {
        if name == "READY" {
            match serde_json::from_str::<Ready>(raw) {
                Ok(ready) => self.ready(ready),
                Err(err) => eprintln!("jisr: READY has a shape Jisr doesn't know: {err}"),
            }
            return;
        }
        // Busy servers send many of these, so all but friends' are let go before they are read
        if name == "PRESENCE_UPDATE" && !presence_of(raw).is_some_and(|id| self.relationships.get(&id) == Some(&1)) {
            return;
        }
        let Ok(d) = serde_json::from_str::<Value>(raw) else { return };
        let id = text(&d, "id");
        match name {
            "READY_SUPPLEMENTAL" => {
                for guild in d["guilds"].as_array().into_iter().flatten() {
                    self.voice_states(guild.get("voice_states"), text(guild, "id"));
                }
                d["merged_presences"]["friends"].as_array().into_iter().flatten().for_each(|p| self.presence(p));
            }
            "PRESENCE_UPDATE" => self.presence(&d),
            "GUILD_CREATE" | "GUILD_UPDATE" => self.guild(&d),
            "GUILD_DELETE" if d["unavailable"] != json!(true) => {
                if let Some(id) = id {
                    self.guilds.remove(&id);
                    self.roles.remove(&id);
                    self.channels.retain(|_, c| parse(c)["guild_id"] != json!(id));
                    self.voice.retain(|_, v| v["guild_id"] != json!(id));
                }
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "THREAD_CREATE" => self.channel(&d, None),
            "CHANNEL_DELETE" => drop(id.and_then(|id| self.channels.remove(id.as_str()))),
            "RELATIONSHIP_ADD" | "RELATIONSHIP_UPDATE" => {
                if let (Some(id), Some(kind)) = (id, d["type"].as_i64()) {
                    self.friend(id, kind, &d["since"]);
                }
                self.user(&d["user"]);
            }
            "RELATIONSHIP_REMOVE" => {
                if let Some(id) = id {
                    self.relationships.remove(&id);
                    self.since.remove(id.as_str());
                    self.presences.remove(id.as_str());
                }
            }
            "VOICE_STATE_UPDATE" => self.voice_state(&d, None),
            "VOICE_STATE_UPDATE_BATCH" => self.voice_states(d.get("voice_states"), text(&d, "guild_id")),
            "GUILD_MEMBER_UPDATE" if d["user"]["id"] == self.me["id"] => {
                if let Some((_, mine)) = text(&d, "guild_id").and_then(|g| self.roles.get_mut(&g)) {
                    *mine = strings(&d["roles"]);
                }
            }
            "GUILD_ROLE_CREATE" | "GUILD_ROLE_UPDATE" | "GUILD_ROLE_DELETE" => {
                if let Some((all, _)) = text(&d, "guild_id").and_then(|g| self.roles.get_mut(&g)) {
                    let gone = if d["role"].is_object() { &d["role"]["id"] } else { &d["role_id"] };
                    let mut list: Vec<Value> = serde_json::from_str(all).unwrap_or_default();
                    list.retain(|r| r["id"] != *gone);
                    if d["role"].is_object() {
                        list.push(pick(&d["role"], ROLE));
                    }
                    *all = json!(list).to_string().into();
                }
            }
            // Quiet servers send only which message is the newest in each channel
            "PASSIVE_UPDATE_V1" | "PASSIVE_UPDATE_V2" | "CHANNEL_UNREAD_UPDATE" => {
                let list = ["updated_channels", "channel_unread_updates", "channels"].iter().find_map(|k| d[*k].as_array());
                for new in list.into_iter().flatten().filter(|c| c["last_message_id"].is_string()) {
                    self.newest(&new["id"], &new["last_message_id"]);
                }
                let guild = text(&d, "guild_id");
                self.voice_states(d.get("updated_voice_states"), guild.clone());
                for gone in d["removed_voice_states"].as_array().into_iter().flatten() {
                    self.voice_state(&json!({ "user_id": gone }), guild.as_deref());
                }
            }
            // One only I can see is not a real message
            "MESSAGE_CREATE" if d["flags"].as_i64().unwrap_or(0) & 64 == 0 => {
                self.newest(&d["channel_id"], &d["id"]);
                if d["author"]["id"] == self.me["id"] {
                    self.read(&d["channel_id"], &d["id"]);
                }
            }
            "MESSAGE_ACK" => self.read(&d["channel_id"], &d["message_id"]),
            "USER_SETTINGS_PROTO_UPDATE" if d["settings"]["type"] == 1 => {
                if let Some(new) = d["settings"]["proto"].as_str() {
                    if d["partial"] != json!(true) {
                        (self.settings, self.settings_known) = (new.to_owned(), true);
                    } else if self.settings_known {
                        // Without the rest, a part would look like all of it, and a plugin that writes would undo what is missing
                        self.settings = overlay(&self.settings, new);
                    }
                }
            }
            "USER_UPDATE" if d["id"] == self.me["id"] => self.me = d,
            _ => {}
        }
    }

    /// The account's settings as Discord's API answered them, for a sign-in that came without.
    pub fn asked_settings(&mut self, answer: &str) {
        let answer: Value = serde_json::from_str(answer).unwrap_or_default();
        if let (false, Some(all)) = (self.settings_known, answer["settings"].as_str()) {
            (self.settings, self.settings_known) = (all.to_owned(), true);
        }
    }

    /// Every channel with something new, and the server it is in.
    fn unread(&self) -> impl Iterator<Item = (Value, Value)> + '_ {
        self.channels.iter().filter_map(|(id, c)| {
            let mut c = parse(c);
            let last = c["last_message_id"].take();
            let read = self.read.get(id).and_then(|r| r.parse().ok()).unwrap_or(0);
            (number(&last) > read && self.sees(&c)).then(|| (c["guild_id"].take(), json!({ "channel_id": id, "message_id": last, "read_state_type": 0 })))
        })
    }

    /// What Discord was told is read, by its own Mark As Read or a plugin.
    pub fn acked(&mut self, body: &[u8]) {
        let body: Value = serde_json::from_slice(body).unwrap_or_default();
        for one in body["read_states"].as_array().into_iter().flatten().filter(|one| one["read_state_type"].as_i64().unwrap_or(0) == 0) {
            self.read(&one["channel_id"], &one["message_id"]);
        }
    }

    /// Whether I can see a channel. Discord lists the hidden ones too. What isn't known counts as seen.
    fn sees(&self, channel: &Value) -> bool {
        const ADMIN: u64 = 1 << 3;
        const VIEW: u64 = 1 << 10;
        let Some(guild) = channel["guild_id"].as_str() else { return true };
        if self.guilds.get(guild).is_some_and(|g| g["owner_id"].is_string() && g["owner_id"] == self.me["id"]) {
            return true;
        }
        let Some((all, mine)) = self.roles.get(guild) else { return true };
        let all: Vec<Value> = serde_json::from_str(all).unwrap_or_default();
        if !all.iter().any(|r| r["id"] == guild) {
            return true;
        }
        let has = |id: &Value| id == guild || mine.iter().any(|m| id == m.as_str());
        let bits = |v: &Value| number(v);
        let mut can = all.iter().filter(|r| has(&r["id"])).fold(0, |sum, r| sum | bits(&r["permissions"]));
        if can & ADMIN != 0 {
            return true;
        }
        // A thread goes by the channel it is in
        let parent = if matches!(channel["type"].as_i64(), Some(10..=12)) {
            channel["parent_id"].as_str().and_then(|id| self.channels.get(id)).map(|c| parse(c))
        } else {
            None
        };
        let rules = parent.as_ref().unwrap_or(channel)["permission_overwrites"].as_array().cloned().unwrap_or_default();
        let mut apply = |which: &dyn Fn(&Value) -> bool| {
            let (deny, allow) = rules.iter().filter(|r| which(&r["id"])).fold((0, 0), |(d, a), r| (d | bits(&r["deny"]), a | bits(&r["allow"])));
            can = can & !deny | allow;
        };
        apply(&|id| id == guild);
        apply(&|id| id != guild && has(id));
        apply(&|id| *id == self.me["id"]);
        can & VIEW != 0
    }

    fn newest(&mut self, channel: &Value, message: &Value) {
        if let Some(kept) = channel.as_str().and_then(|id| self.channels.get_mut(id)) {
            let mut channel = parse(kept);
            if number(message) > number(&channel["last_message_id"]) {
                channel["last_message_id"] = message.clone();
                *kept = channel.to_string().into();
            }
        }
    }

    fn read(&mut self, channel: &Value, message: &Value) {
        if let (Some(channel), Some(message)) = (channel.as_str(), message.as_str()) {
            self.read.insert(channel.into(), message.into());
        }
    }

    fn ready(&mut self, ready: Ready) {
        let read = |raw: &&RawValue| serde_json::from_str::<Value>(raw.get()).unwrap_or_default();
        *self = Self { me: ready.user, session_id: ready.session_id, active: self.active.take(), settings: ready.user_settings_proto.clone().unwrap_or_default(), ..Self::default() };
        self.settings_known = !self.settings.is_empty();
        self.guild_settings = ready.user_guild_settings.map(|all| all.get().into());
        ready.users.iter().for_each(|u| self.user(&read(u)));
        ready.guilds.iter().for_each(|g| self.guild(&read(g)));
        for (guild, members) in ready.guilds.iter().zip(&ready.merged_members) {
            let me = members.iter().map(read).find(|m| m["user_id"] == self.me["id"] || m["user"]["id"] == self.me["id"]);
            #[derive(Deserialize)]
            struct Id {
                id: String,
            }
            if let (Some(me), Ok(guild)) = (me, serde_json::from_str::<Id>(guild.get())) {
                self.roles.entry(guild.id).or_default().1 = strings(&me["roles"]);
            }
        }
        ready.private_channels.iter().for_each(|c| self.channel(&read(c), None));
        let states = ready.read_state.and_then(|r| serde_json::from_str::<ReadStates>(r.get()).ok());
        for r in states.into_iter().flat_map(|r| r.entries) {
            if r.read_state_type.unwrap_or(0) == 0 && r.mention_count.unwrap_or(0) == 0 {
                self.read(&r.id, &r.last_message_id);
            }
        }
        for r in ready.relationships.iter().map(read) {
            let r = &r;
            if let (Some(id), Some(kind)) = (text(r, "id"), r["type"].as_i64()) {
                self.friend(id, kind, &r["since"]);
            }
            self.user(&r["user"]);
        }
    }

    fn friend(&mut self, id: String, kind: i64, since: &Value) {
        if let (1, Some(since)) = (kind, since.as_str()) {
            self.since.insert(id.as_str().into(), since.into());
        }
        self.relationships.insert(id, kind);
    }

    fn presence(&mut self, presence: &Value) {
        if let Some(id) = presence["user"]["id"].as_str().or(presence["user_id"].as_str()) {
            self.presences.insert(id.into(), pick(presence, &["status", "client_status", "activities"]).to_string().into());
        }
    }

    fn user(&mut self, user: &Value) {
        if let (Some(id), true) = (text(user, "id"), user["username"].is_string()) {
            self.users.insert(id.into(), pick(user, USER).to_string().into());
        }
    }

    fn guild(&mut self, guild: &Value) {
        let Some(id) = text(guild, "id") else { return };
        // Newer sessions put name and owner under `properties`
        let source = if guild["properties"].is_object() { &guild["properties"] } else { guild };
        if source["name"].is_string() {
            let mut kept = pick(source, &["name", "icon", "banner", "owner_id"]);
            kept["id"] = json!(id);
            self.guilds.insert(id.clone(), kept);
        }
        if let Some(all) = guild["roles"].as_array() {
            let kept: Vec<Value> = all.iter().map(|r| pick(r, ROLE)).collect();
            self.roles.entry(id.clone()).or_default().0 = json!(kept).to_string().into();
        }
        if let Some(me) = guild["members"].as_array().into_iter().flatten().find(|m| m["user"]["id"] == self.me["id"]) {
            self.roles.entry(id.clone()).or_default().1 = strings(&me["roles"]);
        }
        for list in ["channels", "threads"] {
            for channel in guild[list].as_array().into_iter().flatten() {
                self.channel(channel, Some(&id));
            }
        }
        self.voice_states(guild.get("voice_states"), Some(id));
    }

    fn channel(&mut self, channel: &Value, guild: Option<&str>) {
        let Some(id) = text(channel, "id") else { return };
        let mut kept = pick(channel, &["id", "guild_id", "name", "type", "parent_id", "recipient_ids", "recipients", "nsfw", "user_limit", "last_message_id", "permission_overwrites", "position", "topic", "flags"]);
        if kept["permission_overwrites"].as_array().is_some_and(Vec::is_empty) {
            kept.as_object_mut().map(|o| o.remove("permission_overwrites"));
        }
        if let Some(guild) = guild {
            kept["guild_id"] = json!(guild);
        }
        self.channels.insert(id.into(), kept.to_string().into());
    }

    fn voice_states(&mut self, states: Option<&Value>, guild: Option<String>) {
        for state in states.and_then(Value::as_array).into_iter().flatten() {
            self.voice_state(state, guild.as_deref());
        }
    }

    fn voice_state(&mut self, state: &Value, guild: Option<&str>) {
        let Some(user) = text(state, "user_id") else { return };
        self.user(&state["member"]["user"]);
        if state["channel_id"].is_null() {
            // Leaving one server can be reported after joining another
            let left = guild.map(|g| json!(g)).unwrap_or_else(|| state["guild_id"].clone());
            if self.voice.get(&user).is_some_and(|v| left.is_null() || v["guild_id"].is_null() || v["guild_id"] == left) {
                self.voice.remove(&user);
            }
            return;
        }
        let mut kept = pick(
            state,
            &["user_id", "guild_id", "channel_id", "session_id", "mute", "deaf", "self_mute", "self_deaf", "self_video", "self_stream", "suppress"],
        );
        if let Some(guild) = guild {
            kept["guild_id"] = json!(guild);
        }
        self.voice.insert(user, kept);
    }

    /// Server -> who owns it.
    pub fn owners(&self) -> Value {
        self.guilds.iter().map(|(id, g)| (id.clone(), g["owner_id"].clone())).collect::<serde_json::Map<_, _>>().into()
    }

    pub fn message_event(&mut self, name: &str, raw: &str) {
        let Ok(d) = serde_json::from_str::<Value>(raw) else { return };
        let (Some(id), Some(channel)) = (text(&d, "id"), text(&d, "channel_id")) else { return };
        match name {
            "MESSAGE_CREATE" => self.keep_message(&channel, &id, raw),
            "MESSAGE_UPDATE" => {
                if let Some(kept) = self.pages.iter_mut().chain(&mut self.messages).find(|m| *m.1 == *id) {
                    let mut old = parse(&kept.2);
                    if let (Some(old), Value::Object(new)) = (old.as_object_mut(), d) {
                        old.extend(new);
                    }
                    kept.2 = old.to_string().into();
                }
            }
            "MESSAGE_DELETE" => self.drop_message(&id),
            _ => {}
        }
    }

    fn keep_message(&mut self, channel: &str, id: &str, raw: &str) {
        self.drop_message(id);
        let (list, most) = if self.opened.iter().any(|c| **c == *channel) { (&mut self.pages, 1000) } else { (&mut self.messages, 5000) };
        if list.len() >= most {
            list.pop_front();
        }
        list.push_back((channel.into(), id.into(), raw.into()));
    }

    fn drop_message(&mut self, id: &str) {
        self.messages.retain(|m| *m.1 != *id);
        self.pages.retain(|m| *m.1 != *id);
    }

    /// Keeps a message that Discord deletes, with these words, in the pages Phoenix loads from now on. None forgets all.
    /// Answers its channel and what is kept of it.
    pub fn keep_gone(&mut self, id: Option<&str>, content: &str) -> Option<(String, String)> {
        let Some(id) = id else {
            self.gone.clear();
            return None;
        };
        let Some((channel, raw)) = self.pages.iter().chain(&self.messages).find(|m| *m.1 == *id).map(|m| (m.0.clone(), m.2.clone())) else { return None };
        let mut message = parse(&raw);
        message["content"] = json!(content);
        self.gone.retain(|m| *m.1 != *id);
        if self.gone.len() >= 500 {
            self.gone.pop_front();
        }
        let raw = message.to_string();
        self.gone.push_back((channel.clone(), id.into(), raw.clone().into()));
        Some((channel.into(), raw))
    }

    /// Lets go of one that `keep_gone` kept.
    pub fn forget_gone(&mut self, id: &str) {
        self.gone.retain(|m| *m.1 != *id);
        self.drop_message(id);
    }

    /// A page of messages with the kept ones back in their places, or None when none belongs there. `saved` answers those of older days, by the range of their ids.
    pub fn with_gone(&self, channel: &str, query: &str, raw: &[u8], saved: impl FnOnce(u64, u64) -> Vec<(u64, String)>) -> Option<String> {
        let asked = |name: &str| query.split('&').filter_map(|part| part.split_once('=')).find(|(key, _)| *key == name).and_then(|(_, value)| value.parse::<u64>().ok());
        let (before, after, around) = (asked("before"), asked("after"), asked("around"));
        let page: Vec<&RawValue> = serde_json::from_slice(raw).ok()?;
        let full = page.len() as u64 >= asked("limit").unwrap_or(50);
        let mut all = page.iter().map(|m| Some((text(&parse(m.get()), "id")?.parse().ok()?, m.get()))).collect::<Option<Vec<(u64, &str)>>>()?;
        let (oldest, newest) = (all.iter().map(|m| m.0).min(), all.iter().map(|m| m.0).max());
        // Past the ends of the page only where Discord had no more to give
        let from = match (after, around, full) {
            (Some(after), ..) => after + 1,
            (None, None, false) => 0,
            _ => oldest?,
        };
        let to = match (before, after, around) {
            (Some(before), ..) => before.saturating_sub(1),
            (None, None, None) => u64::MAX,
            (None, Some(_), None) if !full => u64::MAX,
            _ => newest?,
        };
        let mut there: std::collections::HashSet<u64> = all.iter().map(|m| m.0).collect();
        let had = all.len();
        let saved = if from <= to { saved(from, to) } else { Vec::new() };
        all.extend(self.gone.iter().filter(|m| *m.0 == *channel).filter_map(|m| Some((m.1.parse().ok()?, &*m.2))).filter(|(id, _)| (from..=to).contains(id) && there.insert(*id)));
        all.extend(saved.iter().map(|m| (m.0, &*m.1)).filter(|(id, _)| there.insert(*id)));
        if all.len() == had {
            return None;
        }
        all.sort_by_key(|m| std::cmp::Reverse(m.0));
        Some(format!("[{}]", all.iter().map(|m| m.1).collect::<Vec<_>>().join(",")))
    }

    /// Whether a page of this channel was kept.
    pub fn has_page(&self, channel: &str) -> bool {
        self.opened.iter().any(|c| **c == *channel)
    }

    /// A page of a channel's messages, as Phoenix loaded it.
    pub fn history(&mut self, channel: &str, raw: &[u8]) {
        const OPENED: usize = 12;
        self.opened.retain(|c| **c != *channel);
        if self.opened.len() >= OPENED {
            self.opened.pop_front();
        }
        self.opened.push_back(channel.into());
        for message in serde_json::from_slice::<Vec<&RawValue>>(raw).unwrap_or_default().into_iter().rev() {
            if let Some(id) = text(&parse(message.get()), "id") {
                self.keep_message(channel, &id, message.get());
            }
        }
    }

    pub fn has_channel(&self, id: &str) -> bool {
        self.channels.contains_key(id)
    }

    pub fn query(&self, what: &str, id: &str) -> Value {
        let get = |map: &HashMap<String, Value>| map.get(id).cloned().unwrap_or_default();
        let kept = |map: &HashMap<Box<str>, Box<str>>| map.get(id).map(|text| parse(text)).unwrap_or_default();
        match what {
            "me" => self.me.clone(),
            "session" => json!(self.session_id),
            "active" => json!(self.active),
            "settings" => json!(self.settings),
            // As it was at sign-in
            "guildSettings" => self.guild_settings.as_deref().map(parse).unwrap_or_default(),
            "roles" => self.roles.get(id).map(|(all, mine)| json!({ "all": parse(all), "mine": mine })).unwrap_or_default(),
            // Whether I can see it, as far as is known
            "sees" => json!(self.channels.get(id).is_none_or(|c| self.sees(&parse(c)))),
            // Asked for server after server by every plugin, so the others' are left as text
            "channels" => {
                let of = format!("\"guild_id\":\"{id}\"");
                self.channels.values().filter(|c| id.is_empty() || c.contains(&of)).map(|c| parse(c)).filter(|c| id.is_empty() || c["guild_id"] == json!(id)).collect()
            }
            "message" => self.pages.iter().chain(&self.messages).find(|m| *m.1 == *id).map(|m| parse(&m.2)).unwrap_or_default(),
            "messages" => self.messages.iter().chain(&self.pages).filter(|m| *m.0 == *id).map(|m| parse(&m.2)).collect(),
            "guild" => get(&self.guilds),
            "guilds" => self.guilds.values().cloned().collect(),
            "channel" => kept(&self.channels),
            // Direct messages and group DMs
            "dms" => self.channels.values().filter(|c| !c.contains("\"guild_id\"")).map(|c| parse(c)).filter(|c| c["type"] == 1 || c["type"] == 3).collect(),
            // Channels with something new: what Discord's own "mark as read" sends for them
            "unread" => self.unread().map(|(_, one)| one).collect(),
            // The same by server, without direct messages
            "unreadServers" => {
                let mut all = serde_json::Map::new();
                for (guild, one) in self.unread() {
                    if let Some(list) = guild.as_str().and_then(|id| all.entry(id).or_insert_with(|| json!([])).as_array_mut()) {
                        list.push(one);
                    }
                }
                all.into()
            }
            // Channel -> its newest message
            "lastMessages" => self
                .channels
                .iter()
                .map(|(id, c)| (id.to_string(), parse(c)["last_message_id"].take()))
                .filter(|(_, last)| last.is_string())
                .collect::<serde_json::Map<_, _>>()
                .into(),
            "voice" => get(&self.voice),
            // Everybody in a voice channel, for who would ask channel by channel
            "voiceIn" if id.is_empty() => self.voice.values().filter(|v| v["channel_id"].is_string()).cloned().collect(),
            "voiceIn" => self.voice.values().filter(|v| v["channel_id"] == json!(id)).cloned().collect(),
            "voiceInGuild" => self.voice.values().filter(|v| v["guild_id"] == json!(id)).cloned().collect(),
            "relationship" => json!(self.relationships.get(id).copied().unwrap_or(0)),
            "relationships" => json!(self.relationships),
            "friendSince" => json!(self.since.get(id)),
            "presence" => kept(&self.presences),
            "user" if self.me["id"] == json!(id) => self.me.clone(),
            "user" => kept(&self.users),
            _ => Value::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_new_settings_over_the_old() {
        // status "dnd" in group 11, and developer mode in group 13
        let (old, new) = ("WgcKBQoDZG5kagIQAQ==", "WgcKBQoDZG4x");
        assert_eq!(overlay("", old), old);
        assert_eq!(overlay(old, new), "agIQAVoHCgUKA2RuMQ==");
        assert_eq!(overlay(old, "not base64"), old);
    }

    #[test]
    fn part_of_the_settings_is_not_all_of_them() {
        let (all, part) = ("WgcKBQoDZG5kagIQAQ==", "WgcKBQoDZG4x");
        let update = |proto: &str, partial: bool| json!({ "settings": { "type": 1, "proto": proto }, "partial": partial }).to_string();
        let mut s = State::default();
        s.event("READY", r#"{"session_id":"s","user":{"id":"1"}}"#);
        s.event("USER_SETTINGS_PROTO_UPDATE", &update(part, true));
        assert_eq!(s.query("settings", ""), "");
        s.asked_settings(&json!({ "settings": all }).to_string());
        assert_eq!(s.query("settings", ""), all);
        s.event("USER_SETTINGS_PROTO_UPDATE", &update(part, true));
        assert_eq!(s.query("settings", ""), "agIQAVoHCgUKA2RuMQ==");
        s.asked_settings(&json!({ "settings": all }).to_string());
        assert_eq!(s.query("settings", ""), "agIQAVoHCgUKA2RuMQ==", "what came since is newer");
    }

    #[test]
    fn follows_voice_and_guilds() {
        let mut s = State::default();
        s.event("READY", r#"{"user":{"id":"1","username":"me"},"session_id":"s","guilds":[{"id":"9","properties":{"name":"G"},"channels":[{"id":"5","type":2,"name":"v"}]}],"relationships":[{"id":"2","type":1,"user":{"id":"2","username":"two"}}]}"#);
        assert_eq!(s.query("guild", "9")["name"], "G");
        assert_eq!(s.query("channel", "5")["guild_id"], "9");
        assert_eq!(s.query("relationship", "2"), 1);
        s.event("PASSIVE_UPDATE_V2", r#"{"guild_id":"9","updated_channels":[{"id":"5","last_message_id":"77"}]}"#);
        assert_eq!(s.query("lastMessages", "")["5"], "77");
        assert_eq!(s.query("channel", "5")["name"], "v");
        assert_eq!(s.query("unread", "")[0]["message_id"], "77");
        s.event("MESSAGE_ACK", r#"{"channel_id":"5","message_id":"77"}"#);
        assert_eq!(s.query("unread", ""), json!([]));
        s.event("MESSAGE_CREATE", r#"{"id":"78","channel_id":"5","author":{"id":"2"}}"#);
        assert_eq!(s.query("unread", "").as_array().unwrap().len(), 1);
        s.event("MESSAGE_CREATE", r#"{"id":"79","channel_id":"5","author":{"id":"1"}}"#);
        assert_eq!(s.query("unread", ""), json!([]), "I wrote the newest one");
        assert_eq!(s.query("user", "2")["username"], "two");
        s.event("VOICE_STATE_UPDATE", r#"{"user_id":"2","guild_id":"9","channel_id":"5","self_mute":true}"#);
        assert_eq!(s.query("voiceIn", "5").as_array().unwrap().len(), 1);
        s.event("VOICE_STATE_UPDATE", r#"{"user_id":"2","guild_id":"8","channel_id":null}"#);
        assert_eq!(s.query("voice", "2")["channel_id"], "5", "a late leave from another server");
        s.event("VOICE_STATE_UPDATE", r#"{"user_id":"2","guild_id":"9","channel_id":null}"#);
        assert!(s.query("voice", "2").is_null());
    }

    #[test]
    fn hidden_channels_are_not_unread() {
        let mut s = State::default();
        s.event("READY", r#"{"session_id":"s","user":{"id":"1"},"guilds":[]}"#);
        s.event("GUILD_CREATE", r#"{"id":"9","properties":{"name":"g","owner_id":"2"},"members":[{"user":{"id":"1"},"roles":["7"]}],
            "roles":[{"id":"9","permissions":"1024"},{"id":"7","permissions":"0"}],
            "channels":[{"id":"20","type":0,"last_message_id":"5"},
                {"id":"21","type":0,"last_message_id":"5","permission_overwrites":[{"id":"9","type":0,"deny":"1024","allow":"0"}]},
                {"id":"22","type":0,"last_message_id":"5","permission_overwrites":[{"id":"9","type":0,"deny":"1024","allow":"0"},{"id":"7","type":0,"deny":"0","allow":"1024"}]}],
            "threads":[{"id":"23","type":11,"parent_id":"21","last_message_id":"5"},{"id":"24","type":11,"parent_id":"22","last_message_id":"5"}]}"#);
        let unread = |s: &State| {
            let mut ids: Vec<String> = s.query("unread", "").as_array().unwrap().iter().map(|c| c["channel_id"].as_str().unwrap().to_owned()).collect();
            ids.sort();
            ids
        };
        assert_eq!(unread(&s), ["20", "22", "24"]);
        s.event("GUILD_UPDATE", r#"{"id":"9","name":"g","owner_id":"1"}"#);
        assert_eq!(unread(&s), ["20", "21", "22", "23", "24"], "an owner sees everything");
        s.event("CHANNEL_CREATE", r#"{"id":"30","type":1,"last_message_id":"5"}"#);
        s.acked(br#"{"read_states":[{"channel_id":"20","message_id":"5","read_state_type":0},{"channel_id":"21","message_id":"5","read_state_type":1}]}"#);
        let servers = s.query("unreadServers", "");
        assert_eq!((servers.as_object().unwrap().len(), servers["9"].as_array().unwrap().len()), (1, 4), "{servers}");
    }
}
