//! `import file`.

use std::path::PathBuf;

use clap::Args;
use rulelink_app::Error;
use rulelink_app::import::{Imported, Outcome, SameStatement};
use rulelink_app::runtime::CancellationToken;

use super::open;
use crate::presenter::Presenter;

/// Arguments of `import file`.
#[derive(Debug, Args)]
pub struct ImportFileArgs {
    /// Path of the proposals file, relative to the current directory (at most 2 MiB).
    pub(super) path: PathBuf,
    /// Print what would be created and skipped, and change nothing.
    #[arg(long)]
    pub(super) dry_run: bool,
}

pub(super) async fn run(
    args: &ImportFileArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let project = open(cancel, out)?;
    let outcomes = rulelink_app::import::file(&project, &args.path, args.dry_run).await?;
    for outcome in &outcomes {
        out.log(line(outcome, args.dry_run))?;
    }
    let created = outcomes
        .iter()
        .filter(|o| matches!(o.result, Imported::Created(_)))
        .count();
    let skipped = outcomes.len() - created;
    if args.dry_run {
        out.log(format_args!("{created} to create, {skipped} to skip"))?;
        out.log("Nothing was changed (dry run).")
    } else {
        out.log(format_args!("{created} created, {skipped} skipped"))
    }
}

/// `Created RULE-004 (proposed): Title`, or `Skipped proposal 2 (Title): same statement as …`.
fn line(outcome: &Outcome, dry_run: bool) -> String {
    let Outcome {
        number,
        title,
        result,
    } = outcome;
    match (result, dry_run) {
        (Imported::Created(id), false) => format!("Created {id} (proposed): {title}"),
        (Imported::Created(id), true) => format!("Would create {id} (proposed): {title}"),
        (Imported::Skipped(same), dry_run) => {
            let verb = if dry_run { "Would skip" } else { "Skipped" };
            let known = match same {
                SameStatement::Rule(id) => id.to_string(),
                SameStatement::Proposal(first) => format!("proposal {first}"),
            };
            format!("{verb} proposal {number} ({title}): same statement as {known}")
        }
    }
}
