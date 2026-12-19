//! `doctor`.

use rulelink_app::Error;
use rulelink_app::runtime::CancellationToken;

use super::open;
use crate::presenter::Presenter;

/// Says what is healthy. Every problem is an error of the command: `open` lists all the
/// problems of the configuration, and the Source is read only once it is accepted.
pub(super) async fn run(cancel: &CancellationToken, out: &mut Presenter<'_>) -> Result<(), Error> {
    let project = open(cancel, out).await?;
    let source_path = rulelink_app::doctor::source(&project).await?;
    out.log("rulelink.toml is valid.")?;
    if project.is_remote() {
        return out.log(format_args!(
            "The Rules and levels of {} can be read.",
            source_path.display()
        ));
    }
    out.log(format_args!(
        "The rules file {} can be read and has a supported format.",
        source_path.display()
    ))
}
