//! `where`.

use clap::Args;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, Location, RuleId, Standing};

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

/// Why the Identifier is not in use any more, if it is retired.
pub(super) fn retirement(id: &RuleId, standing: &Standing) -> Option<String> {
    match standing {
        _ if !standing.is_retired() => None,
        Standing::Stored(rule) => Some(format!(
            "{id} is {}: its Identifier is retired",
            rule.status
        )),
        Standing::RetiredWithoutRule => Some(format!("{id} is retired")),
    }
}

/// Said in place of the locations of a Rule no Annotation cites.
pub(super) fn uncited(id: &RuleId) -> String {
    format!("{id} is not cited by any code")
}

/// `file:line`.
pub(super) fn place(location: &Location) -> String {
    format!("{}:{}", location.path, location.line)
}
