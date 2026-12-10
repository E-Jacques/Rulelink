//! `recipe exec`.

use clap::Args;
use rulelink_app::Error;
use rulelink_app::recipe::{Change, SameAs, Summary};
use rulelink_app::runtime::CancellationToken;

use super::open;
use crate::presenter::Presenter;
use crate::terminal::TerminalAsker;

/// Arguments of `recipe exec`.
#[derive(Debug, Args)]
pub struct RecipeExecArgs {
    /// The identifier of the Recipe.
    pub(super) id: String,
    /// Answers the Question `<id>` in advance; everything after the first `=` is the value.
    /// Repeat it to give several values.
    #[arg(long = "answer", value_name = "ID=VALUE")]
    pub(super) answers: Vec<String>,
}

pub(super) async fn run(
    args: &RecipeExecArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let project = open(cancel, out)?;
    // Ctrl-C stops the run between two Steps rather than in the middle of a write.
    let stop = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.cancel();
        }
    });
    let summary = {
        let mut asker = TerminalAsker::new(out);
        rulelink_app::recipe::exec(&project, &args.id, &args.answers, &mut asker).await?
    };
    lines(&summary).iter().try_for_each(|line| out.log(line))
}

/// One line per change, then the totals: `Created RULE-004 (proposed): Title`,
/// `Skipped FAC-2 (Title): same statement as RULE-001`, `Not imported FAC-7 (Title): why`,
/// `1 created, 1 skipped, 1 not imported`. The last count is left out when it is zero.
fn lines(summary: &Summary) -> Vec<String> {
    let mut lines: Vec<String> = summary.changes.iter().map(line).collect();
    let count = |kind: fn(&Change) -> bool| summary.changes.iter().filter(|c| kind(c)).count();
    let created = count(|c| matches!(c, Change::Created { .. }));
    let skipped = count(|c| matches!(c, Change::Skipped { .. }));
    let not_imported = count(|c| matches!(c, Change::NotImported { .. }));
    lines.push(if not_imported == 0 {
        format!("{created} created, {skipped} skipped")
    } else {
        format!("{created} created, {skipped} skipped, {not_imported} not imported")
    });
    lines
}

fn line(change: &Change) -> String {
    match change {
        Change::Created {
            rule,
            status,
            title,
        } => format!("Created {rule} ({status}): {title}"),
        Change::Skipped {
            proposal,
            title,
            same_as,
        } => {
            let known = match same_as {
                SameAs::Rule(id) => id.to_string(),
                SameAs::Proposal(first) => first.clone(),
            };
            format!("Skipped {proposal} ({title}): same statement as {known}")
        }
        Change::NotImported {
            proposal,
            title,
            reason,
        } => format!("Not imported {proposal} ({title}): {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use rulelink_app::{DraftError, RuleId, RuleStatus};

    use super::*;

    fn id(raw: &str) -> RuleId {
        RuleId::parse(raw, "id").unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn each_change_is_a_line_then_the_totals() {
        let summary = Summary {
            changes: vec![
                Change::Created {
                    rule: id("RULE-004"),
                    status: RuleStatus::Proposed,
                    title: "Refunds".to_owned(),
                },
                Change::Skipped {
                    proposal: "proposal 2".to_owned(),
                    title: "Again".to_owned(),
                    same_as: SameAs::Rule(id("RULE-001")),
                },
                Change::Skipped {
                    proposal: "FAC-3".to_owned(),
                    title: "Twice".to_owned(),
                    same_as: SameAs::Proposal("FAC-1".to_owned()),
                },
            ],
        };
        assert_eq!(
            lines(&summary),
            [
                "Created RULE-004 (proposed): Refunds",
                "Skipped proposal 2 (Again): same statement as RULE-001",
                "Skipped FAC-3 (Twice): same statement as FAC-1",
                "1 created, 2 skipped",
            ]
        );
        assert_eq!(lines(&Summary::default()), ["0 created, 0 skipped"]);
    }

    #[test]
    fn refused_candidates_are_listed_and_counted_only_when_there_are_some() {
        let reason = DraftError::Empty { field: "title" };
        let summary = Summary {
            changes: vec![Change::NotImported {
                proposal: "FAC-7".to_owned(),
                title: " ".to_owned(),
                reason,
            }],
        };
        assert_eq!(
            lines(&summary),
            [
                "Not imported FAC-7 ( ): title must not be empty or blank".to_owned(),
                "0 created, 0 skipped, 1 not imported".to_owned(),
            ]
        );
    }
}
