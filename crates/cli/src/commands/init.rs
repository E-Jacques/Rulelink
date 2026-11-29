//! `init`.

use clap::Args;
use rulelink_app::Error;
use rulelink_app::runtime::CancellationToken;

use crate::presenter::Presenter;

/// Arguments of `init`.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Prefix of the generated rule identifiers.
    #[arg(long, default_value = rulelink_app::DEFAULT_ID_PREFIX)]
    pub(super) id_prefix: String,
}

pub(super) async fn run(
    args: &InitArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let root = super::project_root()?;
    rulelink_app::init::init(&root, &args.id_prefix, cancel).await?;
    out.log("Initialised Rulelink: wrote rulelink.toml and rules/rules.json")
}
