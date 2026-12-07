use std::io::{IsTerminal, stderr, stdin, stdout};
use std::process::ExitCode;

use aism_cli::{Env, Terminal, run_with_input};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let stdin = stdin();
    let interactive = stdin.is_terminal() && stderr().is_terminal();
    let mut input = stdin.lock();
    let mut term = Terminal {
        input: &mut input,
        interactive,
    };
    let code = run_with_input(
        &args,
        &Env::from_process(),
        &mut term,
        &mut stdout(),
        &mut stderr(),
    );
    ExitCode::from(code)
}
