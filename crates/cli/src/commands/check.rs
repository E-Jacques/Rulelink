//! `check`.

use std::path::Path;

use clap::Args;
use rulelink_app::checks::Checked;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::runtime::Outcome;
use rulelink_app::{CodeCheck, Error, Finding, Severity};

use super::format::Format;
use super::open;
use crate::presenter::Presenter;

/// Said before the Findings while the Source has no Rules.
const NO_RULES: &str = "The rules file has no Rules yet; the code is still scanned.";

/// Said before the Findings when errors in the rules file stop the code checks.
const NOT_CHECKED: &str = "The code is not checked until the errors in the rules file are fixed.";

/// The last line of a report: what a check does not prove.
const PROMISE: &str =
    "check verifies the link between a Rule and the code, not that the code is correct.";

/// Options of `check`.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// The report to print: lines for people, or JSON for programs.
    #[arg(long, value_enum, default_value_t = Format::Human)]
    format: Format,
}

/// Prints the report; the outcome fails if it holds an error, whatever the format.
pub(super) async fn run(
    args: &CheckArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<Outcome, Error> {
    let project = open(cancel, out).await?;
    let checked = rulelink_app::checks::run(&project).await?;
    match args.format {
        Format::Human => print_human(&checked, out)?,
        Format::Json => print_json(&checked, out)?,
    }
    // The check has run: a result the Remote does not get changes nothing about it.
    if let Err(failure) = rulelink_app::checks::send(&project, &checked).await {
        out.notice(&format!("the result was not sent: {failure}"))?;
    }
    Ok(if checked.report.count(Severity::Error) > 0 {
        Outcome::ChecksFailed
    } else {
        Outcome::Success
    })
}

/// One line per Finding, the totals and what a check does not prove.
fn print_human(checked: &Checked, out: &mut Presenter<'_>) -> Result<(), Error> {
    let report = &checked.report;
    match report.code_check {
        CodeCheck::Run => {}
        CodeCheck::RunWithoutRules => out.log(NO_RULES)?,
        CodeCheck::Stopped => out.log(NOT_CHECKED)?,
    }
    for finding in &report.findings {
        out.log(line(finding, &checked.source_path))?;
    }
    out.log(format_args!(
        "{}, {}",
        counted(report.count(Severity::Error), "error"),
        counted(report.count(Severity::Warning), "warning")
    ))?;
    out.log(PROMISE)
}

/// The published JSON report, and nothing else: programs parse the whole output.
fn print_json(checked: &Checked, out: &mut Presenter<'_>) -> Result<(), Error> {
    out.json(&checked.report_v1())
}

/// `error RL001: message (file:line)`. A Finding with no Annotation points at the rules file.
fn line(finding: &Finding, source_path: &Path) -> String {
    let location = match finding.location(source_path) {
        (file, Some(line)) => format!("{file}:{line}"),
        (file, None) => file,
    };
    format!(
        "{} {}: {} ({location})",
        finding.severity,
        finding.problem.code().id(),
        finding.message()
    )
}

/// `1 error`, `0 errors`.
fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}
