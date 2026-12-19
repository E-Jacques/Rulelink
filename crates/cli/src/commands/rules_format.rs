//! `rules format`.

use rulelink_app::rules::Formatted;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, WriteOutcome};

use super::open;
use crate::presenter::Presenter;

pub(super) async fn run(cancel: &CancellationToken, out: &mut Presenter<'_>) -> Result<(), Error> {
    let Formatted { path, outcome } =
        rulelink_app::rules::format(&open(cancel, out).await?).await?;
    let path = path.display();
    match outcome {
        WriteOutcome::Changed => out.log(format_args!("Rewrote {path} into Canonical form")),
        WriteOutcome::Unchanged => out.log(format_args!("{path} is already in Canonical form")),
    }
}
