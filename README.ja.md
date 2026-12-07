<h1 align="center">aism</h1>

<p align="center">
  AI コーディングツールがあなたの PC に残したセッションを、一覧・閲覧・書き出し・検索できます。<br>
  端末の中だけで動き、元のデータは読むだけです。
</p>

<p align="center">
  <a href="https://github.com/colorfulclover/aism/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/colorfulclover/aism/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
  <img alt="Rust 1.88 以上" src="https://img.shields.io/badge/rust-1.88%2B-orange.svg">
  <img alt="対応 OS: Linux、macOS" src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-lightgrey.svg">
  <img alt="状態: 開発初期" src="https://img.shields.io/badge/status-early%20development-yellow.svg">
</p>

<p align="center">
  <a href="README.md">English</a> | 日本語
</p>

<p align="center">
  <a href="#概要">概要</a> ·
  <a href="#インストール">インストール</a> ·
  <a href="#使い方">使い方</a> ·
  <a href="#検索">検索</a> ·
  <a href="#インポートとバックアップ">インポートとバックアップ</a> ·
  <a href="#言語と設定">設定</a> ·
  <a href="#プライバシーと安全性">プライバシー</a> ·
  <a href="#今後の予定">今後の予定</a>
</p>

## 概要

aism (AI Session Manager) は、AI コーディングツールが PC に保存した会話の履歴を読みます。複数のツールのセッションを 1 つの一覧にまとめ、どのセッションも Markdown や JSON で出力でき、日本語を含む本文を横断して検索できます。

データは PC の外へ出ません。aism は通信するコードを持たず、読み取ったセッションを書き換えません。

aism は開発初期の段階です。コマンドラインは今も使えます。`import` と `restore` だけが、あなたの指示で Claude Code のデータに書き込みます。デスクトップアプリは今後作る予定です。

## 特徴

- 複数のツールのセッションを、新しい順に 1 つの一覧で見られます。
- 読む用途の Markdown と、バックアップや引き継ぎ用の JSON に書き出せます。
- すべてのセッションの本文を全文検索できます。語の一部でも一致し、日本語にも使えます。
- 対応するどのツールのセッションも Claude Code へ取り込めます。書き込む前に確認し、置き換えるものは先にバックアップします。
- Claude Code のセッションを、ファイルそのままの複製でバックアップし、あとで復元できます。
- 別の AI ツールのチャットに貼れる、引き継ぎ用のテキストを作れます。
- 書き出すときに、捨てた枝、thinking、ツールの出力を、それぞれ含めるか除くかを選べます。
- 出力、警告、ヘルプを日本語と英語で切り替えられます。

## 対応ツール

| ツール | 状態 | 読み取り元 |
|---|---|---|
| Claude Code | 対応済み | `~/.claude/projects` (`$CLAUDE_CONFIG_DIR/projects` も可) |
| Antigravity CLI | 対応済み | `~/.gemini/antigravity-cli` |
| Cursor (エディタと CLI) | 対応済み | CLI: `~/.cursor/chats`。エディタ: `~/Library/Application Support/Cursor` (macOS)、`~/.config/Cursor` (Linux)、`%APPDATA%\Cursor` (Windows) |

Cursor については、次の点に注意してください。

- 実機で確かめたのは macOS の場所だけです。Linux と Windows の場所は公開されている報告によるもので、確認できていません。
- Cursor がデータを別の場所に置いている場合や、Windows で Cursor を動かし WSL で aism を実行する場合は、`--cursor-app-dir` で場所を指定してください (例: `/mnt/c/Users/<名前>/AppData/Roaming/Cursor`)。aism は WSL の中から Windows 側のフォルダを自分で探しません。
- Cursor の新しい形式で保存されたエディタの会話は、まだ読めません。

インポートの対象は Claude Code だけです。Cursor と Antigravity は読み取り専用です。

## インストール

### ビルド済みのバイナリ

