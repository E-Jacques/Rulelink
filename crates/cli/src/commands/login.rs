//! `login` and `logout`.

use clap::Args;
use rulelink_app::remote::SessionOf;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{Error, Flow};

use super::project_root;
use crate::presenter::Presenter;

/// Options of `login`.
#[derive(Debug, Args)]
pub struct LoginArgs {
    /// Sign in with a URL and a code to enter on another device, instead of opening a browser
    /// here.
    #[arg(long)]
    device: bool,
}

/// Signs in, showing on the error output what the person must open or enter.
pub(super) async fn run(
    args: &LoginArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    let flow = if args.device {
        Flow::Device
    } else {
        Flow::Browser
    };
    // Ctrl-C stops the wait for the sign-in.
    let stop = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.cancel();
        }
    });
    // The sign-in runs on other tasks: what it shows is written once it has ended, but for
    // the lines the person needs while it waits, which go straight to the error output.
    let mut show = |line: &str| {
        let (mut stdout, mut stderr) = (std::io::sink(), std::io::stderr());
        // A line that cannot be shown leaves the URL unknown: the sign-in then times out.
        let _ = Presenter::new(&mut stdout, &mut stderr).prompt_line(line);
    };
    let signed_in = rulelink_app::remote::login(&project_root()?, cancel, flow, &mut show).await?;
    for warning in &signed_in.warnings {
        out.warn(warning)?;
    }
    let SessionOf { url, tenant } = &signed_in.value;
    out.log(format_args!("Signed in to {url} for the Tenant {tenant}."))
}

/// Forgets the session; succeeds when there was none.
pub(super) fn logout(cancel: &CancellationToken, out: &mut Presenter<'_>) -> Result<(), Error> {
    let signed_out = rulelink_app::remote::logout(&project_root()?, cancel)?;
    for warning in &signed_out.warnings {
        out.warn(warning)?;
    }
    let (SessionOf { url, tenant }, _) = &signed_out.value;
    out.log(format_args!("Signed out of {url} for the Tenant {tenant}."))
}
