//! What the Debug Dev page shows: the plugins, their log, Phoenix's problems, and the sound. The page
//! only reads. Nothing in it signs anybody in, and settings are left out as they can be private.
use crate::listen::{self, Tail};
use crate::plugins::Host;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

/// How far back it reads Phoenix's log when the page opens.
const BACK: u64 = 4 << 20;
const PROBLEMS: usize = 200;
/// Lines of Phoenix's log kept, and the most the page gets at once.
const LINES: usize = 3000;

#[derive(Default)]
pub struct Debug(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    tail: Tail,
    problems: VecDeque<Value>,
    /// Every line, numbered, so the page only asks for those it does not have.
    lines: VecDeque<Value>,
    last: u64,
    /// The last statistics of each connection.
    voice: BTreeMap<u64, Value>,
    capture: Value,
}

/// `key=value` for what a line says besides its text.
fn fields(entry: &Value, most: usize) -> String {
    let all = entry["fields"].as_object().into_iter().flatten().map(|(k, v)| format!("{k}={}", v.as_str().map_or_else(|| v.to_string(), str::to_owned))).collect::<Vec<_>>().join(" ");
    all.chars().take(most).collect()
}

impl Seen {
    fn keep(&mut self, entry: &Value) {
        let text: String = entry["message"].as_str().unwrap_or_default().chars().take(600).collect();
        self.last += 1;
        self.lines.push_back(json!({ "n": self.last, "at": entry["timestamp"], "level": entry["level"], "target": entry["target"], "text": text, "more": fields(entry, 400) }));
        if self.lines.len() > LINES {
            self.lines.pop_front();
        }
    }

    fn take(&mut self, line: &str) {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { return };
        self.keep(&entry);
        if let Some(stats) = listen::stats(&entry) {
            let id = stats["details"]["connectionId"].as_u64().unwrap_or(0);
            self.voice.insert(id, sound(&stats, &entry["timestamp"]));
            while self.voice.len() > 6 {
                let oldest = self.voice.iter().min_by_key(|(_, v)| v["at"].as_str().unwrap_or_default().to_owned()).map(|(id, _)| *id);
                self.voice.remove(&oldest.unwrap_or(0));
            }
            return;
        }
        let message = entry["message"].as_str().unwrap_or_default();
        if message.starts_with("capture chain: built") {
            self.capture = json!({ "at": entry["timestamp"], "channels": some(&entry["fields"]["chain_channels"]), "rate": some(&entry["fields"]["chain_rate_hz"]) });
        }
        if entry["level"] != "WARN" && entry["level"] != "ERROR" {
            return;
        }
        // The same one over and over is one line with a count
        let same = self.problems.iter().position(|p| p["target"] == entry["target"] && p["text"] == entry["message"]);
        let count = same.and_then(|at| self.problems.remove(at)).and_then(|p| p["count"].as_u64()).unwrap_or(0) + 1;
        let more = fields(&entry, 1500);
        self.problems.push_back(json!({ "at": entry["timestamp"], "level": entry["level"], "target": entry["target"], "text": message, "more": more, "count": count }));
        if self.problems.len() > PROBLEMS {
            self.problems.pop_front();
        }
    }
}

/// `Some(2)`, as Phoenix writes a number it may not have.
fn some(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim_start_matches("Some(").trim_end_matches(')').parse().ok())
}

