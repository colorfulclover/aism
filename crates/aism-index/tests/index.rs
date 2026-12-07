use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use aism_core::{
    Block, Collected, Error, Message, Result, Role, Session, SessionId, SessionSource,
    SessionSummary, Timestamp, WarningCode,
};
use aism_index::{Index, Query};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aism-index-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn db(&self) -> PathBuf {
        self.0.join("data").join("index.db")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A source that lives in memory and can be made to fail.
#[derive(Default)]
struct Fake {
    sessions: RefCell<Vec<Session>>,
    fail_list: Cell<bool>,
    fail_load: RefCell<HashSet<String>>,
    loads: Cell<usize>,
}

impl Fake {
    fn with(sessions: Vec<Session>) -> Self {
        Fake {
            sessions: RefCell::new(sessions),
            ..Default::default()
        }
    }
}

impl SessionSource for Fake {
    fn name(&self) -> &str {
        "fake"
    }
    fn list(&self) -> Result<Collected<Vec<SessionSummary>>> {
        if self.fail_list.get() {
            return Err(Error::Io(std::io::Error::other("listing failed")));
        }
        Ok(Collected::new(
            self.sessions
                .borrow()
                .iter()
                .map(|s| s.summary.clone())
                .collect(),
        ))
    }
    fn load(&self, id: &SessionId) -> Result<Collected<Session>> {
        self.loads.set(self.loads.get() + 1);
        if self.fail_load.borrow().contains(&id.0) {
            return Err(Error::Io(std::io::Error::other("load failed")));
        }
        self.sessions
            .borrow()
            .iter()
            .find(|s| s.summary.id == *id)
            .cloned()
            .map(Collected::new)
            .ok_or_else(|| Error::NotFound(id.0.clone()))
    }
}

fn session(id: &str, updated: i64, messages: Vec<Message>) -> Session {
    let summary = SessionSummary::new(SessionId(id.into()))
        .with_title(format!("title of {id}"))
        .with_updated_at(Timestamp::from_unix_millis(updated * 1000))
        .with_message_count(messages.len());
    Session::new(summary, messages)
}

fn say(role: Role, text: &str) -> Message {
    Message::text(role, text)
}

fn user(text: &str) -> Message {
    say(Role::User, text)
}

fn bot(text: &str) -> Message {
    say(Role::Assistant, text)
}

fn open(dir: &TempDir) -> Index {
    Index::open(&dir.db()).unwrap().index
}

fn sync(index: &mut Index, name: &str, source: &Fake) -> aism_index::SyncReport {
    index.sync(name, source, &mut |_, _| {}).unwrap()
}

fn find(index: &Index, terms: &[&str]) -> Vec<aism_index::Hit> {
    index
        .search(&Query::new(terms.iter().map(|s| s.to_string()).collect()).with_limit(100))
        .unwrap()
}

fn ids(hits: &[aism_index::Hit]) -> Vec<(String, String, usize)> {
    hits.iter()
        .map(|h| (h.source.clone(), h.id.0.clone(), h.index))
        .collect()
}

// ---- opening ----

#[test]
fn a_new_index_is_created_with_its_directory_and_no_warning() {
    let dir = TempDir::new();
    let opened = Index::open(&dir.db()).unwrap();
    assert!(opened.warnings.is_empty());
    assert!(dir.db().is_file());
    let c = opened.index.counts().unwrap();
    assert_eq!((c.sessions, c.texts), (0, 0));
}

#[cfg(unix)]
#[test]
fn a_new_index_is_private_and_an_existing_directory_is_left_alone() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    Index::open(&dir.db()).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode(&dir.path().join("data")),
        0o700,
        "a directory made here is private"
    );
    assert_eq!(mode(&dir.db()), 0o600);

    let shared = TempDir::new();
    fs::set_permissions(shared.path(), fs::Permissions::from_mode(0o755)).unwrap();
    Index::open(&shared.path().join("index.db")).unwrap();
    assert_eq!(
        mode(shared.path()),
        0o755,
        "an existing directory keeps its mode"
    );
    assert_eq!(mode(&shared.path().join("index.db")), 0o600);
}

