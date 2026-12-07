use aism_core::{
    Block, Branch, Exporter, Message, Role, Session, SessionId, SessionSummary, Timestamp,
};
use aism_export::{BranchSelection, ExportOptions, HandoffExporter, Language, MarkdownExporter};

fn ts(n: u32) -> Timestamp {
    Timestamp::parse(&format!("2026-01-01T00:00:{n:02}.000Z")).unwrap()
}

fn session(n: usize) -> Session {
    let summary = SessionSummary::new(SessionId("s1".into()))
        .with_title("Demo")
        .with_cwd("/work/app")
        .with_message_count(n);
    let messages = (0..n)
        .map(|i| {
            let role = if i % 2 == 0 {
                Role::User
            } else {
                Role::Assistant
            };
            Message::text(role, format!("message-{i} {}", "x".repeat(100)))
                .with_timestamp(ts(i as u32))
        })
        .collect();
    Session::new(summary, messages)
}

fn run(e: &HandoffExporter, s: &Session) -> String {
    let mut buf = Vec::new();
    e.export(s, &mut buf).unwrap();
    String::from_utf8(buf).unwrap()
}

fn markdown(s: &Session, o: ExportOptions) -> String {
    let mut buf = Vec::new();
    MarkdownExporter::new(o).export(s, &mut buf).unwrap();
    String::from_utf8(buf).unwrap()
}

#[test]
fn without_a_limit_it_is_the_instruction_then_the_markdown_record() {
    let s = session(3);
    let out = run(&HandoffExporter::new(ExportOptions::default()), &s);
    let want = format!(
        "The following is the record of a conversation held in another AI tool. Read it, then continue the work from where it stopped.\n\n{}",
        markdown(&s, ExportOptions::default())
    );
    assert_eq!(out, want);
    assert!(!out.contains("left out"));
    assert_eq!(HandoffExporter::default().format_name(), "handoff");
}

#[test]
fn the_instruction_follows_the_language() {
    let s = session(2);
    let o = ExportOptions::default().with_language(Language::Ja);
    let out = run(&HandoffExporter::new(o.clone()), &s);
    assert!(out.starts_with("以下は、別の AI ツールで行った会話の記録です。"));
    assert!(out.contains("## ユーザー"));
    let limited = run(&HandoffExporter::new(o).with_max_chars(1), &s);
    assert!(limited.contains("古い発言 1 件を省きました"), "{limited}");
}

#[test]
fn a_limit_drops_the_earliest_messages_and_says_how_many() {
    let s = session(6);
    let full = run(&HandoffExporter::new(ExportOptions::default()), &s);
    let one_dropped = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(full.chars().count() - 1),
        &s,
    );
    assert!(
        one_dropped.contains("The earliest 1 messages are left out"),
        "{one_dropped}"
    );
    assert!(!one_dropped.contains("message-0 "));
    assert!(one_dropped.contains("message-1 ") && one_dropped.contains("message-5 "));
    // Exactly as many are dropped as needed: the result fits and one fewer would not.
    let max = one_dropped.chars().count();
    assert!(max < full.chars().count());
    let again = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(max),
        &s,
    );
    // The note names the limit, so only the dropped count is compared.
    assert!(again.contains("The earliest 1 messages"), "{again}");
    assert!(!again.contains("message-0 ") && again.contains("message-1 "));
    let tighter = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(max - 1),
        &s,
    );
    assert!(tighter.contains("The earliest 2 messages"), "{tighter}");
    assert!(tighter.chars().count() < max);
}

#[test]
fn the_note_names_the_limit() {
    let s = session(4);
    let out = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(700),
        &s,
    );
    assert!(out.contains("within 700 characters"), "{out}");
}

#[test]
fn a_limit_that_fits_everything_changes_nothing() {
    let s = session(4);
    let plain = run(&HandoffExporter::new(ExportOptions::default()), &s);
    let limited = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(plain.chars().count()),
        &s,
    );
    assert_eq!(plain, limited);
}

#[test]
fn the_newest_message_is_always_kept() {
    let s = session(5);
    let out = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(1),
        &s,
    );
    assert!(out.contains("The earliest 4 messages"), "{out}");
    assert!(out.contains("message-4 ") && !out.contains("message-3 "));
    // One message: nothing can be dropped.
    let one = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(1),
        &session(1),
    );
    assert!(one.contains("message-0 ") && !one.contains("left out"));
}

#[test]
fn abandoned_messages_are_neither_shown_nor_counted() {
    let mut s = session(4);
    s.messages.insert(
        1,
        Message::text(Role::User, "abandoned-text").with_branch(Branch::Abandoned),
    );
    let out = run(
        &HandoffExporter::new(ExportOptions::default()).with_max_chars(1),
        &s,
    );
    assert!(out.contains("The earliest 3 messages"), "{out}");
    assert!(!out.contains("abandoned-text"));
    // Showing every branch counts them.
    let all = ExportOptions::default().with_branches(BranchSelection::All);
    let out = run(&HandoffExporter::new(all).with_max_chars(1), &s);
    assert!(out.contains("The earliest 4 messages"), "{out}");
}

#[test]
fn thinking_is_left_out_unless_asked_for() {
    let mut s = session(2);
    s.messages[1]
        .blocks
        .insert(0, Block::Thinking("private thoughts".into()));
    let out = run(&HandoffExporter::new(ExportOptions::default()), &s);
    assert!(!out.contains("private thoughts"));
    let o = ExportOptions::default().with_include_thinking(true);
    assert!(run(&HandoffExporter::new(o), &s).contains("private thoughts"));
}
