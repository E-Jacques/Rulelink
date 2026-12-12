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
/// `Skipped proposal 2 (Title): same statement as RULE-001`, `1 created, 1 skipped`.
fn lines(summary: &Summary) -> Vec<String> {
    let mut lines: Vec<String> = summary.changes.iter().map(line).collect();
    let created = summary
        .changes
        .iter()
        .filter(|change| matches!(change, Change::Created { .. }))
        .count();
    let skipped = summary.changes.len() - created;
    lines.push(format!("{created} created, {skipped} skipped"));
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
                SameAs::Proposal(first) => format!("proposal {first}"),
            };
            format!("Skipped proposal {proposal} ({title}): same statement as {known}")
        }
    }
}

#[cfg(test)]
mod tests {
    use rulelink_app::{RuleId, RuleStatus};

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
                    proposal: 2,
                    title: "Again".to_owned(),
                    same_as: SameAs::Rule(id("RULE-001")),
                },
                Change::Skipped {
                    proposal: 3,
                    title: "Twice".to_owned(),
                    same_as: SameAs::Proposal(1),
                },
            ],
        };
        assert_eq!(
            lines(&summary),
            [
                "Created RULE-004 (proposed): Refunds",
                "Skipped proposal 2 (Again): same statement as RULE-001",
                "Skipped proposal 3 (Twice): same statement as proposal 1",
                "1 created, 2 skipped",
            ]
        );
        assert_eq!(lines(&Summary::default()), ["0 created, 0 skipped"]);
    }
}