aism はまだ v0.1.0 に達していないので、リリースは pre-release として公開します。[Releases のページ](https://github.com/colorfulclover/aism/releases)の各リリースに、プラットフォームごとのアーカイブがあります。ほかに何も入れる必要はありません。

| プラットフォーム | アーカイブ名の末尾 |
|---|---|
| Linux x86_64 (どのディストリビューションでも可) | `x86_64-unknown-linux-musl` |
| Linux aarch64 (どのディストリビューションでも可) | `aarch64-unknown-linux-musl` |
| macOS (Apple Silicon) | `aarch64-apple-darwin` |
| macOS (Intel) | `x86_64-apple-darwin` |

```sh
version=0.1.0-rc.1
target=x86_64-unknown-linux-musl     # 表から自分のプラットフォームを選ぶ
base=https://github.com/colorfulclover/aism/releases/download/v$version
curl -LO "$base/aism-$version-$target.tar.gz"
curl -LO "$base/SHA256SUMS"

grep "aism-$version-$target.tar.gz" SHA256SUMS | sha256sum --check   # macOS では shasum -a 256 --check
tar -xzf "aism-$version-$target.tar.gz"
install -m 755 "aism-$version-$target/aism" ~/.local/bin/aism        # PATH の通ったディレクトリならどこでも可
aism --version
```

アーカイブがこのリポジトリのリリースの workflow で作られたことを確かめるには、`gh attestation verify aism-*.tar.gz --repo colorfulclover/aism` を実行します。

macOS のバイナリには、まだ署名がありません。macOS が `aism` を開くことを拒否したとき (「開発元を検証できないため開けません」)は、`xattr -d com.apple.quarantine ~/.local/bin/aism` で、ダウンロードの印を 1 回だけ外します。

Windows 向けのビルドはありません。WSL では Linux 向けのアーカイブが使える見込みですが、まだ確認しておらず、ベータで確認する予定です。

### ソースからビルド

Rust 1.88 以上と、C コンパイラが必要です (検索の索引のために、SQLite をソースからビルドします)。

```sh
git clone https://github.com/colorfulclover/aism
cd aism
cargo install --path crates/aism-cli
aism --version
```

## 使い方

次の例はこのリポジトリに入っているサンプルのセッションで実行した結果です。`--claude-dir` と `--antigravity-dir` でサンプルのディレクトリを指定すると、同じ出力になります。指定しなければ、aism が実際のセッションを自分で探します。

すべてのツールのセッションを一覧にします。

```console
$ aism --lang ja list --limit 5
ツール       ID        更新 (UTC)        件数  タイトル
antigravity  aaaaaaaa  2026-02-04 00:00     2  Fourth
antigravity  aaaaaaaa  2026-02-02 00:00     4  Run two things
antigravity  aaaaaaaa  2026-02-01 00:00     4  Fixture Title
claude       11111111  2026-01-07 00:00     3  Question
claude       11111111  2026-01-06 00:00     1  Title from prompt
```

ID の列には先頭の 8 文字を出します。サンプルのセッションは先頭が同じですが、実際の ID ではそうなりません。`--source claude`、`--source antigravity`、`--source cursor` で 1 つのツールに絞れます。スクリプトで使うときは `--format json` を付けます。

セッションを Markdown で表示します (ここでは出力を短くしています)。ID は1 件に決まる先頭の部分だけで指定できます。複数のツールに同じ ID があるときは、`ツール名:ID` の形でツールを選びます。

```console
$ aism --lang ja show antigravity:aaaaaaaa-0000-4000-8000-000000000001
# Fixture Title

- セッション: aaaaaaaa-0000-4000-8000-000000000001
- 作業ディレクトリ: /work/my app
- 開始: 2026-02-01T00:00:00.000Z
- 更新: 2026-02-01T00:00:04.000Z
- メッセージ数: 4

## ユーザー

_2026-02-01T00:00:00.000Z_

Hello fixture
second line
…
```

ファイルに書き出します。

```sh
aism export <id> -o session.md                      # Markdown (既定)
aism export <id> --format json -o session.json      # JSON (バックアップ用)
aism export <id> --branches all --thinking --tool-detail full
```

Markdown では捨てた枝と thinking を除き、長いツールの出力を短くします。JSON はすべてを残します。`export` は、既存のファイルを `--force` なしでは上書きしません。

aism はデータを標準出力に、警告とエラーを標準エラーに出します。終了コードは、成功が 0、実行時のエラーが 1、使い方の誤りが 2 です。

## 検索

`aism search` は、指定したすべての語を含むメッセージを探します。

```console
$ aism --lang ja search hello fixture
ツール       ID        時刻 (UTC)        発言者    抜粋
antigravity  aaaaaaaa  2026-02-01 00:00  ユーザー  Hello fixture second line
claude       11111111  2026-01-01 00:00  ユーザー  Hello fixture
```

- 大文字と小文字を区別せず、語の一部でも一致します。日本語は1 文字や 2 文字の語も探せます。
- すべての語が同じ 1 つのメッセージに入っている必要があります。
- 検索の対象はユーザーとアシスタントのメッセージの本文だけです。thinking とツールの入出力は探しません。
- `--source`、`--limit N`、`--format json` は `list` と同じように使えます。

検索には索引を使います。`aism search` は最初に索引を更新し、変わったセッションだけを読み直します (`--no-update` で省略できます)。`aism index` は検索せずに同じ更新だけを行い、`aism index --rebuild` は作り直し、`aism index --clear` は索引を削除します。索引はいつでもセッションから作り直せます。

## インポートとバックアップ

### Claude Code へのインポート

```sh
aism import <ID>                           # 対応するどのツールのセッションでも
aism export <ID> --format json -o s.json   # ある PC で書き出し、
aism import --from-json s.json             # 別の PC で取り込む
```

`import` は、セッションを新しい Claude Code のセッションとして、作業ディレクトリに対応するプロジェクトのフォルダへ書きます (`--cwd` で別の場所を指定できます。セッションに作業ディレクトリがないときは必須です)。書き込む前に、作るものを表示して確認します。確認を省くには `--yes`、書かずに内容だけ見るには `--dry-run` を使います。

- ファイルを上書きしません。同じセッションを 2 回取り込むと「取り込み済み」で止まります。`--new-id` を付けると別のセッションとして取り込み直し、`--force` を付けると、既存のファイルをバックアップしてから前回の取り込みを置き換えます。
- 取り込むのは、画面で見える枝だけです。thinking とシステムメッセージは書かず、そのことを表示します。
- 成功すると、標準出力に新しいセッションの ID が出ます。
- Claude Code は保存形式を公開していません。Claude Code 2.1.318 では、取り込んだセッションが `/resume` の一覧にタイトルつきで出て、再開すると、ツール呼び出しとその結果を含む取り込んだ履歴が画面に出て、その続きから会話できることを確かめました。ほかの版は確かめていないので、新しい版では受け付けない場合があります。取り込んだものが表示されない、または再開できない場合は、issue で知らせてください。

### バックアップと復元

```sh
aism backup create <ID>      # Claude Code のセッションのファイルをそのまま複製する
aism backup list             # 新しい順に一覧する
aism backup verify <BACKUP>  # 複製をハッシュで確かめる
aism restore <BACKUP>        # ファイルを元に戻す
```

バックアップは、セッションのファイル (記録、タイトル、サブエージェントの記録) をバイト単位で複製したものと、ファイルごとの SHA-256 を持つ manifest です。`restore` は先にすべての複製を確かめ、1 つでも壊れていれば何も書きません。既にバックアップと同じ内容のファイルには触れません。内容が違うファイルは、`--force` を付けない限り復元が止まり、`--force` を付けると現在の状態を先にバックアップします。`--dry-run` で内容だけを確認でき、`--yes` で確認を省けます。

バックアップは、`AISM_DATA_DIR` (既定は `~/.local/share/aism`) の `backups/` に置きます。会話の全文が入るので、読めるのは所有者だけです。aism はバックアップを削除しません。バックアップと復元の対象は、Claude Code のセッションだけです。

### 別のツールへの引き継ぎ

```sh
aism export <ID> --format handoff --max-chars 20000 | pbcopy
```

`handoff` は、短い指示の後ろに、会話の Markdown の記録を付けたものです。別の AI ツールのチャットにそのまま貼れます。`--max-chars` を付けると、古い発言から省いて収め、省いた件数を書きます。要約にはモデルが必要なので、aism は要約しません。

## 言語と設定

aism は次のうち最初に見つかったものを言語として使います。`--lang ja|en`、環境変数 `AISM_LANG`、保存した設定、システムのロケール、英語の順です。

```sh
aism config set language ja     # 既定の言語を保存する
aism config show                # 使っている言語と、その決まり方を表示する
aism config unset language
```

| 環境変数・オプション | 内容 |
|---|---|
| `AISM_LANG` | この実行で使う言語 (`ja` か `en`) |
| `AISM_CONFIG_DIR` | 設定ファイル `config.json` の場所 (既定は `~/.config/aism`) |
| `AISM_DATA_DIR` | 検索の索引、バックアップ、取り込みの記録の場所 (既定は `~/.local/share/aism`) |
| `CLAUDE_CONFIG_DIR` | Claude Code のデータの場所。Claude Code と同じように読む |
| `--claude-dir`、`--antigravity-dir`、`--cursor-dir` | ツールのデータを別のディレクトリから読む (`--cursor-dir` は CLI のディレクトリ `~/.cursor`) |
| `--cursor-app-dir` | Cursor のエディタのデータのディレクトリ (`User/` を持つもの) |

`aism --help` で、すべてのコマンドとオプションを、選んだ言語で確認できます。

## プライバシーと安全性

- aism はセッションを読むだけで、書き換えません。`export` は、ツールのデータのディレクトリの中には、`--force` を付けても書き込みません。Claude Code のディレクトリに書き込むのは `import` と `restore` だけで、既存のファイルを黙って上書きせず、置き換えるものは先にバックアップし、すべてのファイルを書くか、何も書かないかのどちらかにします。
- データは PC の中に留まります。aism は通信しません。
- JSON の出力には、ツールの入力と結果が全文で入ります。秘密情報が含まれる場合があるので、保存先に注意してください。Markdown では `--tool-detail omit` で、ツールの内容を出さずに書き出せます。
- Cursor は動作中にデータベースを開いたままにします。まだ統合されていない書き込みがあるデータベースは、aism があなただけが読める一時ディレクトリへ複製して読み、読み終えたら削除します。複製は、データベースと同じ大きさになることがあります。
- 検索の索引はユーザーとアシスタントのメッセージの複製を持ちます。作成時の権限は所有者だけです (Unix では、ディレクトリが 0700、ファイルが 0600)。`aism index --clear` で削除できます。

## 今後の予定

- 他のツール (Cursor と Antigravity) へのインポートと、それらのバックアップ・復元。
- デスクトップアプリ (まず Windows と macOS)。

## 開発

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

テストには合成のセッションだけを使います。実際の会話はこのリポジトリに入っていません。

## ライセンス

[MIT](LICENSE)
