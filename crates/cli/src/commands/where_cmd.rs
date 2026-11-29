//! `where`.

use clap::Args;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, RuleId, Standing};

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
    match found.standing {
        Standing::RetiredWithoutRule => out.log(format_args!("{id} is retired"))?,
        Standing::Stored(status) if status.retires_identifier() => {
            out.log(format_args!("{id} is {status}: its Identifier is retired"))?;
        }
        Standing::Stored(_) if found.locations.is_empty() => {
            out.log(format_args!("{id} is not cited by any code"))?;
        }
        Standing::Stored(_) => {}
    }
    for location in &found.locations {
        out.log(format_args!("{}:{}", location.path, location.line))?;
    }
    Ok(())
}
