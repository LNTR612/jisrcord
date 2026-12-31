//! How fast plugins may act for the account. Each has a pace of its own, all of them share one, and when
//! Discord says to wait, everything it is about waits. What was sent is written down, without ids or tokens.
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// So many at once, then one each so often.
#[derive(Clone, Copy)]
struct Rate(u32, Duration);

/// One a second, as the user chose for both systems: 60 a minute, where there was no limit once.
const CHANGES: Rate = Rate(5, Duration::from_secs(1));
const ALL_CHANGES: Rate = Rate(10, Duration::from_secs(1));
const QUESTIONS: Rate = Rate(10, Duration::from_secs(1));
const ALL_QUESTIONS: Rate = Rate(30, Duration::from_millis(500));
/// Discord closes the connection of who changes their status more than five times in twenty seconds.
const PRESENCE: Rate = Rate(3, Duration::from_secs(6));
const VOICE: Rate = Rate(5, Duration::from_secs(3));
const OTHERS: Rate = Rate(10, Duration::from_secs(1));
/// A plugin that would have to wait longer hears so at once, as Discord would say it.
const DOUBT: Duration = Duration::from_secs(30 * 60);
const LONGEST: Duration = Duration::from_secs(120);
/// The log is begun anew past this, and one before it is kept.
const LOG: u64 = 1 << 20;

#[derive(Default)]
struct Inner {
    /// When each queue would be empty again.
    queues: HashMap<String, Instant>,
    /// What Discord said to leave alone, and until when. "" is everything.
    closed: HashMap<String, Instant>,
    /// How often in a row Discord said so, whatever was asked.
    strikes: u32,
    /// One tries whether Discord takes more again. Until it knows, the others wait.
    trying: bool,
    /// After a stop, when the next of those that waited through it may go.
    resume: Option<Instant>,
    /// The newest presence and voice state that wait for their turn, by op.
    waiting: HashMap<u8, (u64, Value)>,
    /// The number of the newest that was sent, by op.
    sent: HashMap<u8, u64>,
}

pub struct Pace {
    inner: Mutex<Inner>,
    next: AtomicU64,
    file: PathBuf,
}

/// The request without what tells whom it is about.
pub fn masked(path: &str) -> String {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut before = "";
    let steps: Vec<&str> = path
        .split('/')
        .map(|step| {
            let hidden = match before {
                "invites" | "reactions" | "template" | "templates" | "vanity-url" => ":x",
                _ if step.len() >= 15 && step.bytes().all(|b| b.is_ascii_digit()) => ":id",
                _ if step.is_empty() => step,
                _ if path.starts_with("/webhooks/") && step != "webhooks" => ":x",
                _ if step.len() > 32 || step.contains('%') => ":x",
                _ => step,
            };
            before = step;
            hidden
        })
        .collect();
    steps.join("/")
}

/// What Discord counts together: the kind of request, and the server or channel it is in.
fn route(method: &str, path: &str) -> String {
    let id = path.split('/').nth(2).filter(|_| ["/guilds/", "/channels/"].iter().any(|p| path.starts_with(p))).unwrap_or_default();
    format!("{method} {} {id}", masked(path))
}

impl Inner {
    /// Takes a turn in a queue and says how long until it, or None when that is too long. Then no turn is taken.
    fn turn(&mut self, queues: &[(String, Rate)], now: Instant) -> Option<Duration> {
        let wait = queues.iter().map(|(name, Rate(burst, each))| {
            let empty = self.queues.get(name).copied().unwrap_or(now).max(now);
            (empty + *each).saturating_duration_since(now + *each * *burst)
        }).max().unwrap_or_default();
        if wait > LONGEST {
            return None;
        }
        for (name, Rate(_, each)) in queues {
            let empty = self.queues.get(name).copied().unwrap_or(now).max(now);
            self.queues.insert(name.clone(), empty + *each);
        }
        Some(wait)
    }

    fn closed(&mut self, route: &str, now: Instant) -> Duration {
        self.closed.retain(|_, until| *until > now);
        ["", route].iter().filter_map(|name| self.closed.get(*name)).max().map_or(Duration::ZERO, |until| *until - now)
    }

