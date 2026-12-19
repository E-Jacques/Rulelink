//! `rules edit`.

use clap::{ArgGroup, Args};
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, RuleEdit, RuleId};

use super::open;
use crate::presenter::Presenter;

/// Arguments of `rules edit`. At least one option is required.
#[derive(Debug, Args)]
#[command(group(
    ArgGroup::new("changes")
        .required(true)
        .multiple(true)
        .args(["title", "statement", "applications", "module", "covered", "excluded", "related"]),
))]
pub struct RulesEditArgs {
    /// Identifier of the `proposed` Rule to edit.
    pub(super) id: String,
    /// New short title of the Rule (1 to 120 characters).
    #[arg(long)]
    pub(super) title: Option<String>,
    /// New statement of the Rule.
    #[arg(long)]
    pub(super) statement: Option<String>,
    /// Application the Rule applies to; repeat for several. Replaces the whole list.
    #[arg(long = "app")]
    pub(super) applications: Vec<String>,
    /// New functional module of the Rule.
    #[arg(long)]
    pub(super) module: Option<String>,
    /// Case the Rule covers; repeat for several. Replaces the whole list.
    #[arg(long)]
    pub(super) covered: Vec<String>,
    /// Case the Rule explicitly excludes; repeat for several. Replaces the whole list.
    #[arg(long)]
    pub(super) excluded: Vec<String>,
    /// Identifier of a related Rule; repeat for several. Replaces the whole list.
    #[arg(long)]
    pub(super) related: Vec<String>,
}

/// A repeatable option that was not given keeps its list.
fn given<T>(values: &[T]) -> Option<&[T]> {
    (!values.is_empty()).then_some(values)
}

pub(super) async fn run(
    args: &RulesEditArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let id = RuleId::parse(&args.id, "the Rule Identifier")?;
    let related = args
        .related
        .iter()
        .map(|raw| RuleId::parse(raw, "--related"))
        .collect::<Result<Vec<_>, _>>()?;
    let edit = RuleEdit::new(
        args.title.as_deref(),
        args.statement.as_deref(),
        given(&args.applications),
        args.module.as_deref(),
        given(&args.covered),
        given(&args.excluded),
        given(&related),
    )?;
    if rulelink_app::rules::edit(&open(cancel, out).await?, &id, edit).await? {
        out.log(format_args!("Updated {id} (proposed)"))
    } else {
        out.log(format_args!(
            "{id} already has these values; nothing changed"
        ))
    }
}
