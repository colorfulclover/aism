use aism_core::WarningCode;

use super::Msg;
use crate::config::LangSource;

pub fn render(msg: &Msg) -> String {
    match msg {
        Msg::LabelError => "エラー: ".into(),
        Msg::LabelWarning => "警告: ".into(),
        Msg::UsageUnknownArg(a) => format!("不明なオプションまたは引数です: {a}"),
        Msg::UsageInvalidValue { arg, value } => format!("{arg} の値 {value:?} は使えません"),
        Msg::UsageMissingArg(a) => format!("必要な引数がありません: {a}"),
        Msg::UsageUnknownCommand(c) => format!("不明なコマンドです: {c}"),
        Msg::UsageMissingCommand => "コマンドを指定してください".into(),
        Msg::UsageConflict(a) => format!("同時に使えないオプションです: {a}"),
        Msg::UsageUnknownSource { value, valid } => {
            format!("未対応のツールです: {value:?} (使えるもの: {valid})")
        }
        Msg::UsageInvalidLang(v) => {
            format!("未対応の言語です: {v:?} (ja か en を指定してください)")
        }
        Msg::UsageGeneric(d) => format!("使い方が正しくありません: {d}"),
        Msg::UsageHint => "使い方は `aism --help` で確認できます。".into(),
        Msg::Warning {
            code,
            args,
            fallback,
        } => warning(*code, args, fallback),
        Msg::MoreWarnings(n) => format!("ほか {n} 件の警告があります (-v ですべて表示)"),
        Msg::ConfigBroken { path, detail } => {
            format!("設定ファイル {path} を無視しました: {detail}")
        }
        Msg::ErrNotFound(id) => format!("セッションが見つかりません: {id}"),
        Msg::ErrAmbiguous {
            prefix,
            candidates,
            more,
        } => {
            let mut s = format!(
                "{prefix:?} に当てはまるセッションが複数あります: {}",
                candidates.join(", ")
            );
            if *more > 0 {
                s.push_str(&format!(" (ほか {more} 件)"));
            }
            s
        }
        Msg::ErrConfigBroken { path, detail } => {
            format!("設定ファイル {path} が正しくないため、変更しませんでした: {detail}")
        }
        Msg::ErrNoConfigDir => {
            "設定ファイルの場所を決められません (AISM_CONFIG_DIR か HOME を設定してください)".into()
        }
        Msg::ConfigLanguage { code, source } => {
            let from = match source {
                LangSource::Flag => "--lang",
                LangSource::EnvVar => "AISM_LANG",
                LangSource::ConfigFile => "設定ファイル",
                LangSource::Locale => "OS のロケール",
                LangSource::Default => "既定値",
            };
            format!("言語: {code} ({from})")
        }
        Msg::ConfigFile(Some(p)) => format!("設定ファイル: {p}"),
        Msg::ConfigFile(None) => "設定ファイル: (場所を決められません)".into(),
        Msg::ConfigSaved { key, value, path } => {
            format!("{key} = {value} を {path} に保存しました")
        }
        Msg::ConfigRemoved { key } => format!("設定から {key} を削除しました"),
        Msg::ErrExists(p) => format!("{p} は既に存在します (上書きするには --force を指定)"),
        Msg::ErrInsideSource(p) => {
            format!("読み取り元のディレクトリの中には書き込めません: {p}")
        }
        Msg::Exported(p) => format!("{p} に書き出しました"),
        Msg::ErrIo(d) => format!("入出力エラー: {d}"),
        Msg::ErrParse(d) => format!("データを読めませんでした: {d}"),
        Msg::ColSource => "ツール".into(),
        Msg::ColId => "ID".into(),
        Msg::ColUpdated => "更新 (UTC)".into(),
        Msg::ColMessages => "件数".into(),
        Msg::ColTitle => "タイトル".into(),
        Msg::NoSessions => "セッションが見つかりません".into(),
        Msg::ColTime => "時刻 (UTC)".into(),
        Msg::ColRole => "発言者".into(),
        Msg::ColSnippet => "抜粋".into(),
        Msg::RoleUser => "ユーザー".into(),
        Msg::RoleAssistant => "アシスタント".into(),
        Msg::NoHits => "一致するものがありません".into(),
        Msg::IndexEmptyHint => "検索の索引が空です (`aism index` を実行してください)".into(),
        Msg::IndexProgress { tool, done, total } => {
            format!("{tool}: {total} 件中 {done} 件を読みました")
        }
        Msg::IndexSynced {
            tool,
            added,
            updated,
            removed,
            unchanged,
            skipped,
        } => format!(
            "{tool}: 追加 {added}、更新 {updated}、削除 {removed}、変更なし {unchanged}、読めず飛ばした {skipped}"
        ),
        Msg::IndexCleared(p) => format!("検索の索引 {p} を削除しました"),
        Msg::ErrNoDataDir => {
            "検索の索引の場所を決められません (AISM_DATA_DIR か HOME を設定してください)".into()
        }
        Msg::ErrIndexInsideSource(p) => {
            format!("読み取り元のディレクトリの中には検索の索引を置けません: {p}")
        }
        Msg::Help => HELP.into(),
    }
}

