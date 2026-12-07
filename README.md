<h1 align="center">aism</h1>

<p align="center">
  List, read, export, and search the sessions your AI coding tools keep on your machine.<br>
  Local only. Read only.
</p>

<p align="center">
  <a href="https://github.com/colorfulclover/aism/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/colorfulclover/aism/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
  <img alt="Rust 1.88 or newer" src="https://img.shields.io/badge/rust-1.88%2B-orange.svg">
  <img alt="Platforms: Linux and macOS" src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-lightgrey.svg">
  <img alt="Status: early development" src="https://img.shields.io/badge/status-early%20development-yellow.svg">
</p>

<p align="center">
  English | <a href="README.ja.md">日本語</a>
</p>

<p align="center">
  <a href="#overview">Overview</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#usage">Usage</a> ·
  <a href="#search">Search</a> ·
  <a href="#import-backup-and-restore">Import and backup</a> ·
  <a href="#language-and-configuration">Configuration</a> ·
  <a href="#privacy-and-safety">Privacy</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

## Overview

aism (AI Session Manager) reads the conversation history that AI coding tools store on your computer. It puts the sessions of several tools into one list, prints any of them as Markdown or JSON, and finds text across all of them, including Japanese text. It can also import a session into Claude Code and back up and restore Claude Code sessions.

Nothing leaves your machine. aism has no network code. It never modifies the sessions it reads; the only writes are the ones you ask for with `import` and `restore`.

aism is in early development. The command line works today. A desktop app is planned.

## Features

- One list for several tools, newest first.
- Markdown export for reading and JSON export for backups and hand-over.
- Full-text search across all sessions, with substring matching that also works for Japanese.
- Abandoned branches, thinking blocks, and tool output can each be shown or hidden when you export.
- Import a session from any supported tool into Claude Code, with a confirmation first and a backup before anything is replaced.
- Back up Claude Code sessions as exact file copies and restore them later.
- A hand-over text you can paste into another AI tool's chat.
- Output, warnings, and help in English or Japanese.

## Supported tools

| Tool | Status | Where aism reads from |
|---|---|---|
| Claude Code | Supported | `~/.claude/projects` (or `$CLAUDE_CONFIG_DIR/projects`) |
| Antigravity CLI | Supported | `~/.gemini/antigravity-cli` |
| Cursor (editor and CLI) | Supported | CLI: `~/.cursor/chats`. Editor: `~/Library/Application Support/Cursor` (macOS), `~/.config/Cursor` (Linux), `%APPDATA%\Cursor` (Windows) |

A few things to know about Cursor:

- Only the macOS location has been checked on a real machine. The Linux and Windows locations come from public reports and are unconfirmed.
- If Cursor keeps its data somewhere else, or you run aism in WSL while Cursor runs on Windows, point aism at it with `--cursor-app-dir` (for example `/mnt/c/Users/<you>/AppData/Roaming/Cursor`). aism does not look for the Windows folders from inside WSL on its own.
- Editor conversations stored in Cursor's newer format are not read yet.

Importing is supported into Claude Code only. Cursor and Antigravity are read-only.

## Installation

### Prebuilt binaries

