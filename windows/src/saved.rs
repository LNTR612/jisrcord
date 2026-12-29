//! The deleted messages a plugin keeps, in a file of their own among the temporary ones, so they outlive Discord.
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// In pages of 4096 bytes: 256 MB. Past that the oldest go.
const PAGES: u32 = 65536;
/// The most put back into one page of a channel.
const AT_ONCE: usize = 500;

pub struct Saved {
    db: Connection,
}

pub fn file() -> PathBuf {
    std::env::temp_dir().join("Jisr").join("deleted-messages.sqlite")
}

/// The file and the two SQLite works in beside it.
fn files(file: &Path) -> [PathBuf; 3] {
    ["", "-wal", "-shm"].map(|end| {
        let mut name = file.as_os_str().to_owned();
        name.push(end);
        name.into()
    })
}

/// Deletes all of it. Nothing may have it open.
pub fn wipe(file: &Path) -> Result<()> {
    for file in files(file) {
        match std::fs::remove_file(&file) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
    }
    Ok(())
}

fn row(row: &Row) -> rusqlite::Result<(u64, String)> {
    Ok((row.get::<_, i64>(0)? as u64, row.get(1)?))
}

fn number(id: &str) -> i64 {
    id.parse().unwrap_or(0)
}

impl Saved {
    /// One that can't be read, as when Windows cleaned up half of it, starts anew.
    pub fn open(file: &Path) -> Result<Self> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::try_open(file).or_else(|_| {
            wipe(file)?;
            Self::try_open(file)
        })
    }

    fn try_open(file: &Path) -> Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(std::time::Duration::from_secs(1))?;
        // With WAL and NORMAL a write waits for no disk, and what a crash leaves behind can still be read
        db.execute_batch(&format!(
            "PRAGMA page_size = 4096; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA max_page_count = {PAGES};
             CREATE TABLE IF NOT EXISTS gone (account TEXT, id INTEGER, channel TEXT, at INTEGER, raw TEXT, PRIMARY KEY (account, id)) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS there ON gone (account, channel, id);
             CREATE INDEX IF NOT EXISTS late ON gone (at);"
        ))?;
        Ok(Self { db })
    }

    pub fn keep(&self, account: &str, channel: &str, id: &str, at: u64, raw: &str) -> Result<()> {
        let put = || self.db.execute("INSERT OR REPLACE INTO gone VALUES (?, ?, ?, ?, ?)", params![account, number(id), channel, at as i64, raw]);
        match put() {
            Err(err) if err.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) => {
                self.db.execute("DELETE FROM gone WHERE at <= (SELECT at FROM gone ORDER BY at LIMIT 1 OFFSET (SELECT count(*) / 10 FROM gone))", [])?;
                put()?;
            }
            other => drop(other?),
        }
        Ok(())
    }

    /// Those of a channel with ids in this range, the newest first.
    pub fn between(&self, account: &str, channel: &str, from: u64, to: u64) -> Result<Vec<(u64, String)>> {
        let mut all = self.db.prepare_cached("SELECT id, raw FROM gone WHERE account = ? AND channel = ? AND id BETWEEN ? AND ? ORDER BY id DESC LIMIT ?")?;
        let end = |id: u64| i64::try_from(id).unwrap_or(i64::MAX);
        let rows = all.query_map(params![account, channel, end(from), end(to), AT_ONCE as i64], row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn shown(&self, only: &str, values: impl rusqlite::Params) -> Result<Vec<Value>> {
        let mut all = self.db.prepare_cached(&format!("SELECT id, raw, at FROM gone WHERE {only}"))?;
        let rows = all.query_map(values, |r| Ok((row(r)?.1, r.get::<_, i64>(2)?)))?;
        rows.map(|r| {
            let (raw, at) = r?;
            let mut message: Value = serde_json::from_str(&raw)?;
            message["at"] = json!(at);
            Ok(message)
        })
        .collect()
    }

    pub fn get(&self, account: &str, id: &str) -> Result<Value> {
        Ok(self.shown("account = ? AND id = ?", params![account, number(id)])?.pop().unwrap_or_default())
    }

    /// The last ones deleted, of one channel or of all.
    pub fn last(&self, account: &str, channel: &str) -> Result<Value> {
        Ok(Value::Array(if channel.is_empty() {
            self.shown("account = ? ORDER BY at DESC, id DESC LIMIT 100", params![account])?
        } else {
            self.shown("account = ? AND channel = ? ORDER BY at DESC, id DESC LIMIT 100", params![account, channel])?
        }))
    }

    pub fn any(&self, account: &str, channel: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT 1 FROM gone WHERE account = ? AND channel = ? LIMIT 1", params![account, channel], |_| Ok(())).optional()?.is_some())
    }

    pub fn forget(&self, account: &str, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM gone WHERE account = ? AND id = ?", params![account, number(id)])?;
        Ok(())
    }

    pub fn forget_channel(&self, account: &str, channel: &str) -> Result<()> {
        self.db.execute("DELETE FROM gone WHERE account = ? AND channel = ?", params![account, channel])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlives_and_forgets() {
        let dir = std::env::temp_dir().join(format!("jisr-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("a").join("gone.sqlite");
        let db = Saved::open(&file).unwrap();
        for (id, channel) in [("5", "1"), ("1300000000000000001", "1"), ("7", "2")] {
            db.keep("me", channel, id, 10, &json!({ "id": id }).to_string()).unwrap();
        }
        drop(db);
        let db = Saved::open(&file).unwrap();
        let ids = |from, to| db.between("me", "1", from, to).unwrap().into_iter().map(|m| m.0).collect::<Vec<_>>();
        assert_eq!(ids(0, u64::MAX), [1_300_000_000_000_000_001, 5]);
        assert_eq!(ids(0, 5), [5]);
        assert_eq!(db.get("me", "7").unwrap(), json!({ "id": "7", "at": 10 }));
        assert_eq!(db.get("other", "7").unwrap(), Value::Null, "each account has its own");
        assert_eq!(db.last("me", "").unwrap().as_array().unwrap().len(), 3);
        db.forget("me", "5").unwrap();
        assert!(ids(0, 10).is_empty());
        db.forget_channel("me", "1").unwrap();
        assert!(!db.any("me", "1").unwrap() && db.any("me", "2").unwrap());
        drop(db);
        // One that is no database any more
        wipe(&file).unwrap();
        std::fs::write(&file, "x".repeat(9000)).unwrap();
        assert!(!Saved::open(&file).unwrap().any("me", "2").unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
