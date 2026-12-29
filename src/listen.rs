//! Reads the log Phoenix writes. Every few seconds it has the voice statistics, with how many audio
//! packets came from each person. Discord's "speaking" signal can't tell who is sending sound: it is
//! sent when somebody connects, and not each time they talk.
use crate::plugins::Host;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const STATS: &str = "libdiscord_voice::rust_engine::stats";

pub fn file() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let state = state.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    state.join("discord-phoenix/logs/discord-desktop.log")
}

/// Where in the log it is, and a line that is not finished yet.
#[derive(Default)]
pub struct Tail {
    at: Option<u64>,
    held: Vec<u8>,
}

impl Tail {
    /// The lines written since the last call. The first call gives those in the last `back` bytes.
    pub fn read(&mut self, back: u64) -> Vec<String> {
        const MOST: u64 = 8 << 20;
        let Ok(mut log) = std::fs::File::open(file()) else { return Vec::new() };
        let len = log.metadata().map(|m| m.len()).unwrap_or(0);
        // A shorter file is a new one
        let from = self.at.map_or(len.saturating_sub(back), |at| if at > len { 0 } else { at });
        let mut cut = self.at.is_none() && from > 0 && back > 0;
        if self.at != Some(from) {
            self.held.clear();
        }
        let mut fresh = Vec::new();
        if log.seek(SeekFrom::Start(from)).is_err() || log.take(MOST).read_to_end(&mut fresh).is_err() {
            return Vec::new();
        }
        self.at = Some(from + fresh.len() as u64);
        self.held.extend(fresh);
        let Some(end) = self.held.iter().rposition(|b| *b == b'\n') else { return Vec::new() };
        let lines: Vec<u8> = self.held.drain(..=end).collect();
        // The first one can start in its middle
        lines.split(|b| *b == b'\n').filter(|_| !std::mem::take(&mut cut)).filter(|l| !l.is_empty()).map(|l| String::from_utf8_lossy(l).into_owned()).collect()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// JSON that ends too early, as Phoenix cuts a text at 16384 bytes: what is whole in it.
fn mend(text: &str) -> Option<Value> {
    if let Ok(whole) = serde_json::from_str(text) {
        return Some(whole);
    }
    let (mut open, mut safe, mut quoted, mut skip) = (Vec::new(), None, false, false);
    for (i, b) in text.bytes().enumerate() {
        if std::mem::take(&mut skip) {
            continue;
        }
        match b {
            b'\\' if quoted => skip = true,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'{' => open.push('}'),
            b'[' => open.push(']'),
            b'}' | b']' => drop(open.pop()),
            // All before a comma is whole
            b',' => safe = Some((i, open.clone())),
            _ => {}
        }
    }
    let (end, open) = safe?;
    serde_json::from_str(&(text[..end].to_owned() + &open.iter().rev().collect::<String>())).ok()
}

/// The voice statistics in an entry of the log, if that is what it is.
pub fn stats(entry: &Value) -> Option<Value> {
    (entry["target"] == STATS).then(|| mend(entry["message"].as_str()?)).flatten()
}

/// Whether these are of a call, and not of a stream: only a call sends the user's voice.
pub fn is_call(stats: &Value) -> bool {
    stats["outbound"]["audio"]["packetsEncoded"].is_number() || stats["details"]["processing"]["enabled"] == true
}

pub fn id(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string()))
}

/// `{ channel, call, users: [{ user_id, packets }] }`. With people in a call the text is long, and `channel` is
/// mostly in the part that was cut off.
fn heard(line: &str) -> Option<Value> {
    if !line.contains(STATS) {
        return None;
    }
    let stats = stats(&serde_json::from_str(line).ok()?)?;
    let users: Vec<Value> = stats["inbound"]
        .as_array()?
        .iter()
        .filter_map(|u| Some(json!({ "user_id": id(&u["userId"])?, "packets": u["audio"]["packetsReceived"].as_u64()? })))
        .collect();
    Some(json!({ "channel": id(&stats["details"]["daveGroupId"]), "call": is_call(&stats), "users": users }))
}

/// Follows the log for as long as a plugin asks for `VOICE_AUDIO`.
pub async fn follow(host: Arc<Host>) {
    let mut tail = Tail::default();
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if !host.wants_event("VOICE_AUDIO") {
            tail.reset();
            continue;
        }
        for data in tail.read(0).iter().filter_map(|line| heard(line)) {
            if host.hub.in_call() {
                host.notify("VOICE_AUDIO", data.to_string());
            }
        }
    }
}

#[test]
fn reads_a_line() {
    let line = |message: &str| json!({ "v": 1, "level": "INFO", "target": STATS, "message": message, "fields": {} }).to_string();
    let whole = r#"{"engine":"rust","inbound":[{"userId":"7","packetsReceived":9,"audio":{"packetsReceived":5}},{"userId":"8"}],"details":{"daveGroupId":"42"}}"#;
    assert_eq!(heard(&line(whole)).unwrap(), json!({ "channel": "42", "call": false, "users": [{ "user_id": "7", "packets": 5 }] }));
    let cut = r#"{"outbound":{"audio":{"packetsEncoded":3}},"inbound":[{"userId":7,"audio":{"packetsReceived":5}}],"details":{"a":"x, \"{","daveGr"#;
    assert_eq!(heard(&line(cut)).unwrap(), json!({ "channel": null, "call": true, "users": [{ "user_id": "7", "packets": 5 }] }));
    assert!(heard("nothing").is_none() && heard(&line("{")).is_none());
}
