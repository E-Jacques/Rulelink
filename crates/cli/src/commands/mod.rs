//! Command groups of the CLI. No business logic here: arguments become application commands.
//!
//! Adding a command: add a variant to [`Command`] with its own `clap::Args` struct, a handler
//! `async` function returning `Result<(), Error>`, and one line in [`dispatch`]. A command that can run
//! to the end and still fail the run, like `check`, returns `Result<Outcome, Error>` instead.
//! A handler writes only through its [`Presenter`], and gets the project from [`open`].

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};

mod check;
mod citations;
mod context;
mod doctor;
mod explain;
mod format;
mod init;
mod login;
mod recipe_exec;
mod rules_add;
mod rules_edit;
mod rules_format;
mod rules_lifecycle;
mod rules_query;
mod where_cmd;

use crate::presenter::Presenter;
use check::CheckArgs;
use context::ContextArgs;
use explain::ExplainArgs;
use init::InitArgs;
use login::LoginArgs;
use recipe_exec::RecipeExecArgs;
use rulelink_app::runtime::{
    AppContext, CancellationToken, Entrypoint, Outcome, ShutdownReason, TelemetryConfig, UsageError,
};
use rulelink_app::{Error, Workspace};
use rules_add::RulesAddArgs;
use rules_edit::RulesEditArgs;
use rules_lifecycle::{RuleRefArgs, RulesObsoleteArgs};
use rules_query::{RulesListArgs, RulesSearchArgs};
use where_cmd::WhereArgs;

/// Command line grammar, derived by `clap`.
#[derive(Debug, Parser)]
#[command(name = "rulelink", version, about, arg_required_else_help = true)]
struct Cli {
    /// Says on the error output which credentials a command used for the Remote.
    #[arg(long, short, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Command,
}

/// The commands. `main` gives `lsp` its own process skeleton (see [`asks_for_the_server`]).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create `rulelink.toml` and an empty rules file in the current directory.
    Init(InitArgs),
    /// Report the Findings about the rules file and the links between Rules and code.
    ///
    /// Verifies the link between a Rule and the code, not that the code is correct.
    Check(CheckArgs),
    /// Diagnose the setup: the configuration and the rules file.
    Doctor,
    /// List the code locations that cite a Rule.
    Where(WhereArgs),
    /// Show a Rule with every field it stores and the code locations that cite it.
    Explain(ExplainArgs),
    /// List the Rules that the code in some files or directories cites, with their text.
    Context(ContextArgs),
    /// Create, inspect and change Rules.
    Rules {
        /// What to do with Rules.
        #[command(subcommand)]
        action: RulesAction,
    },
    /// Sign in to the Remote of the project and keep the session on this machine.
    Login(LoginArgs),
    /// Forget the session kept for the Remote of the project.
    Logout,
    /// Run Recipes: guided sequences of Steps, such as an import from another tool.
    Recipe {
        /// What to do with Recipes.
        #[command(subcommand)]
        action: RecipeAction,
    },
    /// Start the language server that an editor uses to open the project.
    #[cfg(feature = "lsp")]
    Lsp,
}

/// Subcommands of `recipe`.
#[derive(Debug, Subcommand)]
pub enum RecipeAction {
    /// Run a Recipe, asking its Questions in the terminal unless answered with `--answer`.
    Exec(RecipeExecArgs),
}

/// Subcommands of `rules`.
#[derive(Debug, Subcommand)]
pub enum RulesAction {
    /// Create a `proposed` Rule with a newly allocated Identifier.
    Add(RulesAddArgs),
    /// Change a `proposed` Rule and keep its Identifier.
    Edit(RulesEditArgs),
    /// Mark a `proposed` Rule as `validated`.
    Approve(RuleRefArgs),
    /// Decline a `proposed` Rule and retire its Identifier.
    Reject(RuleRefArgs),
    /// Retire a `validated` Rule, optionally recording its replacement.
    Obsolete(RulesObsoleteArgs),
    /// Rewrite the rules file into Canonical form.
    Format,
    /// List the Rules, optionally only those in one status.
    List(RulesListArgs),
    /// Find the Rules that contain a text, ignoring case and accents.
    Search(RulesSearchArgs),
}

/// Parsed command line.
#[derive(Debug)]
pub enum CliArgs {
    /// A command to run, and whether to say more (`--verbose`).
    Run(Command, bool),
    /// `--help` or `--version`: text to print, nothing to run.
    Display(String),
}

/// `Entrypoint` of the regular CLI commands.
#[derive(Debug)]
pub struct CliEntrypoint;

impl Entrypoint for CliEntrypoint {
    type Args = CliArgs;