    /// Takes in what Discord said: how much more it takes, and whether it doubts the account.
    fn heard(&mut self, route: &str, answer: &Value, now: Instant) {
        let number = |name: &str| answer["headers"][name].as_str().and_then(|v| v.parse::<f64>().ok()).filter(|n| n.is_finite());
        if doubted(answer) {
            // Going on by itself is the worst an account can do now
            self.closed.insert(String::new(), now + DOUBT);
            return;
        }
        if answer["status"] == json!(429) {
            // Each time in a row twice as long, as going on just when it opens is what brought it here
            self.strikes += 1;
            let wait = Duration::from_secs_f64((number("retry-after").unwrap_or(5.0).max(1.0) * f64::from(1_u32 << (self.strikes - 1).min(6))).min(86400.0));
            // It counts the account, so everything waits, and not only what asked the same. One told to wait a little
            // does not cut a longer wait short
            let until = self.closed.get("").copied().map_or(now + wait, |was| was.max(now + wait));
            self.closed.insert(String::new(), until);
            return;
        }
        if self.strikes > 0 {
            self.resume = Some(now + ALL_CHANGES.1);
        }
        self.strikes = 0;
        if number("x-ratelimit-remaining") == Some(0.0) {
            let wait = Duration::from_secs_f64(number("x-ratelimit-reset-after").unwrap_or(1.0).clamp(0.0, 3600.0));
            self.closed.insert(route.to_owned(), now + wait);
        }
    }
}

fn refusal(wait: Duration) -> Value {
    let secs = wait.as_secs().max(1);
    json!({ "status": 429, "ok": false, "headers": { "retry-after": secs.to_string() }, "text": json!({ "message": "Jisr holds this back: too much at once", "retry_after": secs }).to_string() })
}

/// Whether Discord asks who is there: a captcha, or to verify the account. Only the user can answer that, and nothing
/// of it is answered here.
pub fn doubted(answer: &Value) -> bool {
    let text = || answer["text"].as_str().and_then(|text| serde_json::from_str::<Value>(text).ok()).unwrap_or_default();
    match answer["status"].as_u64() {
        Some(400 | 403) => { let said = text(); !said["captcha_key"].is_null() || said["code"] == json!(40002) }
        _ => false,
    }
}

/// The one that tries. However that ends, another may after it.
struct First<'a>(&'a Pace);

impl Drop for First<'_> {
    fn drop(&mut self) {
        self.0.inner.lock().unwrap_or_else(|e| e.into_inner()).trying = false;
    }
}

impl Pace {
    pub fn new(file: PathBuf) -> Self {
        Self { inner: Mutex::default(), next: AtomicU64::new(1), file }
    }

