use aism_core::WarningCode;

use super::Msg;

pub fn render(msg: &Msg) -> String {
    match msg {
        Msg::LabelError => "エラー: ".into(),
        Msg::LabelWarning => "警告: ".into(),
        Msg::UsageUnknownArg(a) => format!("不明なオプションまたは引数です: {a}"),
        Msg::UsageInvalidValue { arg, value } => format!("{arg} の値 {value:?} は使えません"),
        Msg::UsageMissingArg(a) => format!("必要な引数がありません: {a}"),
        Msg::UsageUnknownCommand(c) => format!("不明なコマンドです: {c}"),
        Msg::UsageMissingCommand => "コマンドを指定してください".into(),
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
        Msg::ErrIo(d) => format!("入出力エラー: {d}"),
        Msg::ErrParse(d) => format!("データを読めませんでした: {d}"),
        Msg::ColId => "ID".into(),
        Msg::ColUpdated => "更新 (UTC)".into(),
        Msg::ColMessages => "件数".into(),
        Msg::ColTitle => "タイトル".into(),
        Msg::NoSessions => "セッションが見つかりません".into(),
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
        _ => fallback.to_string(),
    }
}

const HELP: &str = "\
aism - AI Session Manager

使い方: aism [オプション] <コマンド>

コマンド:
  list    セッションを新しい順に一覧表示する

すべてのコマンドで使うオプション:
  --lang <ja|en>      この実行で使う言語
  --claude-dir <PATH> Claude Code の projects ディレクトリ
  -q, --quiet         警告を表示しない
  -v, --verbose       警告をすべて表示する (既定は先頭 5 件)
  -h, --help          この案内を表示する
  -V, --version       版を表示する

list のオプション:
  --format <table|json>  出力形式 (既定: table)
  --limit <N>            最大 N 件まで表示する
";