#[test]
fn reopening_keeps_the_data() {
    let dir = TempDir::new();
    {
        let mut index = open(&dir);
        sync(
            &mut index,
            "t",
            &Fake::with(vec![session("a", 1, vec![user("persistent words")])]),
        );
    }
    let opened = Index::open(&dir.db()).unwrap();
    assert!(opened.warnings.is_empty());
    assert_eq!(find(&opened.index, &["persistent"]).len(), 1);
}

fn rebuilt_reason(dir: &TempDir) -> (Vec<String>, usize) {
    let opened = Index::open(&dir.db()).unwrap();
    assert_eq!(opened.warnings.len(), 1, "{:?}", opened.warnings);
    assert_eq!(opened.warnings[0].code, WarningCode::IndexRebuilt);
    (
        opened.warnings[0].args.clone(),
        opened.index.counts().unwrap().sessions,
    )
}

#[test]
fn a_file_of_another_version_is_rebuilt_with_a_warning() {
    let dir = TempDir::new();
    {
        let mut index = open(&dir);
        sync(
            &mut index,
            "t",
            &Fake::with(vec![session("a", 1, vec![user("hello")])]),
        );
    }
    rusqlite::Connection::open(dir.db())
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert_eq!(rebuilt_reason(&dir), (vec!["version".to_string()], 0));
}

#[test]
fn a_file_with_another_policy_is_rebuilt() {
    let dir = TempDir::new();
    open(&dir);
    rusqlite::Connection::open(dir.db())
        .unwrap()
        .execute(
            "UPDATE meta SET value = 'everything' WHERE key = 'policy'",
            [],
        )
        .unwrap();
    assert_eq!(rebuilt_reason(&dir).0, ["policy"]);
}

#[test]
fn a_damaged_file_is_rebuilt() {
    let dir = TempDir::new();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(
        dir.db(),
        b"this is not a database at all, just text".repeat(50),
    )
    .unwrap();
    assert_eq!(rebuilt_reason(&dir).0, ["corrupt"]);
    // And the rebuilt file works.
    let mut index = open(&dir);
    sync(
        &mut index,
        "t",
        &Fake::with(vec![session("a", 1, vec![user("works again")])]),
    );
    assert_eq!(find(&index, &["works"]).len(), 1);
}

#[test]
fn clear_removes_the_file_and_a_missing_file_is_fine() {
    let dir = TempDir::new();
    open(&dir);
    for suffix in ["-journal", "-wal", "-shm"] {
        fs::write(format!("{}{suffix}", dir.db().display()), b"x").unwrap();
    }
    Index::clear(&dir.db()).unwrap();
    assert_eq!(
        fs::read_dir(dir.path().join("data")).unwrap().count(),
        0,
        "side files go too"
    );
    Index::clear(&dir.db()).unwrap();
}

// ---- sync ----

#[test]
fn sessions_are_added_and_counted() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session("a", 1, vec![user("first"), bot("second")]),
        session("b", 2, vec![user("third")]),
    ]);
    let report = sync(&mut index, "t", &src);
    assert_eq!(
        (
            report.added,
            report.updated,
            report.removed,
            report.unchanged,
            report.skipped
        ),
        (2, 0, 0, 0, 0)
    );
    let c = index.counts().unwrap();
    assert_eq!((c.sessions, c.texts), (2, 3));
}

#[test]
fn unchanged_sessions_are_not_read_again() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session("a", 1, vec![user("x")]),
        session("b", 2, vec![user("y")]),
    ]);
    sync(&mut index, "t", &src);
    assert_eq!(src.loads.get(), 2);
    let report = sync(&mut index, "t", &src);
    assert_eq!((report.added, report.updated, report.unchanged), (0, 0, 2));
    assert_eq!(src.loads.get(), 2, "no session was loaded the second time");
}

