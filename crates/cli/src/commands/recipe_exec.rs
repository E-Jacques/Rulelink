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
    let project = open(cancel, out).await?;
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
    for warning in skipped_warnings(&summary) {
        out.notice(&warning)?;
    }
    lines(&summary).iter().try_for_each(|line| out.log(line))
}

/// One warning per proposal that was not created, as a Rule already says the same:
/// `skipped FAC-2 (Title): same statement as RULE-001`.
fn skipped_warnings(summary: &Summary) -> Vec<String> {
    summary
        .changes
        .iter()
        .filter_map(|change| match change {
            Change::Skipped {
                proposal,
                title,
                same_as,
            } => Some(format!(
                "skipped {proposal} ({title}): same statement as {}",
                known(proposal, same_as)
            )),
            _ => None,
        })
        .collect()
}

/// One line per change but the skipped ones, then the totals:
/// `Created RULE-004 (proposed): Title`, `Not imported FAC-7 (Title): why`,
/// `1 created, 1 skipped, 1 not imported`. The last count is left out when it is zero.
fn lines(summary: &Summary) -> Vec<String> {
    let mut lines: Vec<String> = summary.changes.iter().filter_map(line).collect();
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

fn line(change: &Change) -> Option<String> {
    match change {
        Change::Created {
            rule,
            status,
            title,
        } => Some(format!("Created {rule} ({status}): {title}")),
        Change::Skipped { .. } => None,
        Change::NotImported {
            proposal,
            title,
            reason,
        } => Some(format!("Not imported {proposal} ({title}): {reason}")),
    }
}

/// What a skipped proposal says the same as.
fn known(proposal: &str, same_as: &SameAs) -> String {
    match same_as {
        SameAs::Rule(id) => id.to_string(),
        // Several Rules of one issue share its name: the title tells them apart.
        SameAs::Proposal {
            proposal: first,
            title: first_title,
        } if first == proposal => format!("{first} ({first_title})"),
        SameAs::Proposal {
            proposal: first, ..
        } => first.clone(),
    }
}

#[cfg(test)]
mod tests {
    use rulelink_app::{DraftError, RuleId, RuleStatus};

    use super::*;

    fn id(raw: &str) -> RuleId {
        RuleId::parse(raw, "id").unwrap_or_else(|e| panic!("{e}"))
    }

    fn skipped(proposal: &str, title: &str, same_as: SameAs) -> Change {
        Change::Skipped {
            proposal: proposal.to_owned(),
            title: title.to_owned(),
            same_as,
        }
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
                skipped("proposal 2", "Again", SameAs::Rule(id("RULE-001"))),
            ],
        };
        assert_eq!(
            lines(&summary),
            [
                "Created RULE-004 (proposed): Refunds",
                "1 created, 1 skipped"
            ]
        );
        assert_eq!(
            skipped_warnings(&summary),
            ["skipped proposal 2 (Again): same statement as RULE-001"]
        );
        assert_eq!(lines(&Summary::default()), ["0 created, 0 skipped"]);
    }

    #[test]
    fn an_earlier_proposal_of_the_same_issue_is_told_apart_by_its_title() {
        let earlier = |proposal: &str, title: &str| SameAs::Proposal {
            proposal: proposal.to_owned(),
            title: title.to_owned(),
        };
        let summary = Summary {
            changes: vec![
                skipped("FAC-3", "Twice", earlier("FAC-1", "Once")),
                skipped("FAC-3", "Thrice", earlier("FAC-3", "Twice")),
            ],
        };
        assert_eq!(lines(&summary), ["0 created, 2 skipped"]);
        assert_eq!(
            skipped_warnings(&summary),
            [
                "skipped FAC-3 (Twice): same statement as FAC-1",
                "skipped FAC-3 (Thrice): same statement as FAC-3 (Twice)",
            ]
        );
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