    fn name(&self) -> &'static str {
        "rulelink"
    }

    fn parse_args(&self) -> Result<Self::Args, UsageError> {
        parse(std::env::args())
    }

    fn telemetry(&self, _args: &Self::Args) -> TelemetryConfig {
        TelemetryConfig::default()
    }

    fn build_context(
        &self,
        _args: &Self::Args,
        cancel: CancellationToken,
    ) -> Result<AppContext, Error> {
        Ok(AppContext { cancel })
    }

    async fn run(&self, ctx: &AppContext) -> Outcome {
        // `Bootstrap` already validated the command line; parsing again is side-effect free.
        let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
        let verbose = matches!(self.parse_args(), Ok(CliArgs::Run(_, true)));
        let mut presenter = Presenter::new(&mut out, &mut err).verbose(verbose);
        let result = match self.parse_args() {
            Ok(args) => dispatch(args, &ctx.cancel, &mut presenter).await,
            Err(err) => Err(Error::Internal(err.to_string())),
        };
        result.unwrap_or_else(Outcome::Failed)
    }

    fn report_failure(&self, failure: &dyn std::fmt::Display) {
        Presenter::new(&mut std::io::stdout(), &mut std::io::stderr()).error(self.name(), failure);
    }

    async fn shutdown(&self, _ctx: &AppContext, _reason: ShutdownReason) {}
}

/// The project root: the directory the command is run from.
fn project_root() -> Result<std::path::PathBuf, Error> {
    std::env::current_dir().map_err(|e| Error::Internal(e.to_string()))
}

/// Opens the project in the current directory, and shows what its configuration warns about,
/// and how its Remote was used, before the command does anything.
async fn open(cancel: &CancellationToken, out: &mut Presenter<'_>) -> Result<Workspace, Error> {
    let opened = Workspace::open(&project_root()?, cancel).await?;
    for warning in &opened.warnings {
        out.warn(warning)?;
    }
    for notice in opened.value.notices() {
        out.remote(notice)?;
    }
    Ok(opened.value)
}