#[test]
fn a_changed_update_time_or_message_count_reads_the_session_again() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session("a", 1, vec![user("old words")]),
        session("b", 1, vec![user("stays")]),
    ]);
    sync(&mut index, "t", &src);

    // a: newer update time, same count.
    src.sessions.borrow_mut()[0] = session("a", 2, vec![user("new words")]);
    let r = sync(&mut index, "t", &src);
    assert_eq!((r.updated, r.unchanged), (1, 1));
    assert!(find(&index, &["old"]).is_empty(), "the old text is gone");
    assert_eq!(find(&index, &["new words"]).len(), 1);

    // a: same time, more messages.
    src.sessions.borrow_mut()[0] = session("a", 2, vec![user("new words"), bot("an extra reply")]);
    let r = sync(&mut index, "t", &src);
    assert_eq!(r.updated, 1);
    assert_eq!(find(&index, &["extra reply"]).len(), 1);
    assert_eq!(index.counts().unwrap().texts, 3);
}

#[test]
fn sessions_that_disappear_are_removed_with_their_text() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session("a", 1, vec![user("alpha text")]),
        session("b", 2, vec![user("beta text")]),
    ]);
    sync(&mut index, "t", &src);
    src.sessions.borrow_mut().remove(0);
    let r = sync(&mut index, "t", &src);
    assert_eq!(r.removed, 1);
    assert!(
        find(&index, &["alpha"]).is_empty(),
        "the full-text entry is gone too"
    );
    assert_eq!(find(&index, &["beta"]).len(), 1);
    let c = index.counts().unwrap();
    assert_eq!((c.sessions, c.texts), (1, 1));
}

#[test]
fn syncing_one_tool_never_touches_another() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let one = Fake::with(vec![session("same", 1, vec![user("from one")])]);
    let two = Fake::with(vec![session("same", 1, vec![user("from two")])]);
    sync(&mut index, "one", &one);
    sync(&mut index, "two", &two);
    assert_eq!(
        index.counts().unwrap().sessions,
        2,
        "the same id can exist in two tools"
    );

    // Tool two is empty now; tool one must keep its row.
    two.sessions.borrow_mut().clear();
    let r = sync(&mut index, "two", &two);
    assert_eq!(r.removed, 1);
    assert_eq!(
        ids(&find(&index, &["from"])),
        [("one".to_string(), "same".to_string(), 0)]
    );
}

#[test]
fn a_failed_listing_changes_nothing() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![session("a", 1, vec![user("kept words")])]);
    sync(&mut index, "t", &src);
    src.fail_list.set(true);
    assert!(index.sync("t", &src, &mut |_, _| {}).is_err());
    assert_eq!(
        find(&index, &["kept"]).len(),
        1,
        "the rows of that tool stay"
    );
    assert_eq!(index.counts().unwrap().sessions, 1);
}

#[test]
fn a_session_that_cannot_be_loaded_keeps_its_previous_state_and_warns() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session("a", 1, vec![user("previous text")]),
        session("b", 1, vec![user("other")]),
    ]);
    sync(&mut index, "t", &src);
    src.sessions.borrow_mut()[0] = session("a", 2, vec![user("newer text")]);
    src.fail_load.borrow_mut().insert("a".into());
    let r = sync(&mut index, "t", &src);
    assert_eq!((r.skipped, r.updated), (1, 0));
    assert_eq!(r.warnings.len(), 1);
    assert_eq!(r.warnings[0].code, WarningCode::SessionUnreadable);
    assert_eq!(r.warnings[0].location.as_deref(), Some("a"));
    assert_eq!(
        find(&index, &["previous"]).len(),
        1,
        "the old text is still searchable"
    );
    assert!(find(&index, &["newer"]).is_empty());

    // Once it loads again, it is updated (the signature was not stored).
    src.fail_load.borrow_mut().clear();
    let r = sync(&mut index, "t", &src);
    assert_eq!(r.updated, 1);
    assert_eq!(find(&index, &["newer"]).len(), 1);
}

