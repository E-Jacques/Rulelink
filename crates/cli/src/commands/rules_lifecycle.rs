//! `rules approve`, `rules reject` and `rules obsolete`.

use clap::Args;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, RuleId};

use super::open;
use crate::presenter::Presenter;

/// Arguments of `rules approve` and `rules reject`.
#[derive(Debug, Args)]
pub struct RuleRefArgs {
    /// Identifier of the Rule.
    pub(super) id: String,
}

/// Arguments of `rules obsolete`.
#[derive(Debug, Args)]
pub struct RulesObsoleteArgs {
    /// Identifier of the Rule to retire.
    pub(super) id: String,
    /// Identifier of the Rule that replaces it.
    #[arg(long)]
    pub(super) superseded_by: Option<String>,
}

pub(super) async fn approve(
    args: &RuleRefArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let id = RuleId::parse(&args.id, "the Rule Identifier")?;
    rulelink_app::rules::approve(&open(cancel, out).await?, &id).await?;
    out.log(format_args!("{id} is now validated"))
}

pub(super) async fn reject(
    args: &RuleRefArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let id = RuleId::parse(&args.id, "the Rule Identifier")?;
    rulelink_app::rules::reject(&open(cancel, out).await?, &id).await?;
    out.log(format_args!(
        "{id} is now rejected; its Identifier is retired"
    ))
}

pub(super) async fn obsolete(
    args: &RulesObsoleteArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let id = RuleId::parse(&args.id, "the Rule Identifier")?;
    let replacement = args
        .superseded_by
        .as_deref()
        .map(|raw| RuleId::parse(raw, "--superseded-by"))
        .transpose()?;
    rulelink_app::rules::obsolete(&open(cancel, out).await?, &id, replacement.as_ref()).await?;
    out.log(format_args!(
        "{id} is now obsolete; its Identifier is retired"
    ))
}
