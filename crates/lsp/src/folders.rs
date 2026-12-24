//! The folders open in the editor. Each one that holds a `rulelink.toml` is a project,
//! opened in the background so that the editor never waits for it.
//!
//! Projects open one after the other: two on one Remote would otherwise renew the same
//! session at once, and the identity provider may refuse, or revoke, a token used twice. An
//! opening is never cut short, for the same reason: the renewed session would be lost.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_lsp::ClientSocket;
use async_lsp::lsp_types::Url;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{ConfigError, Error, LoadError, Workspace, rules};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// A project whose Rules can be read.
#[derive(Debug)]
pub struct OpenProject {
    /// The project.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by hover, #138"))]
    pub workspace: Workspace,
    /// How many Rules it has.
    pub rules: usize,
    /// What to tell the person, though the project opened.
    pub warnings: Vec<String>,
}

/// What came out of opening a folder. The main loop receives it as an event.
#[derive(Debug)]
pub struct Opened {
    /// The folder.
    pub uri: Url,
    /// Its project; `None` if it holds no `rulelink.toml`.
    pub result: Result<Option<OpenProject>, Error>,
}

/// Where a folder is.
#[derive(Debug)]
enum Folder {
    /// Being read.
    Opening,
    /// Read.
    Project(
        #[cfg_attr(not(test), expect(dead_code, reason = "read by hover, #138"))] Arc<OpenProject>,
    ),
    /// Not a project.
    NotAProject,
    /// A project that cannot be opened.
    Failed,
}

/// What to tell the person at the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// A project that does not work: shown.
    Error(String),
    /// A project that works, with a reserve: shown.
    Warning(String),
    /// For whoever reads the log of the server.
    Log(String),
}

/// The folders open in the editor.
#[derive(Debug)]
pub struct Folders {
    queue: UnboundedSender<(Url, PathBuf)>,
    by_uri: HashMap<Url, Folder>,
}

impl Folders {
    /// No folder, and the [`Opener`] that opens those added later.
    pub fn new() -> (Self, Opener) {
        let (sender, receiver) = unbounded_channel();
        let folders = Self {
            queue: sender,
            by_uri: HashMap::new(),
        };
        (folders, Opener(receiver))
    }

    /// Starts opening the project at `root`, the path of `uri`, from its files as they are
    /// when its turn comes.
    pub fn open(&mut self, uri: Url, root: PathBuf) {
        self.by_uri.insert(uri.clone(), Folder::Opening);
        // Refused only while the server stops.
        let _ = self.queue.send((uri, root));
    }

    /// Records what opening a folder gave, and returns what to tell the person. Nothing for
    /// a folder closed since.
    pub fn opened(&mut self, Opened { uri, result }: Opened) -> Vec<Told> {
        let Some(folder) = self.by_uri.get_mut(&uri) else {
            return Vec::new();
        };
        let told = told(&name(&uri), &result);
        *folder = match result {
            Ok(Some(project)) => Folder::Project(Arc::new(project)),
            Ok(None) => Folder::NotAProject,
            Err(_) => Folder::Failed,
        };
        told
    }

    /// Forgets a folder.
    pub fn close(&mut self, uri: &Url) {
        self.by_uri.remove(uri);
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.by_uri.len()
    }
}

/// Opens the projects of a [`Folders`], in the order asked.
#[derive(Debug)]
pub struct Opener(UnboundedReceiver<(Url, PathBuf)>);

impl Opener {
    /// Opens projects until the [`Folders`] is dropped, or `cancel` is set and the current
    /// one is done. Sends each result to `client` as an [`Opened`].
    pub async fn run(mut self, client: ClientSocket, cancel: CancellationToken) {
        while let Some((uri, root)) = self.0.recv().await {
            if cancel.is_cancelled() {
                return;
            }
            let cancel = cancel.clone();
            // In a task of its own, so that a panic costs one project, not all the next ones.
            let opening = tokio::spawn(async move { open_project(&root, &cancel).await });
            let result = opening
                .await
                .unwrap_or_else(|cause| Err(Error::Internal(cause.to_string())));
            // Refused once the server has stopped.
            let _ = client.emit(Opened { uri, result });
        }
    }
}

/// What to say about the folder `name` once it was read.
fn told(name: &str, result: &Result<Option<OpenProject>, Error>) -> Vec<Told> {
    match result {
        Ok(Some(project)) => {
            let warnings = project.warnings.iter();
            let count = project.rules;
            warnings
                .map(|warning| Told::Warning(format!("Rulelink, project in {name}: {warning}")))
                .chain([Told::Log(format!("{name}: project open, Rules: {count}"))])
                .collect()
        }
        Ok(None) => vec![Told::Log(format!("{name}: no rulelink.toml, ignored"))],
        Err(error) => vec![Told::Error(format!(
            "Rulelink cannot open the project in {name}: {error}"
        ))],
    }
}

/// The path of a folder, as the person knows it.
fn name(uri: &Url) -> String {
    uri.to_file_path()
        .map_or_else(|()| uri.to_string(), |path| path.display().to_string())
}

/// Opens the project at `root` and reads its Rules; `None` if there is no `rulelink.toml`.
///
/// Opening a folder in an editor is not a decision to trust it: a Remote this machine does
/// not know is refused, not contacted.
async fn open_project(
    root: &Path,
    cancel: &CancellationToken,
) -> Result<Option<OpenProject>, Error> {
    let opened = match Workspace::open_known(root, cancel).await {
        Err(Error::Config(ConfigError::Load(LoadError::NotFound(_)))) => return Ok(None),
        opened => opened?,
    };
    let workspace = opened.value;
    let rules = rules::select(&workspace, None, None).await?.len();
    let settings = opened
        .warnings
        .iter()
        .map(|w| format!("rulelink.toml: {w}"));
    let notices = workspace
        .notices()
        .iter()
        .filter(|notice| !notice.is_verbose())
        .map(ToString::to_string);
    let warnings = settings.chain(notices).collect();
    Ok(Some(OpenProject {
        workspace,
        rules,
        warnings,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri() -> Url {
        Url::parse("file:///project").unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_folder_closed_while_it_opens_says_nothing() {
        let (mut folders, _opener) = Folders::new();
        folders.open(uri(), PathBuf::from("/project"));
        folders.close(&uri());
        let late = Opened {
            uri: uri(),
            result: Err(Error::Internal("late".to_owned())),
        };
        assert_eq!(folders.opened(late), []);
    }

    #[tokio::test]
    async fn an_open_project_is_kept() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let cancel = CancellationToken::default();
        rulelink_app::init::init(dir.path(), "RULE", &cancel)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let result = open_project(dir.path(), &cancel).await;

        let (mut folders, _opener) = Folders::new();
        folders.open(uri(), dir.path().to_path_buf());
        let told = folders.opened(Opened { uri: uri(), result });
        assert!(matches!(told.as_slice(), [Told::Log(_)]), "{told:?}");
        assert!(matches!(
            folders.by_uri.get(&uri()),
            Some(Folder::Project(project)) if !project.workspace.is_remote()
        ));
    }
}
