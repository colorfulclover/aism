//! Headings and labels per language. Adding a language means adding a table and
//! a variant here; the exporters do not change.

use aism_core::Role;

/// Language of the headings and labels in Markdown output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Language {
    #[default]
    En,
    Ja,
}

impl Language {
    /// Reads a language tag or locale name such as `ja`, `ja-JP`, `ja_JP.UTF-8`
    /// or `en-US`. Case is ignored. Unsupported languages give `None`.
    pub fn parse(tag: &str) -> Option<Language> {
        let primary = tag.trim().split(['.', '@', '-', '_']).next()?;
        match primary.to_ascii_lowercase().as_str() {
            "en" => Some(Language::En),
            "ja" => Some(Language::Ja),
            _ => None,
        }
    }

    pub(crate) fn labels(self) -> &'static Labels {
        match self {
            Language::En => &EN,
            Language::Ja => &JA,
        }
    }
}

pub(crate) struct Labels {
    pub user: &'static str,
    pub assistant: &'static str,
    pub tool: &'static str,
    pub system: &'static str,
    pub session: &'static str,
    pub working_directory: &'static str,
    pub git_branch: &'static str,
    pub started: &'static str,
    pub updated: &'static str,
    pub messages: &'static str,
    pub thinking: &'static str,
    pub tool_call: &'static str,
    pub tool_result: &'static str,
    pub error: &'static str,
    pub abandoned_branch: &'static str,
    pub more_characters: fn(usize) -> String,
    pub handoff_intro: &'static str,
    pub handoff_omitted: fn(usize, usize) -> String,
}

impl Labels {
    pub fn role(&self, role: Role) -> &'static str {
        match role {
            Role::User => self.user,
            Role::Assistant => self.assistant,
            Role::Tool => self.tool,
            _ => self.system,
        }
    }
}

static EN: Labels = Labels {
    user: "User",
    assistant: "Assistant",
    tool: "Tool",
    system: "System",
    session: "Session",
    working_directory: "Working directory",
    git_branch: "Git branch",
    started: "Started",
    updated: "Updated",
    messages: "Messages",
    thinking: "Thinking",
    tool_call: "Tool call",
    tool_result: "Tool result",
    error: "error",
    abandoned_branch: "abandoned branch",
    more_characters: |n| format!("… ({n} more characters)"),
    handoff_intro: "The following is the record of a conversation held in another AI tool. Read it, then continue the work from where it stopped.",
    handoff_omitted: |n, max| {
        format!("The earliest {n} messages are left out to keep this within {max} characters.")
    },
};

static JA: Labels = Labels {
    user: "ユーザー",
    assistant: "アシスタント",
    tool: "ツール",
    system: "システム",
    session: "セッション",
    working_directory: "作業ディレクトリ",
    git_branch: "Git ブランチ",
    started: "開始",
    updated: "更新",
    messages: "メッセージ数",
    thinking: "思考",
    tool_call: "ツール呼び出し",
    tool_result: "ツールの結果",
    error: "エラー",
    abandoned_branch: "破棄された枝",
    more_characters: |n| format!("… (残り {n} 文字)"),
    handoff_intro: "以下は、別の AI ツールで行った会話の記録です。内容を読み、止まったところから作業を続けてください。",
    handoff_omitted: |n, max| {
        format!("長さの上限 {max} 文字に収めるため、古い発言 {n} 件を省きました。")
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_label_is_filled_in_every_language() {
        for language in [Language::En, Language::Ja] {
            let l = language.labels();
            for text in [
                l.user,
                l.assistant,
                l.tool,
                l.system,
                l.session,
                l.working_directory,
                l.git_branch,
                l.started,
                l.updated,
                l.messages,
                l.thinking,
                l.tool_call,
                l.tool_result,
                l.error,
                l.abandoned_branch,
                l.handoff_intro,
            ] {
                assert!(!text.trim().is_empty(), "{language:?}");
            }
            assert!((l.more_characters)(7).contains('7'), "{language:?}");
            let note = (l.handoff_omitted)(3, 900);
            assert!(note.contains('3') && note.contains("900"), "{language:?}");
        }
    }
}