fn warning(code: WarningCode, args: &[String], fallback: &str) -> String {
    let a = |i: usize| args.get(i).map(String::as_str).unwrap_or("?");
    match code {
        WarningCode::InvalidJsonLine => format!("JSON として読めない行を飛ばしました: {}", a(0)),
        WarningCode::NulLines => {
            format!(
                "NUL だけの行を {} 件飛ばしました (書き込みの中断で残った可能性があります)",
                a(0)
            )
        }
        WarningCode::LossyUtf8 => {
            format!(
                "不正な UTF-8 を含む行が {} 件あり、置き換えて読みました",
                a(0)
            )
        }
        WarningCode::MoreBrokenLines => format!("ほか {} 件の壊れた行を飛ばしました", a(0)),
        WarningCode::UnreadableMessage => {
            format!("読めないメッセージを飛ばしました: {}", a(0))
        }
        WarningCode::InvalidTimestamp => format!("読めない時刻を無視しました: {:?}", a(0)),
        WarningCode::IndexRebuilt => {
            let why = match a(0) {
                "version" => "索引の形式が古い",
                "policy" => "索引に入れる内容の方針が変わった",
                _ => "索引が壊れている",
            };
            format!("検索の索引を作り直しました ({why})")
        }
        WarningCode::UnknownStepKind => {
            format!("未知の種類のステップを飛ばしました: {}/{}", a(0), a(1))
        }
        WarningCode::UnknownBlockType => {
            format!("未知の種類のブロックを飛ばしました: {:?}", a(0))
        }
        WarningCode::DirectoryNotFound => format!("ディレクトリが見つかりません: {}", a(0)),
        WarningCode::DirectoryUnreadable => {
            format!("ディレクトリを読めませんでした: {} ({})", a(0), a(1))
        }
        WarningCode::SessionUnreadable => format!("セッションを読めませんでした: {}", a(0)),
        WarningCode::DuplicateSessionId => format!(
            "セッション {} が複数の場所にあります。最後に更新されたものを使います: {}",
            a(0),
            a(1)
        ),
        WarningCode::ConfigDirFallback => format!(
            "CLAUDE_CONFIG_DIR を使えないため、既定の場所を使います ({} がありません)",
            a(0)
        ),
        WarningCode::SnapshotFallback => format!(
            "Cursor の {} のデータベースを複製できなかったため、直近の内容が欠けている可能性があります",
            a(0)
        ),
        _ => fallback.to_string(),
    }
}

const HELP: &str = "\
aism - AI Session Manager

使い方: aism [オプション] <コマンド>

コマンド:
  list         セッションを新しい順に一覧表示する
  show <ID>    セッションを Markdown で表示する
  export <ID>  セッションをファイルまたは標準出力へ書き出す
  search <語>...  すべてのセッションの本文を検索する (すべての語を 1 つのメッセージに含むもの)
  index        検索の索引を更新する (--rebuild: 作り直す、--clear: 削除する)
  config show                  有効な言語と、その決まり方を表示する
  config get language          保存した言語を表示する (未設定なら何も出さない)
  config set language <ja|en>  既定の言語を保存する
  config unset language        保存した言語を消す

<ID> はセッション ID か、1 件に決まる先頭の部分です。複数のツールに同じ ID があるときは、
claude:<ID>、antigravity:<ID>、cursor:<ID> のようにツール名を付けます。

すべてのコマンドで使うオプション:
  --lang <ja|en>      この実行で使う言語
  --source <NAME>     1 つのツールだけを対象にする: claude、antigravity、cursor (既定: すべて)
  --claude-dir <PATH> Claude Code の projects ディレクトリ
  --antigravity-dir <PATH>  Antigravity CLI のデータのディレクトリ
  --cursor-dir <PATH> Cursor CLI のディレクトリ (~/.cursor)
  --cursor-app-dir <PATH>  Cursor アプリのデータのディレクトリ (User/ を持つもの)
  -q, --quiet         警告を表示しない
  -v, --verbose       警告をすべて表示する (既定は先頭 5 件)
  -h, --help          この案内を表示する
  -V, --version       版を表示する

list のオプション:
  --format <table|json>  出力形式 (既定: table)
  --limit <N>            最大 N 件まで表示する

show と export のオプション:
  --branches <active|all>               捨てた枝の扱い (既定: Markdown は active、JSON は all)
  --thinking / --no-thinking            thinking を含める / 含めない
                                        (既定: Markdown は含めない、JSON は含める)
  --tool-detail <omit|summary|full>     Markdown のツールの出力 (既定: summary)

search のオプション:
  --limit <N>      最大 N 件まで表示する (既定: 20)
  --format <table|json>  出力形式 (既定: table)
  --no-update      索引を更新せず、今ある索引で検索する

検索の索引は、セッションのユーザーとアシスタントの本文の複製で、$AISM_DATA_DIR (無ければ
$XDG_DATA_HOME/aism、~/.local/share/aism) に置きます。読めるのは所有者だけで、いつでも
作り直せます。`aism index --clear` で削除できます。

export のオプション:
  --format <markdown|json>  出力形式 (既定: markdown)
  -o, --output <FILE>       標準出力ではなく FILE に書く
  --force                   既存の FILE を上書きする

言語の決まり方: --lang、AISM_LANG、設定ファイル、OS のロケール (LC_ALL、LC_MESSAGES、LANG)、英語の順。
設定ファイル: $AISM_CONFIG_DIR/config.json、無ければ $XDG_CONFIG_HOME/aism/、~/.config/aism/。

JSON にはツールの入力と結果が全文で入ります。秘密情報が含まれる場合があります。
Claude Code のディレクトリの中への書き込みは、常に拒否します。
";
