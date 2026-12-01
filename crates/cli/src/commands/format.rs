//! `--format`, the same on every command that prints a report.

use clap::ValueEnum;

/// The forms a report can take.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(super) enum Format {
    /// Lines for people.
    Human,
    /// The published JSON report, for programs.
    Json,
}