    /// Asks Discord when it is `who`'s turn. `ask` is called for each try, and answers None once it no longer matters.
    pub async fn ask<F>(&self, who: &str, method: &str, path: &str, mut ask: impl FnMut() -> Result<Option<F>>) -> Result<Value>
    where
        F: Future<Output = Result<Value>>,
    {
        let (route, began) = (route(method, path), Instant::now());
        let queues = if method == "GET" {
            [(format!("get {who}"), QUESTIONS), ("get".to_owned(), ALL_QUESTIONS)]
        } else {
            [(format!("do {who}"), CHANGES), ("do".to_owned(), ALL_CHANGES)]
        };
        for last in [false, true] {
            let now = Instant::now();
            let wait = {
                let mut inner = self.inner.lock().unwrap();
                let closed = inner.closed(&route, now);
                if closed > LONGEST { Err(closed) } else { inner.turn(&queues, now).map(|wait| wait.max(closed)).ok_or(LONGEST) }
            };
            let wait = match wait {
                Ok(wait) => wait,
                Err(wait) => {
                    self.note(who, &format!("{method} {}", masked(path)), "held back");
                    return Ok(refusal(wait));
                }
            };
            tokio::time::sleep(wait).await;
            // Others may have been told to stop meanwhile
            let mut held = false;
            let _first = loop {
                let closed = {
                    let mut inner = self.inner.lock().unwrap();
                    let now = Instant::now();
                    held |= inner.strikes > 0;
                    match inner.closed(&route, now) {
                        // Their turns came while everything stood still, so they line up anew
                        open if open.is_zero() && inner.strikes == 0 => match inner.resume.filter(|at| held || *at + ALL_CHANGES.1 > now) {
                            Some(at) if at > now => at - now,
                            Some(_) => {
                                inner.resume = Some(now + if method == "GET" { ALL_QUESTIONS.1 } else { ALL_CHANGES.1 });
                                break None;
                            }
                            None => break None,
                        },
                        // All who waited would go at once, and be turned away at once
                        open if open.is_zero() && !inner.trying => {
                            inner.trying = true;
                            break Some(First(self));
                        }
                        open if open.is_zero() => Duration::from_millis(100),
                        closed => closed,
                    }
                };
                if closed > LONGEST || began.elapsed() > LONGEST * 2 {
                    self.note(who, &format!("{method} {}", masked(path)), "held back");
                    return Ok(refusal(closed));
                }
                tokio::time::sleep(closed).await;
            };
            let Some(request) = ask()? else { anyhow::bail!("the account changed while this waited") };
            let answer = request.await?;
            self.inner.lock().unwrap().heard(&route, &answer, Instant::now());
            self.note(who, &format!("{method} {}", masked(path)), &format!("{} after {:.1} s", answer["status"], began.elapsed().as_secs_f32()));
            if answer["status"] != json!(429) || last {
                return Ok(answer);
            }
        }
        unreachable!("the second try answers")
    }

    /// Which one it is, taken when a plugin asks: what comes after may overtake it.
    pub fn number(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// Sends a gateway message when it is its turn. Of presence and voice only the newest counts, so an older one that
    /// still waits is dropped.
    pub async fn send(&self, who: &str, number: u64, op: u8, data: Value, send: impl FnOnce(Value)) {
        let newest = op == 3 || op == 4;
        let (name, rate) = match op {
            3 => ("op 3".to_owned(), PRESENCE),
            4 => ("op 4".to_owned(), VOICE),
            _ => (format!("op {op}"), OTHERS),
        };
        let wait = {
            let mut inner = self.inner.lock().unwrap();
            if newest {
                if inner.sent.get(&op).is_some_and(|sent| *sent > number) {
                    return;
                }
                if let Some(waiting) = inner.waiting.get_mut(&op) {
                    if waiting.0 < number {
                        *waiting = (number, data);
                    }
                    return;
                }
            }
            let Some(wait) = inner.turn(&[(name.clone(), rate)], Instant::now()) else { return self.note(who, &name, "held back") };
            if newest && wait.is_zero() {
                inner.sent.insert(op, number);
            } else if newest {
                inner.waiting.insert(op, (number, data.clone()));
            }
            wait
        };
        let mut data = data;
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
            if newest {
                // Gone when the user did something themselves meanwhile
                let last = {
                    let mut inner = self.inner.lock().unwrap();
                    let last = inner.waiting.remove(&op);
                    if let Some((number, _)) = &last {
                        inner.sent.insert(op, *number);
                    }
                    last
                };
                let Some((_, last)) = last else { return self.note(who, &name, "no longer needed") };
                data = last;
            }
        }
        self.note(who, &name, &format!("sent after {:.1} s", wait.as_secs_f32()));
        send(data);
    }

    /// The user's own Discord sent one: whatever a plugin still wanted to say before it is out of date.
    pub fn overtaken(&self, op: u8) {
        let mut inner = self.inner.lock().unwrap();
        inner.waiting.remove(&op);
        inner.sent.insert(op, self.number());
    }

    /// Another account is in front, so nothing that waits is for it.
    pub fn forget(&self) {
        self.inner.lock().unwrap().waiting.clear();
    }

    pub fn note(&self, who: &str, what: &str, how: &str) {
        use std::io::Write;
        let _one = LOGGING.lock().unwrap_or_else(|e| e.into_inner());
        if std::fs::metadata(&self.file).is_ok_and(|all| all.len() > LOG) {
            let _ = std::fs::rename(&self.file, self.file.with_extension("old.log"));
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.file) {
            let _ = writeln!(file, "{} {who}: {what}: {how}", &crate::gateway::timestamp()[..19]);
        }
    }
}

