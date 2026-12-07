//! Asking the user before a write.

use std::io::BufRead;

use crate::messages::Msg;
use crate::output::Reporter;

/// The input of a run and whether it comes from a person at a terminal.
pub struct Terminal<'a> {
    pub input: &'a mut dyn BufRead,
    pub interactive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// There is nobody to ask: input is not a terminal and `--yes` was not given.
    Unavailable,
}

/// Asks "write these files?" unless `yes` is set. Only `y` and `yes` (any
/// case) mean yes; anything else, including end of input, means no.
pub fn confirm(term: &mut Terminal<'_>, yes: bool, rep: &mut Reporter<'_>) -> Answer {
    if yes {
        return Answer::Yes;
    }
    if !term.interactive {
        return Answer::Unavailable;
    }
    rep.prompt(Msg::ConfirmPrompt);
    let mut line = String::new();
    match term.input.read_line(&mut line) {
        Ok(n) if n > 0 && matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") => {
            Answer::Yes
        }
        _ => Answer::No,
    }
}
