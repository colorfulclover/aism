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
        Msg::ErrNeedCwd => {
            "セッションに作業ディレクトリがありません (--cwd で指定してください)".into()
        }
        Msg::ErrNoClaudeDir(p) => {
            format!("Claude Code のディレクトリがありません: {p} (--claude-dir で指定してください)")
        }
        Msg::ErrAlreadyImported(p) => format!(
            "取り込み済みです: {p} (--force でバックアップしてから置き換え、--new-id で別のセッションとして取り込み直せます)"
        ),
        Msg::ErrConfirmNeeded => {
            "確認が必要なため、何も書き込みませんでした (--yes を付けて実行し直してください)".into()
        }
        Msg::ErrNoBackupDir => {
            "バックアップの場所を決められません (AISM_DATA_DIR か HOME を設定してください)".into()
        }
        Msg::ErrFilesExist(paths) => format!(
            "次のファイルは既にあるか、内容が違います: {} (--force でバックアップしてから置き換えます)",
            paths.join("、")
        ),
        Msg::ErrNoSuchBackup(id) => format!("バックアップが見つかりません: {id}"),
        Msg::ErrAmbiguousBackup { prefix, candidates } => format!(
            "{prefix:?} に当たるバックアップが複数あります: {}",
            candidates.join("、")
        ),
        Msg::ErrBackupDamaged(d) => format!("バックアップが壊れています: {d}"),
        Msg::ErrBackupVersion(v) => {
            format!("このバックアップの schema_version は {v} で、この版の aism では読めません")
        }
        Msg::ErrUnstable(p) => {
            format!("{p} が複製の途中で変わり続けました。もう一度実行してください")
        }
        Msg::ErrOutsideRoot(p) => {
            format!("Claude Code のディレクトリの外を指すパスは受け付けません: {p}")
        }
        Msg::ErrFileMissing(p) => format!("ファイルが見つかりません: {p}"),
        Msg::ErrRollback {
            cause,
            left,
            backup,
        } => {
            let mut s = format!(
                "{cause}。書き込みを完全には元に戻せず、残ったもの: {}",
                left.join("、")
            );
            if let Some(b) = backup {
                s.push_str(&format!(" (バックアップ: {b})"));
            }
            s
        }
        Msg::ErrVerifyFailed(id) => format!("バックアップ {id} が壊れています"),
        Msg::ConfirmPrompt => "これらのファイルを書き込みますか? [y/N] ".into(),
        Msg::Aborted => "何も書き込みませんでした".into(),
        Msg::DryRun => "確認のみ (dry run): 何も書き込みませんでした".into(),
        Msg::PlanImport { session, messages } => {
            format!("セッション {session} を取り込みます ({messages} 件のメッセージ)")
        }
        Msg::PlanWrite { path, replace } => {
            if *replace {
                format!("{path} を置き換えます (先にバックアップを作ります)")
            } else {
                format!("{path} を作ります")
            }
        }
        Msg::Imported { id, path } => format!("セッション {id} として取り込みました: {path}"),
        Msg::BackupCreated { id, files, bytes } => {
            format!("バックアップ {id}: {files} ファイル、{bytes} バイト")
        }
        Msg::BackedUpFirst(id) => format!("既存のファイルを先にバックアップしました: {id}"),
        Msg::ColBackup => "バックアップ".into(),
        Msg::ColCreated => "作成 (UTC)".into(),
        Msg::ColReason => "理由".into(),
        Msg::ColFiles => "ファイル数".into(),
        Msg::ColSize => "バイト数".into(),
        Msg::NoBackups => "バックアップはありません".into(),
        Msg::VerifyOk { id, files } => {
            format!("バックアップ {id}: {files} ファイルに問題はありません")
        }
        Msg::VerifyProblem(d) => format!("問題: {d}"),
        Msg::PlanRestoreFile(p) => format!("{p} を復元します"),
        Msg::PlanUnchangedFile(p) => format!("変更なし: {p}"),
        Msg::PlanConflictFile(p) => format!("バックアップと内容が違います: {p}"),
        Msg::NothingToRestore => {
            "復元するものはありません (すべてのファイルが一致しています)".into()
        }
        Msg::Restored {
            restored,
            unchanged,
            backup,
        } => {
            let mut s = format!("{restored} ファイルを復元しました (一致済み {unchanged})");
            if let Some(b) = backup {
                s.push_str(&format!("。復元前の状態はバックアップ {b} にあります"));
            }
            s
        }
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
        WarningCode::NotImported => {
            let what = match a(0) {
                "system-message" => "システムメッセージ",
                "thinking" => "思考",
                "empty-message" => "空のメッセージ",
                other => other,
            };
            format!("取り込みでは書かなかったものがあります: {what}")
        }
        WarningCode::TimestampFilled => format!(
            "{} 番目のメッセージに時刻がないため、近いメッセージの時刻で補いました",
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
  import <ID>  セッションを Claude Code へ取り込む (--from-json FILE: JSON から取り込む)
  backup create <ID>   Claude Code のセッションの生ファイルを複製する
  backup list          バックアップの一覧
  backup verify <ID>   バックアップの複製が壊れていないか確かめる
  restore <ID>         バックアップから元の場所へ戻す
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
  --format <markdown|json|handoff>  出力形式 (既定: markdown)。handoff は、別の AI ツールの
                            チャットに貼る引き継ぎ用のテキスト (要約はせず、発言の記録を並べる)
  --max-chars <N>           handoff の長さの上限。超えるときは古い発言から省く
  -o, --output <FILE>       標準出力ではなく FILE に書く
  --force                   既存の FILE を上書きする

import のオプション:
  --from-json <FILE>        <ID> の代わりに、aism の JSON (export --format json) から取り込む
  --to <claude>             取り込み先 (既定: claude。v0.1.0 は claude のみ)
  --cwd <PATH>              取り込み後の作業ディレクトリ (既定: 元の値。無ければ必須)
  --new-id                  取り込み先の ID を新しく作る (既定は、元の ID から決まる値)
  --force                   取り込み済みのファイルを、バックアップしてから置き換える
  -y, --yes                 書き込みの確認を省く
  --dry-run                 何も書かずに、書き込む場所だけを表示する
  取り込むのは有効な枝のメッセージで、思考とシステムメッセージは書きません。
  Claude Code は保存形式を公開しておらず、取り込みの動作は Claude Code 2.1.318 でだけ確かめています (README を参照)。

backup list のオプション:
  --format <table|json>     出力形式 (既定: table)

restore のオプション:
  --force                   内容が違うファイルを、現在の状態をバックアップしてから置き換える
  -y, --yes                 書き込みの確認を省く
  --dry-run                 何も書かずに、復元の内容だけを表示する
  <ID> はバックアップの ID か、1 件に決まる先頭の部分です。

バックアップは $AISM_DATA_DIR (無ければ $XDG_DATA_HOME/aism、~/.local/share/aism) の backups/
に置きます。会話の全文が入るので、読めるのは所有者だけです。自動では削除しません。

言語の決まり方: --lang、AISM_LANG、設定ファイル、OS のロケール (LC_ALL、LC_MESSAGES、LANG)、英語の順。
設定ファイル: $AISM_CONFIG_DIR/config.json、無ければ $XDG_CONFIG_HOME/aism/、~/.config/aism/。

JSON にはツールの入力と結果が全文で入ります。秘密情報が含まれる場合があります。
export の出力先を、読み取り元のディレクトリの中にすることはできません。
import と restore だけが Claude Code のディレクトリに書き込み、既存のファイルは黙って上書きしません。
";