/// Runs the command line. Only `check` can run to the end and still fail the run.
async fn dispatch(
    args: CliArgs,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<Outcome, Error> {
    let succeeded = |()| Outcome::Success;
    match args {
        // `clap` ends its text with the line break that `help` adds.
        CliArgs::Display(text) => out
            .help(text.strip_suffix('\n').unwrap_or(&text))
            .map(succeeded),
        CliArgs::Run(Command::Check(args), _) => check::run(&args, cancel, out).await,
        CliArgs::Run(Command::Init(args), _) => init::run(&args, cancel, out).await.map(succeeded),
        CliArgs::Run(Command::Doctor, _) => doctor::run(cancel, out).await.map(succeeded),
        CliArgs::Run(Command::Where(args), _) => {
            where_cmd::run(&args, cancel, out).await.map(succeeded)
        }
        CliArgs::Run(Command::Explain(args), _) => {
            explain::run(&args, cancel, out).await.map(succeeded)
        }
        CliArgs::Run(Command::Context(args), _) => {
            context::run(&args, cancel, out).await.map(succeeded)
        }
        CliArgs::Run(Command::Login(args), _) => {
            login::run(&args, cancel, out).await.map(succeeded)
        }
        CliArgs::Run(Command::Logout, _) => login::logout(cancel, out).map(succeeded),
        CliArgs::Run(Command::Rules { action }, _) => {
            rules(action, cancel, out).await.map(succeeded)
        }
        CliArgs::Run(
            Command::Recipe {
                action: RecipeAction::Exec(args),
            },
            _,
        ) => recipe_exec::run(&args, cancel, out).await.map(succeeded),
        #[cfg(feature = "lsp")]
        CliArgs::Run(Command::Lsp, _) => Err(Error::Internal(
            "the language server is started by `main`".to_owned(),
        )),
    }
}

/// One line per `rules` command: the handlers hold the logic.
async fn rules(
    action: RulesAction,
    cancel: &CancellationToken,
    out: &mut Presenter<'_>,
) -> Result<(), Error> {
    match action {
        RulesAction::Add(args) => rules_add::run(&args, cancel, out).await,
        RulesAction::Edit(args) => rules_edit::run(&args, cancel, out).await,
        RulesAction::Approve(args) => rules_lifecycle::approve(&args, cancel, out).await,
        RulesAction::Reject(args) => rules_lifecycle::reject(&args, cancel, out).await,
        RulesAction::Obsolete(args) => rules_lifecycle::obsolete(&args, cancel, out).await,
        RulesAction::Format => rules_format::run(cancel, out).await,
        RulesAction::List(args) => rules_query::list(&args, cancel, out).await,
        RulesAction::Search(args) => rules_query::search(&args, cancel, out).await,
    }
}

/// Whether the command line is a valid `rulelink lsp`. A wrong one is left to
/// [`CliEntrypoint`], which says what is wrong with it, as for every command.
#[cfg(feature = "lsp")]
pub fn asks_for_the_server() -> bool {
    matches!(parse(std::env::args()), Ok(CliArgs::Run(Command::Lsp, _)))
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<CliArgs, UsageError> {
    match Cli::try_parse_from(args) {
        Ok(cli) => Ok(CliArgs::Run(cli.command, cli.verbose)),
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            Ok(CliArgs::Display(err.to_string()))
        }
        Err(err) => Err(UsageError(err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(parsed: CliArgs) -> Command {
        match parsed {
            CliArgs::Run(command, _) => command,
            CliArgs::Display(text) => panic!("expected a command, got {text}"),
        }
    }

    #[test]
    fn verbose_is_accepted_after_the_command() {
        let parsed = parse(args(&["rules", "list", "-v"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(parsed, CliArgs::Run(_, true)));
        let parsed = parse(args(&["login", "--device"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(parsed, CliArgs::Run(Command::Login(_), false)));
    }

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("rulelink")
            .chain(list.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn init_uses_default_prefix() {
        let parsed = parse(args(&["init"])).unwrap_or_else(|e| panic!("{e}"));
        let Command::Init(init) = command(parsed) else {
            panic!("expected init");
        };
        assert_eq!(init.id_prefix, rulelink_app::DEFAULT_ID_PREFIX);
    }

    #[test]
    fn init_accepts_custom_prefix() {
        let parsed = parse(args(&["init", "--id-prefix", "BR"])).unwrap_or_else(|e| panic!("{e}"));
        let Command::Init(init) = command(parsed) else {
            panic!("expected init");
        };
        assert_eq!(init.id_prefix, "BR");
    }

    #[test]
    fn rules_add_collects_repeated_options() {
        let parsed = parse(args(&[
            "rules",
            "add",
            "--title",
            "T",
            "--statement",
            "S",
            "--app",
            "a",
            "--app",
            "b",
        ]))
        .unwrap_or_else(|e| panic!("{e}"));
        let Command::Rules {
            action: RulesAction::Add(add),
        } = command(parsed)
        else {
            panic!("expected rules add");
        };
        assert_eq!(add.applications, ["a", "b"]);
        assert_eq!(add.module, None);
    }

    #[test]
    fn rules_edit_needs_at_least_one_option() {
        assert!(parse(args(&["rules", "edit", "RULE-001"])).is_err());
        let parsed = parse(args(&[
            "rules",
            "edit",
            "RULE-001",
            "--covered",
            "a",
            "--covered",
            "b",
        ]))
        .unwrap_or_else(|e| panic!("{e}"));
        let Command::Rules {
            action: RulesAction::Edit(edit),
        } = command(parsed)
        else {
            panic!("expected rules edit");
        };
        assert_eq!(edit.covered, ["a", "b"]);
        assert_eq!(edit.title, None);
    }

    #[test]
    fn rules_list_and_search_parse_the_status() {
        let parsed = parse(args(&["rules", "search", "tva", "--status", "validated"]))
            .unwrap_or_else(|e| panic!("{e}"));
        let Command::Rules {
            action: RulesAction::Search(search),
        } = command(parsed)
        else {
            panic!("expected rules search");
        };
        assert_eq!(
            (search.text.as_str(), search.status),
            ("tva", Some(rulelink_app::RuleStatus::Validated))
        );
        assert!(parse(args(&["rules", "list", "--status", "draft"])).is_err());
        assert!(parse(args(&["rules", "search"])).is_err());
    }

    #[test]
    fn rules_add_requires_title_and_statement() {
        assert!(parse(args(&["rules", "add", "--title", "T"])).is_err());
        assert!(parse(args(&["rules", "add", "--statement", "S"])).is_err());
    }

    #[tokio::test]
    async fn a_displayed_text_ends_with_a_single_line_break() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let text = CliArgs::Display("usage\n\nmore\n".to_owned());
        let mut presenter = Presenter::new(&mut out, &mut err);
        dispatch(text, &CancellationToken::default(), &mut presenter)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(String::from_utf8_lossy(&out), "usage\n\nmore\n");
    }

    #[test]
    fn recipe_exec_collects_repeated_answers() {
        let parsed = parse(args(&[
            "recipe",
            "exec",
            "jira-ticket-import",
            "--answer",
            "issue=FAC-1",
            "--answer",
            "issue=FAC-2",
        ]))
        .unwrap_or_else(|e| panic!("{e}"));
        let Command::Recipe {
            action: RecipeAction::Exec(exec),
        } = command(parsed)
        else {
            panic!("expected recipe exec");
        };
        assert_eq!(exec.id, "jira-ticket-import");
        assert_eq!(exec.answers, ["issue=FAC-1", "issue=FAC-2"]);
        assert!(parse(args(&["recipe", "exec"])).is_err());
    }

    #[test]
    fn version_is_displayed_not_run() {
        assert!(matches!(
            parse(args(&["--version"])),
            Ok(CliArgs::Display(text)) if text.starts_with("rulelink ")
        ));
    }

    #[test]
    fn unknown_argument_is_a_usage_error() {
        assert!(parse(args(&["init", "--nope"])).is_err());
        assert!(parse(args(&["bogus"])).is_err());
    }

    #[test]
    fn no_argument_is_a_usage_error() {
        assert!(parse(args(&[])).is_err());
    }
}
