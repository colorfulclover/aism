use std::io::{stderr, stdout};
use std::process::ExitCode;

use aism_cli::{Env, run};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let code = run(&args, &Env::from_process(), &mut stdout(), &mut stderr());
    ExitCode::from(code)
}