/// The part of the statistics that says how the sound is doing.
fn sound(stats: &Value, at: &Value) -> Value {
    let (out, details, chain) = (&stats["outbound"]["audio"], &stats["details"], &stats["details"]["processing"]);
    let people: Vec<Value> = stats["inbound"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|u| {
            let a = &u["audio"];
            json!({ "id": listen::id(&u["userId"]), "packets": a["packetsReceived"], "lost": a["packetsLost"], "jitter": a["jitter"], "delay": a["delayEstimate"], "undecrypted": a["decryptFailureCount"] })
        })
        .collect();
    json!({
        "at": at, "call": listen::is_call(stats), "state": details["state"], "ping": stats["transport"]["ping"],
        "microphone": details["captureDevice"], "speaker": details["renderDevice"], "failures": [details["captureDeviceHealth"]["failures"], details["renderDeviceHealth"]["failures"]],
        "codec": out["codecName"], "bitrate": out["mediaBitrate"], "wanted": out["targetMediaBitrate"], "rate": out["currentSampleRate"], "speaking": out["speaking"],
        "sent": out["packetsSent"], "lost": out["packetsLost"], "jitter": out["jitter"], "undelivered": details["sendErrors"],
        "processing": { "echo": chain["echoCancellation"], "noise": chain["noiseSuppression"], "gain": chain["automaticGainControl"], "gainDb": chain["agcGainDb"], "lowCut": chain["highPassFilter"], "krisp": chain["krisp"], "errors": chain["chainErrors"] },
        "people": people,
    })
}

/// Memory in bytes and processor time in milliseconds, of one process.
fn usage(pid: i32) -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let part: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    // SAFETY: these only answer with numbers
    let (tick, page) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK) as u64, libc::sysconf(libc::_SC_PAGESIZE) as u64) };
    let time = part.get(11)?.parse::<u64>().ok()? + part.get(12)?.parse::<u64>().ok()?;
    Some((part.get(21)?.parse::<u64>().ok()? * page, time * 1000 / tick.max(1)))
}

fn total(pids: impl Iterator<Item = i32>) -> Value {
    let all: Vec<_> = pids.filter_map(usage).collect();
    json!({ "memory": all.iter().map(|u| u.0).sum::<u64>(), "time": all.iter().map(|u| u.1).sum::<u64>() })
}

impl Debug {
    /// `since` is the number of the last line of Phoenix's log the page has.
    pub fn data(&self, host: &Host, since: u64) -> Value {
        let mut state = host.overview();
        let mut seen = self.0.lock().unwrap();
        for line in seen.tail.read(BACK) {
            seen.take(&line);
        }
        let lines: Vec<Value> = seen.lines.iter().filter(|l| l["n"].as_u64() > Some(since)).cloned().collect();
        let (mut voice, problems, capture) = (seen.voice.values().cloned().collect::<Vec<_>>(), seen.problems.clone(), seen.capture.clone());
        drop(seen);
        for who in voice.iter_mut().flat_map(|v| v["people"].as_array_mut().into_iter().flatten()) {
            let user = host.hub.state.lock().unwrap().query("user", who["id"].as_str().unwrap_or_default());
            who["name"] = json!(user["global_name"].as_str().or(user["username"].as_str()));
        }
        let plugins: Vec<Value> = state["plugins"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                let many = |key: &str| p[key].as_array().map_or(0, Vec::len);
                json!({ "id": p["id"], "name": p["name"], "version": p["version"], "user": p["user"], "on": p["on"], "running": p["running"], "error": p["error"], "permissions": p["permissions"], "buttons": many("buttons"), "commands": many("commands") })
            })
            .collect();
        let mark = std::process::id().to_string();
        state = json!({
            "version": state["version"], "arabic": state["arabic"], "connected": state["connected"], "stereo": state["stereo"], "pages": state["pages"],
            "restart": state["restart"], "asks": state["asks"], "libraries": host.natives().as_array().map_or(0, Vec::len),
            "plugins": plugins, "log": host.whole_log(), "refusals": host.refusals(), "lines": lines, "problems": problems, "voice": voice, "capture": capture,
            "usage": { "jisr": total(std::iter::once(std::process::id() as i32)), "discord": total(crate::running(&mark).filter(|(_, ours)| *ours).map(|(pid, _)| pid)) },
        });
        // A plugin may have written anything
        self.clean(host, state)
    }

    fn clean(&self, host: &Host, mut data: Value) -> Value {
        for list in ["log", "problems", "lines", "refusals"] {
            for line in data[list].as_array_mut().into_iter().flatten() {
                if host.hub.no_token(&line.to_string()).is_err() {
                    line["text"] = json!("(hidden by Jisr: it had an account's token)");
                    line["more"] = json!("");
                }
            }
        }
        data
    }
}
