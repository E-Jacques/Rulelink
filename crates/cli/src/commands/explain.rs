//! `explain`.

use clap::Args;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, Location, Rule, RuleId, Standing};

use super::open;
use super::where_cmd::{place, retirement, uncited};
use crate::presenter::Presenter;

/// Arguments of `explain`.
#[derive(Debug, Args)]
pub struct ExplainArgs {
    /// Identifier of the Rule to explain.
    pub(super) id: String,
}

/// Prints the Rule with each field it stores, then the places that cite it.
pub(super) async fn run(
    args: &ExplainArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let id = RuleId::parse(&args.id, "the Rule Identifier")?;
    let found = rulelink_app::links::locate(&open(cancel, out)?, &id).await?;
    let retired = retirement(&id, &found.standing);
    match &found.standing {
        Standing::Stored(rule) => {
            out.log(format_args!("{}  {}  {}", rule.id, rule.status, rule.title))?;
            if let Some(retired) = retired {
                out.log(retired)?;
            }
            for (label, value) in fields(rule) {
                out.log(format_args!("{label}: {value}"))?;
            }
            out.log("")?;
            citations(&id, &found.locations, out)
        }
        // There is no Rule to show: only the places still citing the Identifier, if any.
        Standing::RetiredWithoutRule => {
            if let Some(retired) = retired {
                out.log(retired)?;
            }
            if found.locations.is_empty() {
                return Ok(());
            }
            out.log("")?;
            citations(&id, &found.locations, out)
        }
    }
}

/// `Cited by:` and one `file:line` per Annotation, or the sentence saying there is none.
fn citations(id: &RuleId, locations: &[Location], out: &mut Presenter<'_>) -> Result<(), Error> {
    if locations.is_empty() {
        return out.log(uncited(id));
    }
    out.log("Cited by:")?;
    for location in locations {
        out.log(place(location))?;
    }
    Ok(())
}

/// The label and value of each field the Rule stores after its title and status, in the
/// order of the rules file. A field the Rule does not store is left out.
fn fields(rule: &Rule) -> Vec<(&'static str, String)> {
    let scope = rule.scope.as_ref();
    let listed = |values: &[String]| (!values.is_empty()).then(|| values.join(", "));
    let ids = |ids: &[RuleId]| listed(&ids.iter().map(ToString::to_string).collect::<Vec<_>>());
    [
        ("Statement", Some(rule.statement.clone())),
        ("Applications", listed(&rule.applications)),
        ("Module", rule.module.clone()),
        ("Covered", scope.and_then(|s| listed(&s.covered))),
        ("Excluded", scope.and_then(|s| listed(&s.excluded))),
        (
            "Origin",
            rule.origin.as_ref().map(|origin| {
                [
                    Some(&origin.kind),
                    origin.reference.as_ref(),
                    origin.url.as_ref(),
                ]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" ")
            }),
        ),
        ("Related", ids(&rule.related)),
        (
            "Superseded by",
            rule.superseded_by.as_ref().map(ToString::to_string),
        ),
    ]
    .into_iter()
    .filter_map(|(label, value)| value.map(|value| (label, value)))
    .collect()
}
