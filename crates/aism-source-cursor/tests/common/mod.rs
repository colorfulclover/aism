#![allow(dead_code)]
//! Synthetic Cursor data. Every conversation here is invented; the shapes
//! follow the key trees observed in `docs/design/cursor-format.md`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rusqlite::{Connection, params};
use serde_json::{Value, json};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A temporary directory removed on drop (std only).
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aism-cursor-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn cli_root(&self) -> PathBuf {
        self.0.join("dot-cursor")
    }

    pub fn app_root(&self) -> PathBuf {
        self.0.join("app-data")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn field(num: u8, bytes: &[u8]) -> Vec<u8> {
    let mut v = vec![(num << 3) | 2, bytes.len() as u8];
    v.extend_from_slice(bytes);
    v
}

/// What to put into a CLI `store.db`.
pub struct Cli {
    pub id: String,
    pub hash: String,
    pub meta: Value,
    pub messages: Vec<Value>,
    /// Message blobs that the root does not reference.
    pub unreferenced: Vec<Value>,
    /// Extra raw blobs referenced after the messages (id -> bytes) are not
    /// stored: a reference to a missing blob.
    pub dangling_refs: usize,
    /// Write bytes that are not protobuf as the root.
    pub broken_root: bool,
    pub meta_json: Option<Value>,
    pub keep_wal: bool,
}

impl Cli {
    pub fn new(id: &str, messages: Vec<Value>) -> Self {
        Cli {
            id: id.into(),
            hash: "0123456789abcdef0123456789abcdef".into(),
            meta: json!({"name": "", "createdAt": 1_800_000_000_000_i64, "lastUsedModel": "model-meta"}),
            messages,
            unreferenced: vec![],
            dangling_refs: 0,
            broken_root: false,
            meta_json: None,
            keep_wal: false,
        }
    }

    pub fn meta(mut self, v: Value) -> Self {
        for (k, val) in v.as_object().unwrap() {
            self.meta[k] = val.clone();
        }
        self
    }

    /// Writes `<cli>/chats/<hash>/<id>/store.db` (and `meta.json`). With
    /// `keep_wal` the returned connection keeps the log pending.
    pub fn write(&self, cli_root: &Path) -> (PathBuf, Option<Connection>) {
        let dir = cli_root.join("chats").join(&self.hash).join(&self.id);
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("store.db");
        let c = Connection::open(&db).unwrap();
        if self.keep_wal {
            c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
                .unwrap();
        }
        c.execute_batch(
            "CREATE TABLE blobs (id TEXT PRIMARY KEY, data BLOB);
             CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);",
        )
        .unwrap();
        let mut n = 0u64;
        let mut put = |data: &[u8]| -> String {
            n += 1;
            let id = format!("{:064x}", n + 0xa000);
            c.execute("INSERT INTO blobs VALUES (?1, ?2)", params![id, data])
                .unwrap();
            id
        };
        let mut root = Vec::new();
        for m in &self.messages {
            let id = put(m.to_string().as_bytes());
            root.extend(field(1, &unhex(&id)));
        }
        for i in 0..self.dangling_refs {
            root.extend(field(1, &[0xee - i as u8; 32]));
        }
        for m in &self.unreferenced {
            put(m.to_string().as_bytes());
        }
        root.extend(field(3, &[0x77; 32]));
        let root_id = if self.broken_root {
            put(&[0x0b, 0xff])
        } else {
            put(&root)
        };
        let mut meta = self.meta.clone();
        meta["agentId"] = json!(self.id);
        meta["latestRootBlobId"] = json!(root_id);
        c.execute(
            "INSERT INTO meta VALUES ('0', ?1)",
            params![hex(meta.to_string().as_bytes())],
        )
        .unwrap();
        if let Some(j) = &self.meta_json {
            fs::write(dir.join("meta.json"), j.to_string()).unwrap();
        }
        if self.keep_wal {
            (db, Some(c))
        } else {
            (db, None)
        }
    }
}

/// A store without a `blobs` table (observed for 4 of 25 directories).
pub fn empty_cli_store(cli_root: &Path, id: &str) {
    let dir = cli_root.join("chats").join("ffff").join(id);
    fs::create_dir_all(&dir).unwrap();
    drop(Connection::open(dir.join("store.db")).unwrap());
}

pub fn sys(text: &str) -> Value {
    json!({"role": "system", "content": text})
}