#[test]
fn a_session_that_cannot_be_loaded_is_not_added() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![session("a", 1, vec![user("x")])]);
    src.fail_load.borrow_mut().insert("a".into());
    let r = sync(&mut index, "t", &src);
    assert_eq!((r.added, r.skipped), (0, 1));
    assert_eq!(index.counts().unwrap().sessions, 0);
}

#[test]
fn progress_counts_only_the_sessions_that_are_read() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session("a", 1, vec![user("x")]),
        session("b", 1, vec![user("y")]),
        session("c", 1, vec![user("z")]),
    ]);
    sync(&mut index, "t", &src);
    src.sessions.borrow_mut()[1] = session("b", 2, vec![user("y2")]);
    let mut seen = Vec::new();
    index
        .sync("t", &src, &mut |done, total| seen.push((done, total)))
        .unwrap();
    assert_eq!(seen, [(0, 1), (1, 1)]);
    let mut none = Vec::new();
    index
        .sync("t", &src, &mut |d, t| none.push((d, t)))
        .unwrap();
    assert_eq!(none, [(0, 0)], "nothing to read");
}

#[test]
fn only_user_and_assistant_text_is_indexed() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let messages = vec![
        user("question about widgets"),
        Message::new(
            Role::Assistant,
            vec![
                Block::Thinking("private reasoning about secrets".into()),
                Block::Text("visible answer".into()),
                Block::ToolUse {
                    id: "1".into(),
                    name: "run".into(),
                    input: "{\"cmd\":\"toolinput-xyz\"}".into(),
                },
            ],
        ),
        Message::new(
            Role::Tool,
            vec![Block::ToolResult {
                tool_use_id: "1".into(),
                content: "toolresult-xyz".into(),
                is_error: false,
            }],
        ),
        Message::new(
            Role::Assistant,
            vec![Block::ToolUse {
                id: "2".into(),
                name: "run".into(),
                input: "{}".into(),
            }],
        ),
        bot("final reply"),
        Message::new(
            Role::Tool,
            vec![Block::Text("text-in-a-tool-message".into())],
        ),
    ];
    sync(
        &mut index,
        "t",
        &Fake::with(vec![session("a", 1, messages)]),
    );
    for hidden in ["reasoning", "toolinput", "toolresult", "text-in-a-tool"] {
        assert!(
            find(&index, &[hidden]).is_empty(),
            "{hidden} must not be indexed"
        );
    }
    let hits = find(&index, &["visible"]);
    assert_eq!(hits[0].index, 1, "the position is the message index");
    assert_eq!(hits[0].role, Role::Assistant);
    assert_eq!(
        find(&index, &["final"])[0].index,
        4,
        "positions count the skipped messages too"
    );
    assert_eq!(
        index.counts().unwrap().texts,
        3,
        "question, visible answer, final reply"
    );
}

#[test]
fn several_text_blocks_of_one_message_are_searched_together() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let m = Message::new(
        Role::Assistant,
        vec![
            Block::Text("first part".into()),
            Block::Text("second part".into()),
        ],
    );
    sync(&mut index, "t", &Fake::with(vec![session("a", 1, vec![m])]));
    assert_eq!(find(&index, &["first", "second"]).len(), 1);
}

// ---- search ----

fn corpus() -> (TempDir, Index) {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let src = Fake::with(vec![
        session(
            "old",
            10,
            vec![
                user("Hello World from the old session"),
                bot("日本語の全文検索を試します"),
            ],
        ),
        session(
            "new",
            20,
            vec![
                user("hello again"),
                bot("The WORLD is large"),
                user("検索 と 索引"),
            ],
        ),
    ]);
    sync(&mut index, "t", &src);
    (dir, index)
}

#[test]
fn english_matching_ignores_case() {
    let (_d, index) = corpus();
    assert_eq!(
        ids(&find(&index, &["world"])),
        [("t".into(), "new".into(), 1), ("t".into(), "old".into(), 0)],
        "newest session first"
    );
    assert_eq!(find(&index, &["WORLD"]).len(), 2);
    assert_eq!(find(&index, &["hello"]).len(), 2);
}

