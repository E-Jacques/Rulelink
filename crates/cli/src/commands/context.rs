//! `context`.

use clap::Args;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Cited, ContextReportV1, Error, RuleStatus, Standing};

use super::citations::{place, retirement};
use super::format::Format;
use super::open;
use crate::presenter::Presenter;

/// Said when no Annotation under the paths cites a Rule.
const NONE_CITED: &str = "No Rule is cited in the given paths";

/// Arguments of `context`.
#[derive(Debug, Args)]
pub struct ContextArgs {
    /// Files or directories to read, from the project root.
    #[arg(required = true, value_name = "PATH")]
    pub(super) paths: Vec<String>,
    /// The report to print: lines for people, or JSON for programs.
    #[arg(long, value_enum, default_value_t = Format::Human)]
    format: Format,
}

/// Prints the Rules that the code under the paths cites.
pub(super) async fn run(
    args: &ContextArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let cited = rulelink_app::links::context(&open(cancel, out)?, &args.paths).await?;
    match args.format {
        Format::Human => print_human(&cited, out),
        Format::Json => out.json(&ContextReportV1::new(&cited)),
    }
}

/// One block per Rule, a blank line between two, or the sentence saying there is none.
fn print_human(cited: &[Cited], out: &mut Presenter<'_>) -> Result<(), Error> {
    if cited.is_empty() {
        return out.log(NONE_CITED);
    }
    for (at, one) in cited.iter().enumerate() {
        if at > 0 {
            out.log("")?;
        }
        block(one, out)?;
    }
    Ok(())
}

/// The header, what the status means if the Rule is not to be followed, the text and the
/// places.
fn block(cited: &Cited, out: &mut Presenter<'_>) -> Result<(), Error> {
    let rule = &cited.rule;
    out.log(format_args!("{}  {}  {}", rule.id, rule.status, rule.title))?;
    // `retirement` takes a Standing to share its sentence with `where` and `explain`.
    let standing = Standing::Stored(Box::new(rule.clone()));
    if let Some(retired) = retirement(&rule.id, &standing) {
        out.log(retired)?;
    } else if rule.status == RuleStatus::Proposed {
        out.log(format_args!(
            "{} is proposed: it is not validated yet",
            rule.id
        ))?;
    }
    out.log(format_args!("Statement: {}", rule.statement))?;
    if let Some(scope) = &rule.scope {
        for (label, cases) in [("Covered", &scope.covered), ("Excluded", &scope.excluded)] {
            if !cases.is_empty() {
                out.log(format_args!("{label}: {}", cases.join(", ")))?;
            }
        }
    }
    let places: Vec<String> = cited.locations.iter().map(place).collect();
    out.log(format_args!("Cited by: {}", places.join(", ")))
}
