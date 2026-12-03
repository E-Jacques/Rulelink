//! `doctor`.

use rulelink_app::Error;
use rulelink_app::runtime::CancellationToken;

use super::project_root;
use crate::presenter::Presenter;

/// Says what is healthy; every problem is an error of the command, listed on the error output.
pub(super) async fn run(cancel: &CancellationToken, out: &mut Presenter<'_>) -> Result<(), Error> {
    let diagnosis = rulelink_app::doctor::run(&project_root()?, cancel).await?;
    for warning in &diagnosis.warnings {
        out.warn(warning)?;
    }
    out.log("rulelink.toml is valid.")?;
    out.log(format_args!(
        "The rules file {} can be read and has a supported format.",
        diagnosis.source_path.display()
    ))
}