#[test]
fn japanese_matches_with_three_or_more_characters_and_with_two() {
    let (_d, index) = corpus();
    assert_eq!(
        ids(&find(&index, &["全文検"])),
        [("t".into(), "old".into(), 1)]
    );
    assert_eq!(
        ids(&find(&index, &["全文検索"])),
        [("t".into(), "old".into(), 1)]
    );
    let two = ids(&find(&index, &["検索"]));
    assert_eq!(
        two,
        [("t".into(), "new".into(), 2), ("t".into(), "old".into(), 1)],
        "two characters are found through LIKE"
    );
    assert_eq!(find(&index, &["索"]).len(), 2, "one character works too");
}

#[test]
fn every_term_must_be_in_the_same_message() {
    let (_d, index) = corpus();
    assert_eq!(
        find(&index, &["hello", "world"]).len(),
        1,
        "only the old session has both"
    );
    assert_eq!(
        find(&index, &["hello", "large"]).len(),
        0,
        "different messages"
    );
    assert_eq!(find(&index, &["world", "の"]).len(), 0);
    assert_eq!(find(&index, &["the", "old", "session"]).len(), 1);
    // A long term with a short term.
    assert_eq!(
        ids(&find(&index, &["hello", "ol"])),
        [("t".into(), "old".into(), 0)]
    );
    // Only short terms.
    assert_eq!(
        ids(&find(&index, &["検索", "索引"])),
        [("t".into(), "new".into(), 2)]
    );
    // Spaces inside a single term split it into terms.
    assert_eq!(find(&index, &["hello world"]).len(), 1);
}

#[test]
fn special_characters_are_plain_text() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    sync(
        &mut index,
        "t",
        &Fake::with(vec![session(
            "a",
            1,
            vec![
                user("100% sure"),
                user("snake_case name"),
                user("path C:\\dir\\file"),
                user("say \"quoted\" words"),
                user("plain sure case"),
                user("an x\"y\"z oddity"),
            ],
        )]),
    );
    assert_eq!(ids(&find(&index, &["100%"])), [("t".into(), "a".into(), 0)]);
    assert_eq!(find(&index, &["%"]).len(), 1, "a lone % is not a wildcard");
    assert_eq!(
        ids(&find(&index, &["e_c"])),
        [("t".into(), "a".into(), 1)],
        "_ is not a wildcard"
    );
    assert_eq!(find(&index, &["_"]).len(), 1);
    assert_eq!(find(&index, &["\\dir"]).len(), 1);
    assert_eq!(find(&index, &["\\"]).len(), 1);
    assert_eq!(
        ids(&find(&index, &["\"quoted\""])),
        [("t".into(), "a".into(), 3)],
        "quotes are part of the term"
    );
    assert_eq!(find(&index, &["\""]).len(), 2);
    assert_eq!(find(&index, &["sure", "case"]).len(), 1);
    // FTS syntax characters must not break the query.
    for odd in ["AND", "OR", "NOT", "*", "(", ")", "a:b", "-x", "NEAR(a b)"] {
        assert!(index.search(&Query::new(vec![odd.into()])).is_ok(), "{odd}");
    }
    // A quote inside a term must be escaped, not end the phrase.
    let inner = find(&index, &["x\"y\"z"]);
    assert_eq!(inner.len(), 1);
    assert_eq!(inner[0].index, 5);
}

#[test]
fn empty_queries_and_limits() {
    let (_d, index) = corpus();
    assert!(find(&index, &[]).is_empty());
    assert!(find(&index, &["", "  "]).is_empty());
    let q = Query::new(vec!["hello".into()]);
    assert!(index.search(&q.clone().with_limit(0)).unwrap().is_empty());
    assert_eq!(index.search(&q.clone().with_limit(1)).unwrap().len(), 1);
    assert_eq!(
        index.search(&q).unwrap().len(),
        2,
        "the default limit is 20"
    );
    assert_eq!(Query::new(vec![]).limit, 20);
    assert!(find(&index, &["nothing-like-this"]).is_empty());
}