aism has not reached v0.1.0 yet, so its releases are marked as pre-releases. Each release on the [Releases page](https://github.com/colorfulclover/aism/releases) has an archive per platform. You need nothing else installed.

| Platform | Archive suffix |
|---|---|
| Linux x86_64 (any distribution) | `x86_64-unknown-linux-musl` |
| Linux aarch64 (any distribution) | `aarch64-unknown-linux-musl` |
| macOS, Apple Silicon | `aarch64-apple-darwin` |
| macOS, Intel | `x86_64-apple-darwin` |

```sh
version=0.1.0-rc.1
target=x86_64-unknown-linux-musl     # pick your platform from the table
base=https://github.com/colorfulclover/aism/releases/download/v$version
curl -LO "$base/aism-$version-$target.tar.gz"
curl -LO "$base/SHA256SUMS"

grep "aism-$version-$target.tar.gz" SHA256SUMS | sha256sum --check   # on macOS: shasum -a 256 --check
tar -xzf "aism-$version-$target.tar.gz"
install -m 755 "aism-$version-$target/aism" ~/.local/bin/aism        # any directory on your PATH
aism --version
```

To confirm that an archive was built by this repository's release workflow, run `gh attestation verify aism-*.tar.gz --repo colorfulclover/aism`.

On macOS the binaries are not signed yet. If macOS refuses to open `aism` ("cannot be opened because the developer cannot be verified"), remove the download flag once with `xattr -d com.apple.quarantine ~/.local/bin/aism`.

There is no Windows build. WSL should work with the Linux archive, but this has not been checked yet and is planned for the beta.

### From source

You need Rust 1.88 or newer and a C compiler (the search index builds SQLite from source).

```sh
git clone https://github.com/colorfulclover/aism
cd aism
cargo install --path crates/aism-cli
aism --version
```

## Usage

The examples below use the sample sessions that ship in this repository, so the output you see here is what you get if you run them with `--claude-dir` and `--antigravity-dir` pointing at the sample data. Without those options, aism finds your real sessions on its own.

List sessions from every tool:

```console
$ aism list --limit 5
SOURCE       ID        UPDATED (UTC)     MESSAGES  TITLE
antigravity  aaaaaaaa  2026-02-04 00:00         2  Fourth
antigravity  aaaaaaaa  2026-02-02 00:00         4  Run two things
antigravity  aaaaaaaa  2026-02-01 00:00         4  Fixture Title
claude       11111111  2026-01-07 00:00         3  Question
claude       11111111  2026-01-06 00:00         1  Title from prompt
```

The ID column shows the first 8 characters. The sample sessions share a prefix, which real session IDs do not. Use `--source claude`, `--source antigravity`, or `--source cursor` to look at one tool and `--format json` for scripts.

Print a session as Markdown (output shortened here). An ID prefix is enough when it is unique, and `tool:id` picks a tool when the same ID exists in more than one:

```console
$ aism show antigravity:aaaaaaaa-0000-4000-8000-000000000001
# Fixture Title

- Session: aaaaaaaa-0000-4000-8000-000000000001
- Working directory: /work/my app
- Started: 2026-02-01T00:00:00.000Z
- Updated: 2026-02-01T00:00:04.000Z
- Messages: 4

## User

_2026-02-01T00:00:00.000Z_

Hello fixture
second line
…
```

Export to a file:

```sh
aism export <id> -o session.md                      # Markdown (default)
aism export <id> --format json -o session.json      # JSON, for backups
aism export <id> --branches all --thinking --tool-detail full
```

Markdown leaves out abandoned branches and thinking blocks, and shortens long tool output. JSON keeps everything. `export` refuses to overwrite an existing file unless you pass `--force`.

aism commands write data to standard output and warnings and errors to standard error. The exit code is 0 on success, 1 on a runtime error, and 2 on a usage error.

## Search

`aism search` looks for messages that contain every word you give it:

```console
$ aism search hello fixture
SOURCE       ID        TIME (UTC)        ROLE  SNIPPET
antigravity  aaaaaaaa  2026-02-01 00:00  user  Hello fixture second line
claude       11111111  2026-01-01 00:00  user  Hello fixture
```

- Matching ignores case and works on parts of words. Japanese words of any length are found, including one- and two-character words.
- All words must appear in the same message.
- Only the text of user and assistant messages is searched. Thinking blocks and tool input and output are not.
- `--source`, `--limit N`, and `--format json` work as they do for `list`.

Search uses an index. `aism search` brings the index up to date first, reading only the sessions that changed (`--no-update` skips this). `aism index` does the same update without searching, `aism index --rebuild` starts over, and `aism index --clear` deletes the index. The index can always be rebuilt from your sessions.

## Import, backup, and restore

### Import into Claude Code

```sh
aism import <ID>                       # a session from any supported tool
aism export <ID> --format json -o s.json   # on one machine ...
aism import --from-json s.json         # ... and on another
```

`import` writes the session as a new Claude Code session, in the project folder for its working directory (`--cwd` sets a different one, and is required when the session has none). Before it writes, it shows what it will create and asks for confirmation. Use `--yes` to skip the question, and `--dry-run` to see the plan without writing.

- It never overwrites a file. Importing the same session twice stops with "already imported". `--new-id` imports it again as a separate session. `--force` replaces the earlier import, after backing up the existing file.
- Only the branch you see is imported. Thinking blocks and system messages are not written, and aism says so.
- On success, standard output holds the new session ID.
- Claude Code does not document its storage format. On Claude Code 2.1.318, an imported session appears in `/resume` with its title, and a resumed session shows the imported history, including tool calls and their results, and continues from it. Other versions have not been checked, and a newer one may not accept the format. If an import does not show up or does not resume, please open an issue.

### Backup and restore

```sh
aism backup create <ID>      # copy a Claude Code session's files exactly
aism backup list             # newest first
aism backup verify <BACKUP>  # check the copies against their hashes
aism restore <BACKUP>        # put the files back
```

A backup is a byte-for-byte copy of the session's files (the transcript, its title, and sub-agent records), plus a manifest with a SHA-256 for each file. `restore` checks every copy first and writes nothing if one is damaged. A file that already has the backed-up content is left alone. A file whose content differs stops the restore unless you pass `--force`, which backs up its current state first. `--dry-run` shows the plan, and `--yes` skips the question.

Backups live in `backups/` under `AISM_DATA_DIR` (default `~/.local/share/aism`). They hold whole conversations, so only you can read them. aism never deletes them. Backup and restore work for Claude Code sessions only.

### Hand over to another tool

```sh
aism export <ID> --format handoff --max-chars 20000 | pbcopy
```

`handoff` is the Markdown record of the conversation behind a short instruction, ready to paste into another AI tool's chat. `--max-chars` leaves out the earliest messages to fit, and says how many. aism does not summarize, because that would need a model.

## Language and configuration

aism picks its language from the first of these that is set: `--lang ja|en`, the `AISM_LANG` variable, a saved setting, your system locale, then English.

```sh
aism config set language ja     # save a default language
aism config show                # show the language in use and where it came from
aism config unset language
```

| Variable or option | Purpose |
|---|---|
| `AISM_LANG` | Language for this run (`ja` or `en`) |
| `AISM_CONFIG_DIR` | Where the settings file `config.json` lives (default `~/.config/aism`) |
| `AISM_DATA_DIR` | Where the search index, backups, and import records live (default `~/.local/share/aism`) |
| `CLAUDE_CONFIG_DIR` | Claude Code's own data directory, read as Claude Code reads it |
| `--claude-dir`, `--antigravity-dir`, `--cursor-dir` | Read a tool's data from another directory (`--cursor-dir` is the CLI directory, `~/.cursor`) |
| `--cursor-app-dir` | Cursor's editor data directory, the one that holds `User/` |

`aism --help` lists every command and option in the language you chose.

## Privacy and safety

- aism reads your sessions and never changes them. `export` refuses to write into a tool's data directory, even with `--force`. Only `import` and `restore` write into Claude Code's directory. They never overwrite a file silently, they back up what they replace, and they write all files or none.
- Everything stays on your machine. aism makes no network connections.
- JSON exports contain tool inputs and results in full, and these can include secrets. Store them with care. Use `--tool-detail omit` to leave tool content out of a Markdown export.
- Cursor keeps its databases open while it runs. When a database has recent writes that are not yet merged, aism copies it into a temporary directory that only you can read, reads the copy, and deletes it afterwards. The copy can be as large as the database.
- The search index holds a copy of your user and assistant messages. It is created readable by you only (mode 0600 in a 0700 directory on Unix). Delete it with `aism index --clear`.

## Roadmap

- Import into other tools (Cursor and Antigravity), and backup and restore for them.
- A desktop app for Windows and macOS first.

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The test suite uses synthetic sessions only. No real conversations are stored in this repository.

## License

[MIT](LICENSE)
