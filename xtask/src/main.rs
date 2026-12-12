//! Maintainer automation: `cargo xtask <arch|schemas|skills-lint|docs-check|release-notes>`.

mod arch;
mod docs;
mod release_notes;
mod schemas;
mod skills;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("arch") => arch::run(),
        Some("schemas") => schemas::run(args.next().as_deref() == Some("--check")),
        Some("skills-lint") => match args.next().as_deref() {
            None => skills::run(false),
            Some("--write") => skills::run(true),
            Some(other) => Err(format!(
                "skills-lint: unknown argument `{other}`, expected `--write` or nothing"
            )),
        },
        Some("docs-check") => docs::run(),
        Some("release-notes") => release_notes::run(args.next().as_deref() == Some("--check")),
        _ => Err("usage: cargo xtask <arch|schemas [--check]|skills-lint [--write]|docs-check|release-notes [--check]>".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            #[expect(
                clippy::disallowed_macros,
                reason = "a maintainer tool, never shipped: it reports to its own terminal"
            )]
            {
                eprintln!("xtask: {msg}");
            }
            ExitCode::FAILURE
        }
    }
}