#[test]
fn the_source_filter_and_the_order() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let a = Fake::with(vec![
        session("z", 5, vec![user("topic one"), user("topic two")]),
        session("m", 5, vec![user("topic three")]),
    ]);
    let b = Fake::with(vec![
        session("a", 5, vec![user("topic four")]),
        session("b", 9, vec![user("topic five")]),
    ]);
    sync(&mut index, "tool-b", &b);
    sync(&mut index, "tool-a", &a);
    let all = ids(&find(&index, &["topic"]));
    assert_eq!(
        all,
        [
            ("tool-b".into(), "b".into(), 0), // newest
            ("tool-a".into(), "m".into(), 0), // same time: tool, then id
            ("tool-a".into(), "z".into(), 0),
            ("tool-a".into(), "z".into(), 1), // within a session: message order
            ("tool-b".into(), "a".into(), 0),
        ]
    );
    let only = index
        .search(&Query::new(vec!["topic".into()]).with_source("tool-a"))
        .unwrap();
    assert_eq!(only.len(), 3);
    assert!(only.iter().all(|h| h.source == "tool-a"));
    assert!(
        index
            .search(&Query::new(vec!["topic".into()]).with_source("none"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn sessions_without_an_update_time_come_last() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let mut undated = session("undated", 0, vec![user("shared word")]);
    undated.summary.updated_at = None;
    let src = Fake::with(vec![
        undated,
        session("dated", 1, vec![user("shared word")]),
    ]);
    sync(&mut index, "t", &src);
    assert_eq!(
        ids(&find(&index, &["shared"])),
        [
            ("t".into(), "dated".into(), 0),
            ("t".into(), "undated".into(), 0)
        ]
    );
}

#[test]
fn a_hit_carries_title_role_time_and_snippet() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let long = format!("{} NEEDLE {}", "a ".repeat(60), "b ".repeat(60));
    let m = say(Role::User, &long).with_timestamp(Timestamp::from_unix_millis(1_234_000));
    sync(
        &mut index,
        "t",
        &Fake::with(vec![session("s1", 7, vec![m])]),
    );
    let hits = find(&index, &["needle"]);
    let h = &hits[0];
    assert_eq!((h.source.as_str(), h.id.0.as_str()), ("t", "s1"));
    assert_eq!(h.title.as_deref(), Some("title of s1"));
    assert_eq!(h.role, Role::User);
    assert_eq!(h.at, Some(Timestamp::from_unix_millis(1_234_000)));
    assert!(
        h.snippet.starts_with('…') && h.snippet.ends_with('…'),
        "{}",
        h.snippet
    );
    assert!(h.snippet.contains("NEEDLE"));
    assert!(h.snippet.chars().count() < 90, "{}", h.snippet);
}

#[test]
fn messages_without_a_time_have_none() {
    let (_d, index) = corpus();
    assert_eq!(find(&index, &["hello"])[0].at, None);
}

#[test]
fn a_big_body_is_indexed_whole() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let body = format!("{} tail-marker", "word ".repeat(200_000));
    sync(
        &mut index,
        "t",
        &Fake::with(vec![session("a", 1, vec![user(&body)])]),
    );
    assert_eq!(find(&index, &["tail-marker"]).len(), 1);
}

#[test]
fn the_index_survives_many_sessions() {
    let dir = TempDir::new();
    let mut index = open(&dir);
    let sessions: Vec<Session> = (0..300)
        .map(|i| {
            session(
                &format!("s{i:03}"),
                i,
                vec![
                    user(&format!("number {i} appears here")),
                    bot("common reply"),
                ],
            )
        })
        .collect();
    let src = Fake::with(sessions);
    let r = sync(&mut index, "t", &src);
    assert_eq!(r.added, 300);
    assert_eq!(find(&index, &["number 123"]).len(), 1);
    assert_eq!(
        index
            .search(&Query::new(vec!["common".into()]).with_limit(1000))
            .unwrap()
            .len(),
        300
    );
}
