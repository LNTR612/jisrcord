//! What Jisr remembers about the session, so plugins can ask without keeping copies.
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    pub me: Value,
    pub session_id: String,
    guilds: HashMap<String, Value>,
    channels: HashMap<String, Value>,
    relationships: HashMap<String, i64>,
    voice: HashMap<String, Value>,
    users: HashMap<String, Value>,
}

#[derive(Deserialize)]
struct Ready {
    user: Value,
    session_id: String,
    #[serde(default)]
    guilds: Vec<Value>,
    #[serde(default)]
    private_channels: Vec<Value>,
    #[serde(default)]
    relationships: Vec<Value>,
    #[serde(default)]
    users: Vec<Value>,
}

/// Events `State::event` reads.
pub const EVENTS: &[&str] = &[
    "READY", "READY_SUPPLEMENTAL", "GUILD_CREATE", "GUILD_UPDATE", "GUILD_DELETE", "CHANNEL_CREATE", "CHANNEL_UPDATE",
    "CHANNEL_DELETE", "THREAD_CREATE", "RELATIONSHIP_ADD", "RELATIONSHIP_UPDATE", "RELATIONSHIP_REMOVE",
    "VOICE_STATE_UPDATE", "VOICE_STATE_UPDATE_BATCH", "USER_UPDATE",
];

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn pick(value: &Value, keys: &[&str]) -> Value {
    keys.iter().filter_map(|k| Some(((*k).to_owned(), value.get(*k)?.clone()))).collect::<serde_json::Map<_, _>>().into()
}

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
        let Ok(d) = serde_json::from_str::<Value>(raw) else { return };
        let id = text(&d, "id");
        match name {
            "READY_SUPPLEMENTAL" => {
                for guild in d["guilds"].as_array().into_iter().flatten() {
                    self.voice_states(guild.get("voice_states"), text(guild, "id"));
                }
            }
            "GUILD_CREATE" | "GUILD_UPDATE" => self.guild(&d),
            "GUILD_DELETE" if d["unavailable"] != json!(true) => {
                if let Some(id) = id {
                    self.guilds.remove(&id);
                    self.channels.retain(|_, c| c["guild_id"] != json!(id));
                    self.voice.retain(|_, v| v["guild_id"] != json!(id));
                }
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "THREAD_CREATE" => self.channel(&d, None),
            "CHANNEL_DELETE" => drop(id.and_then(|id| self.channels.remove(&id))),
            "RELATIONSHIP_ADD" | "RELATIONSHIP_UPDATE" => {
                if let (Some(id), Some(kind)) = (id, d["type"].as_i64()) {
                    self.relationships.insert(id, kind);
                }
                self.user(&d["user"]);
            }
            "RELATIONSHIP_REMOVE" => drop(id.and_then(|id| self.relationships.remove(&id))),
            "VOICE_STATE_UPDATE" => self.voice_state(&d, None),
            "VOICE_STATE_UPDATE_BATCH" => self.voice_states(d.get("voice_states"), text(&d, "guild_id")),
            "USER_UPDATE" if d["id"] == self.me["id"] => self.me = d,
            _ => {}
        }
    }

    fn ready(&mut self, ready: Ready) {
        *self = Self { me: ready.user, session_id: ready.session_id, ..Self::default() };
        ready.users.iter().for_each(|u| self.user(u));
        ready.guilds.iter().for_each(|g| self.guild(g));
        ready.private_channels.iter().for_each(|c| self.channel(c, None));
        for r in &ready.relationships {
            if let (Some(id), Some(kind)) = (text(r, "id"), r["type"].as_i64()) {
                self.relationships.insert(id, kind);
            }
            self.user(&r["user"]);
        }
    }

    fn user(&mut self, user: &Value) {
        if let (Some(id), true) = (text(user, "id"), user["username"].is_string()) {
            self.users.insert(id, pick(user, USER));
        }
    }

    fn guild(&mut self, guild: &Value) {
        let Some(id) = text(guild, "id") else { return };
        // Newer sessions put name and owner under `properties`
        let source = if guild["properties"].is_object() { &guild["properties"] } else { guild };
        if source["name"].is_string() {
            let mut kept = pick(source, &["name", "icon", "owner_id"]);
            kept["id"] = json!(id);
            self.guilds.insert(id.clone(), kept);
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
        let mut kept = pick(channel, &["id", "guild_id", "name", "type", "parent_id", "recipient_ids", "recipients", "nsfw", "user_limit"]);
        if let Some(guild) = guild {
            kept["guild_id"] = json!(guild);
        }
        self.channels.insert(id, kept);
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

    pub fn query(&self, what: &str, id: &str) -> Value {
        let get = |map: &HashMap<String, Value>| map.get(id).cloned().unwrap_or_default();
        match what {
            "me" => self.me.clone(),
            "session" => json!(self.session_id),
            "guild" => get(&self.guilds),
            "guilds" => self.guilds.values().cloned().collect(),
            "channel" => get(&self.channels),
            "voice" => get(&self.voice),
            "voiceIn" => self.voice.values().filter(|v| v["channel_id"] == json!(id)).cloned().collect(),
            "voiceInGuild" => self.voice.values().filter(|v| v["guild_id"] == json!(id)).cloned().collect(),
            "relationship" => json!(self.relationships.get(id).copied().unwrap_or(0)),
            "relationships" => json!(self.relationships),
            "user" if self.me["id"] == json!(id) => self.me.clone(),
            "user" => get(&self.users),
            _ => Value::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_voice_and_guilds() {
        let mut s = State::default();
        s.event("READY", r#"{"user":{"id":"1","username":"me"},"session_id":"s","guilds":[{"id":"9","properties":{"name":"G"},"channels":[{"id":"5","type":2,"name":"v"}]}],"relationships":[{"id":"2","type":1,"user":{"id":"2","username":"two"}}]}"#);
        assert_eq!(s.query("guild", "9")["name"], "G");
        assert_eq!(s.query("channel", "5")["guild_id"], "9");
        assert_eq!(s.query("relationship", "2"), 1);
        assert_eq!(s.query("user", "2")["username"], "two");
        s.event("VOICE_STATE_UPDATE", r#"{"user_id":"2","guild_id":"9","channel_id":"5","self_mute":true}"#);
        assert_eq!(s.query("voiceIn", "5").as_array().unwrap().len(), 1);
        s.event("VOICE_STATE_UPDATE", r#"{"user_id":"2","guild_id":"8","channel_id":null}"#);
        assert_eq!(s.query("voice", "2")["channel_id"], "5", "a late leave from another server");
        s.event("VOICE_STATE_UPDATE", r#"{"user_id":"2","guild_id":"9","channel_id":null}"#);
        assert!(s.query("voice", "2").is_null());
    }
}
