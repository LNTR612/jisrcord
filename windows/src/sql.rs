//! An SQLite database of a plugin's own. Nothing in it reaches another file, and nothing runs for long.
use anyhow::{bail, Context, Result};
use rusqlite::hooks::{AuthAction, Authorization};
use rusqlite::limits::Limit;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::time::{Duration, Instant};

const LONGEST: Duration = Duration::from_secs(5);
/// In pages of 4096 bytes: 256 MB.
const PAGES: u32 = 65536;
const ROWS: usize = 10_000;
const BYTES: usize = 8 << 20;

pub fn open(file: &Path) -> Result<Connection> {
    let db = Connection::open(file)?;
    db.busy_timeout(Duration::from_secs(2))?;
    // WAL would leave two more files beside it
    db.execute_batch(&format!("PRAGMA page_size = 4096; PRAGMA max_page_count = {PAGES}; PRAGMA trusted_schema = OFF; PRAGMA foreign_keys = ON;"))?;
    // Another file is reached with ATTACH only, which VACUUM INTO uses too
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, BYTES as i32)?;
    db.authorizer(Some(|ctx: rusqlite::hooks::AuthContext<'_>| match ctx.action {
        AuthAction::Attach { .. } | AuthAction::Detach { .. } => Authorization::Deny,
        AuthAction::Pragma { pragma_name, .. } if !["user_version", "table_info", "table_list", "index_list", "foreign_keys"].contains(&pragma_name) => Authorization::Deny,
        AuthAction::Function { function_name: "load_extension" | "readfile" | "writefile" | "edit" | "fts3_tokenizer" } => Authorization::Deny,
        _ => Authorization::Allow,
    }));
    Ok(db)
}

fn bind(value: &Value) -> Result<Sql> {
    Ok(match value {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer((*b).into()),
        Value::Number(n) => n.as_i64().map(Sql::Integer).or_else(|| n.as_f64().map(Sql::Real)).context("not a number SQLite can keep")?,
        Value::String(s) => Sql::Text(s.clone()),
        // Read back with JSON.parse, or json_extract inside a query
        other => Sql::Text(other.to_string()),
    })
}

fn read(value: ValueRef) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        // JavaScript rounds bigger ones, such as Discord's ids
        ValueRef::Integer(n) if n.unsigned_abs() > 1 << 53 => json!(n.to_string()),
        ValueRef::Integer(n) => json!(n),
        ValueRef::Real(n) => json!(n),
        ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => json!(crate::codec::base64(bytes)),
    }
}

/// `all` answers the rows as objects, `run` how many rows changed, and `exec` runs several statements
/// as one: when one fails, none of them count.
pub fn query(db: &Connection, how: &str, sql: &str, params: &[Value]) -> Result<Value> {
    let until = Instant::now() + LONGEST;
    db.progress_handler(10_000, Some(move || Instant::now() > until));
    let done = answer(db, how, sql, params);
    // What was left open would lock out everything after it
    if !db.is_autocommit() {
        let _ = db.execute_batch("ROLLBACK");
        done?;
        bail!("a transaction has to begin and end in the same jisr.db.exec");
    }
    done
}

fn answer(db: &Connection, how: &str, sql: &str, params: &[Value]) -> Result<Value> {
    let params = params.iter().map(bind).collect::<Result<Vec<_>>>()?;
    match how {
        "exec" => {
            let own = sql.trim_start().get(..5).is_some_and(|word| word.eq_ignore_ascii_case("begin"));
            db.execute_batch(&if own { sql.to_owned() } else { format!("BEGIN;{sql}\n;COMMIT;") })?;
            Ok(Value::Null)
        }
        "run" => {
            let changes = db.execute(sql, rusqlite::params_from_iter(params))?;
            Ok(json!({ "changes": changes, "id": db.last_insert_rowid() }))
        }
        "all" => {
            let mut statement = db.prepare(sql)?;
            let names: Vec<String> = statement.column_names().into_iter().map(str::to_owned).collect();
            let mut rows = statement.query(rusqlite::params_from_iter(params))?;
            let (mut out, mut size) = (Vec::new(), 0);
            while let Some(row) = rows.next()? {
                let mut one = Map::new();
                for (i, name) in names.iter().enumerate() {
                    let value = read(row.get_ref(i)?);
                    size += name.len() + value.as_str().map_or(8, str::len);
                    one.insert(name.clone(), value);
                }
                out.push(Value::Object(one));
                if out.len() > ROWS || size > BYTES {
                    bail!("too many rows at once. Ask for fewer with LIMIT");
                }
            }
            Ok(Value::Array(out))
        }
        _ => bail!("no such call: db.{how}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("jisr-sql-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = open(&dir.join("a.sqlite")).unwrap();
        (dir, db)
    }

    #[test]
    fn keeps_and_answers() {
        let (dir, db) = fresh("keeps");
        query(&db, "exec", "CREATE TABLE t (id TEXT PRIMARY KEY, n, big); CREATE INDEX i ON t (n)", &[]).unwrap();
        let done = query(&db, "run", "INSERT INTO t VALUES (?, ?, ?)", &[json!("a"), json!(1.5), json!(1_234_567_890_123_456_789_i64)]).unwrap();
        assert_eq!(done, json!({ "changes": 1, "id": 1 }));
        assert_eq!(query(&db, "all", "SELECT * FROM t", &[]).unwrap(), json!([{ "id": "a", "n": 1.5, "big": "1234567890123456789" }]));
        // All or nothing
        assert!(query(&db, "exec", "INSERT INTO t VALUES ('b', 1, 1); INSERT INTO t VALUES ('a', 1, 1)", &[]).is_err());
        assert_eq!(query(&db, "all", "SELECT count(*) AS n FROM t", &[]).unwrap(), json!([{ "n": 1 }]));
        assert!(query(&db, "run", "BEGIN", &[]).is_err());
        assert!(query(&db, "run", "INSERT INTO t VALUES ('c', 1, 1)", &[]).is_ok(), "the one left open is gone");
        drop(db); // Windows deletes no file that is open
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stays_in_its_file() {
        let (dir, db) = fresh("stays");
        let other = dir.join("other.sqlite");
        for sql in [format!("ATTACH '{}' AS x", other.display()), format!("VACUUM INTO '{}'", other.display()), "PRAGMA max_page_count = 1000000".into(), "PRAGMA temp_store_directory = '/'".into(), "PRAGMA journal_mode = WAL".into(), "SELECT load_extension('x')".into(), "SELECT readfile('/etc/passwd')".into()] {
            assert!(query(&db, "all", &sql, &[]).is_err(), "{sql}");
            assert!(query(&db, "exec", &sql, &[]).is_err(), "{sql}");
        }
        assert!(!other.exists());
        drop(db); // Windows deletes no file that is open
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stops_what_never_ends() {
        let (dir, db) = fresh("stops");
        let at = Instant::now();
        assert!(query(&db, "all", "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n) SELECT count(*) FROM n", &[]).is_err());
        assert!(at.elapsed() < LONGEST + Duration::from_secs(3));
        assert!(query(&db, "all", "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n LIMIT 20000) SELECT x FROM n", &[]).is_err(), "too many rows");
        assert_eq!(query(&db, "all", "SELECT 1 AS a", &[]).unwrap(), json!([{ "a": 1 }]), "it still works after");
        drop(db); // Windows deletes no file that is open
        std::fs::remove_dir_all(dir).unwrap();
    }
}
