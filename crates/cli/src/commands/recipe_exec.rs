//! `recipe exec`.

use clap::Args;
use rulelink_app::Error;
use rulelink_app::runtime::CancellationToken;

use super::open;
use crate::presenter::Presenter;
use crate::terminal::TerminalAsker;

/// Arguments of `recipe exec`.
#[derive(Debug, Args)]
pub struct RecipeExecArgs {
    /// The identifier of the Recipe.
    pub(super) id: String,
    /// Answers the Question `<id>` in advance; everything after the first `=` is the value.
    /// Repeat it to give several values.
    #[arg(long = "answer", value_name = "ID=VALUE")]
    pub(super) answers: Vec<String>,
}

pub(super) async fn run(
    args: &RecipeExecArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let project = open(cancel, out)?;
    // Ctrl-C stops the run between two Steps rather than in the middle of a write.
    let stop = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.cancel();
        }
    });
    let summary = {
        let mut asker = TerminalAsker::new(out);
        rulelink_app::recipe::exec(&project, &args.id, &args.answers, &mut asker).await?
    };
    summary.0.iter().try_for_each(|line| out.log(line))
}