static LOGGING: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_at_once_then_one_by_one() {
        let (mut inner, now) = (Inner::default(), Instant::now());
        let mut turn = |who: &str, at: u64| inner.turn(&[(who.to_owned(), CHANGES), ("all".into(), ALL_CHANGES)], now + Duration::from_secs(at)).map(|w| w.as_secs());
        assert_eq!((0..7).map(|_| turn("a", 0)).collect::<Vec<_>>(), [Some(0), Some(0), Some(0), Some(0), Some(0), Some(1), Some(2)]);
        // Another has its own, until all of them together are too many
        assert_eq!((0..5).map(|_| turn("b", 0)).collect::<Vec<_>>(), [Some(0), Some(0), Some(0), Some(1), Some(2)]);
        assert_eq!(turn("a", 600), Some(0), "a rest gives all of it back");
        let waits: Vec<_> = (0..400).map_while(|_| turn("c", 900)).collect();
        assert!((120..130).contains(&waits.len()) && *waits.last().unwrap() <= 120 && turn("c", 900).is_none(), "and nobody waits forever: {}", waits.len());
    }

    #[test]
    fn leaves_an_account_alone_that_discord_doubts() {
        let (mut inner, now) = (Inner::default(), Instant::now());
        inner.heard("r", &json!({ "status": 403, "headers": {}, "text": "{\"code\": 50013}" }), now);
        assert!(inner.closed("r", now).is_zero(), "only a missing permission");
        inner.heard("r", &json!({ "status": 400, "headers": {}, "text": "{\"captcha_key\": [\"captcha-required\"]}" }), now);
        assert_eq!(inner.closed("GET /x ", now).as_secs(), 1800);
    }

    #[test]
    fn stops_where_discord_says() {
        let (mut inner, now) = (Inner::default(), Instant::now());
        let (here, there) = (route("PATCH", "/guilds/100000000000000001/members/5"), route("PATCH", "/guilds/100000000000000002/members/5"));
        let told = |wait: &str| json!({ "status": 429, "headers": { "retry-after": wait, "x-ratelimit-bucket": "b" } });
        inner.heard(&here, &told("600"), now);
        assert_eq!([&here, &there, "GET /x "].map(|route| inner.closed(route, now).as_secs()), [600; 3], "everything stops, and for all of it");
        inner.heard(&there, &told("20"), now);
        assert_eq!(inner.closed(&here, now).as_secs(), 600, "a shorter one does not end it");
        assert!(inner.closed(&here, now + Duration::from_secs(601)).is_zero());
        let now = now + Duration::from_secs(601);
        inner.heard("r", &json!({ "status": 200, "headers": { "x-ratelimit-remaining": "0", "x-ratelimit-reset-after": "2.5" } }), now + Duration::from_secs(99));
        assert_eq!(inner.closed("r", now + Duration::from_secs(99)).as_millis(), 2500);
        let again = json!({ "status": 429, "headers": { "retry-after": "5" } });
        inner.strikes = 0;
        let mut at = 0;
        let mut twice = |answer: &Value| { inner.closed.clear(); at += 1; inner.heard(["s", "t"][at % 2], answer, now); inner.closed("s", now).as_secs() };
        assert_eq!([twice(&again), twice(&again), twice(&again), twice(&json!({ "status": 204, "headers": {} })), twice(&again)], [5, 10, 20, 0, 5]);
    }

    #[test]
    fn writes_down_nobody() {
        assert_eq!(masked("/guilds/123456789012345678/members/123456789012345679?x=1"), "/guilds/:id/members/:id");
        assert_eq!(masked("/invites/AbCd"), "/invites/:x");
        assert_eq!(masked("/webhooks/123456789012345678/secret"), "/webhooks/:id/:x");
        assert_eq!(masked("/users/@me/settings-proto/1"), "/users/@me/settings-proto/1");
    }
}