pub fn user_blocks(texts: &[&str]) -> Value {
    let content: Vec<Value> = texts
        .iter()
        .map(|t| json!({"type": "text", "text": t}))
        .collect();
    json!({"role": "user", "content": content})
}

pub fn user_query(text: &str) -> Value {
    user_blocks(&[
        "<timestamp>noon</timestamp>",
        &format!("<user_query>\n{text}\n</user_query>"),
    ])
}

pub fn assistant(blocks: Vec<Value>, model: Option<&str>) -> Value {
    let mut m = json!({"role": "assistant", "content": blocks});
    if let Some(model) = model {
        m["providerOptions"] = json!({"cursor": {"modelName": model}});
    }
    m
}

pub fn text(t: &str) -> Value {
    json!({"type": "text", "text": t})
}

pub fn reasoning(t: &str) -> Value {
    json!({"type": "reasoning", "text": t})
}

pub fn tool_call(id: &str, name: &str, args: Value) -> Value {
    json!({"type": "tool-call", "toolCallId": id, "toolName": name, "args": args})
}

pub fn tool_result(id: &str, name: &str, result: Value) -> Value {
    json!({"type": "tool-result", "toolCallId": id, "toolName": name, "result": result})
}

pub fn tool_msg(results: Vec<Value>, is_error: Option<bool>) -> Value {
    let mut m = json!({"role": "tool", "content": results});
    if let Some(e) = is_error {
        m["providerOptions"] = json!({"cursor": {"highLevelToolCallResult": {"isError": e}}});
    }
    m
}

/// The GUI `state.vscdb`, with the tables the adapter reads.
pub struct Gui {
    pub db: PathBuf,
    pub conn: Connection,
    pub app: PathBuf,
}

impl Gui {
    pub fn new(app_root: &Path) -> Self {
        let dir = app_root.join("User").join("globalStorage");
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("state.vscdb");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
             CREATE TABLE composerHeaders (composerId TEXT PRIMARY KEY, workspaceId TEXT);
             CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);",
        )
        .unwrap();
        Gui {
            db,
            conn,
            app: app_root.to_path_buf(),
        }
    }

    pub fn composer(&self, id: &str, v: Value) {
        self.conn
            .execute(
                "INSERT INTO cursorDiskKV VALUES (?1, ?2)",
                params![format!("composerData:{id}"), v.to_string().as_bytes()],
            )
            .unwrap();
    }

    pub fn bubble(&self, cid: &str, bid: &str, v: Value) {
        self.conn
            .execute(
                "INSERT INTO cursorDiskKV VALUES (?1, ?2)",
                params![format!("bubbleId:{cid}:{bid}"), v.to_string().as_bytes()],
            )
            .unwrap();
    }

    pub fn header(&self, id: &str, workspace: &str) {
        self.conn
            .execute(
                "INSERT INTO composerHeaders VALUES (?1, ?2)",
                params![id, workspace],
            )
            .unwrap();
    }

    pub fn workspace_json(&self, workspace: &str, json: &str) {
        let dir = self
            .app
            .join("User")
            .join("workspaceStorage")
            .join(workspace);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("workspace.json"), json).unwrap();
    }

    /// A composer with the given bubbles (id, bubble JSON), in order.
    pub fn conversation(&self, id: &str, extra: Value, bubbles: Vec<(&str, Value)>) {
        let headers: Vec<Value> = bubbles
            .iter()
            .map(|(b, v)| json!({"bubbleId": b, "type": v["type"]}))
            .collect();
        let mut c = json!({"_v": 10, "composerId": id, "createdAt": 1_800_000_000_000_i64,
                           "fullConversationHeadersOnly": headers});
        for (k, v) in extra.as_object().unwrap() {
            c[k] = v.clone();
        }
        self.composer(id, c);
        for (b, v) in bubbles {
            self.bubble(id, b, v);
        }
    }
}

pub fn user_bubble(text: &str, at: Option<&str>) -> Value {
    let mut v = json!({"_v": 3, "type": 1, "text": text});
    if let Some(a) = at {
        v["createdAt"] = json!(a);
    }
    v
}

pub fn assistant_bubble(text: &str, at: Option<&str>) -> Value {
    let mut v = json!({"_v": 3, "type": 2, "text": text});
    if let Some(a) = at {
        v["createdAt"] = json!(a);
    }
    v
}
