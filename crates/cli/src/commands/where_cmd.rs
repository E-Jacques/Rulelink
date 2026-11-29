//! `where`.

use clap::Args;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, RuleId};

use super::citations::{place, retirement, uncited};
use super::open;
use crate::presenter::Presenter;

/// Arguments of `where`.
#[derive(Debug, Args)]
pub struct WhereArgs {
    /// Identifier of the Rule to look for.
    pub(super) id: String,
}

/// Prints `file:line` for each Annotation citing the Rule, or says why there is none.
pub(super) async fn run(
    args: &WhereArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let id = RuleId::parse(&args.id, "the Rule Identifier")?;
    let found = rulelink_app::links::locate(&open(cancel, out)?, &id).await?;
    if let Some(retired) = retirement(&id, &found.standing) {
        out.log(retired)?;
    } else if found.locations.is_empty() {
        out.log(uncited(&id))?;
    }
    for location in &found.locations {
        out.log(place(location))?;
    }
    Ok(())
}
