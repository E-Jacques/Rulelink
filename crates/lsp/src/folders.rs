//! The folders open in the editor. Each one that holds a `rulelink.toml` is a project,
//! opened in the background so that the editor never waits for it.
//!
//! Projects open side by side, so a slow one does not hold up the others. An opening is not
//! cut short when its folder closes: it may just have renewed the session of a Remote, which
//! has to be kept.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use async_lsp::ClientSocket;
use async_lsp::lsp_types::Url;
use rulelink_app::runtime::CancellationToken;
use rulelink_app::{ConfigError, Error, LoadError, RuleSet, Workspace, rules};
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;

/// A project whose Rules can be read.
#[derive(Debug)]
pub struct OpenProject {
    /// Its Rules, kept so that no answer to the editor waits for a file or a Remote.
    pub rules: RuleSet,
    /// What to tell the person, though the project opened.
    pub warnings: Vec<String>,
}

/// What came out of opening a folder. The main loop receives it as an event.
#[derive(Debug)]
pub struct Opened {
    request: Request,
    /// Its project; `None` if it holds no `rulelink.toml`.
    pub result: Result<Option<OpenProject>, Error>,
}

/// A folder to open.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    uri: Url,
    /// Tells apart two openings of one folder: the first may end last.
    number: u64,
}

/// Where a folder is.
#[derive(Debug)]
enum Folder {
    /// Being read.
    Opening,
    /// Read: its Rules.
    Project(RuleSet),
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
    queue: UnboundedSender<(Request, PathBuf)>,
    /// Each folder, with the number of its last opening.
    by_uri: HashMap<Url, (u64, Folder)>,
    requested: u64,
}

impl Folders {
    /// No folder, and the [`Opener`] that opens those added later.
    pub fn new() -> (Self, Opener) {
        let (sender, receiver) = unbounded_channel();
        let folders = Self {
            queue: sender,
            by_uri: HashMap::new(),
            requested: 0,
        };
        (folders, Opener(receiver))
    }

    /// Starts opening the project at `root`, the path of `uri`, from its files as they are
    /// when its turn comes.
    pub fn open(&mut self, uri: Url, root: PathBuf) {
        self.requested += 1;
        let number = self.requested;
        self.by_uri.insert(uri.clone(), (number, Folder::Opening));
        // Refused only while the server stops.
        let _ = self.queue.send((Request { uri, number }, root));
    }

    /// Records what opening a folder gave, and returns what to tell the person. Nothing for
    /// a folder closed or opened again since.
    pub fn opened(&mut self, Opened { request, result }: Opened) -> Vec<Told> {
        let Request { uri, number } = request;
        let folder = match self.by_uri.get_mut(&uri) {
            Some((last, folder)) if *last == number => folder,
            _ => return Vec::new(),
        };
        let told = told(&name(&uri), &result);
        *folder = match result {
            Ok(Some(project)) => Folder::Project(project.rules),
            Ok(None) => Folder::NotAProject,
            Err(_) => Folder::Failed,
        };
        told
    }

    /// The Rules of the project that `document` belongs to: the deepest open folder that is a
    /// project and contains it. `None` if there is none, or if its Rules are not read.
    pub fn rules_for(&self, document: &Url) -> Option<&RuleSet> {
        let path = document.to_file_path().ok()?;
        let around = self.by_uri.iter().filter_map(|(uri, (_, folder))| {
            let root = uri.to_file_path().ok()?;
            let holds = path.starts_with(&root) && !matches!(folder, Folder::NotAProject);
            holds.then(|| (root.components().count(), folder))
        });
        match around.max_by_key(|(depth, _)| *depth)?.1 {
            Folder::Project(rules) => Some(rules),
            _ => None,
        }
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

/// Opens the projects of a [`Folders`].
#[derive(Debug)]
pub struct Opener(UnboundedReceiver<(Request, PathBuf)>);

impl Opener {
    /// Opens projects until the [`Folders`] is dropped and every opening has ended. Sends
    /// each result to `client` as an [`Opened`].
    pub async fn run(mut self, client: ClientSocket, cancel: CancellationToken) {
        let mut openings = JoinSet::new();
        while let Some((request, root)) = self.0.recv().await {
            let (client, cancel) = (client.clone(), cancel.clone());
            openings.spawn(async move {
                // Reading files, or asking a keychain, blocks: away from the threads that
                // everything else needs. A panic there is told too.
                let runtime = Handle::current();
                let opening = tokio::task::spawn_blocking(move || {
                    runtime.block_on(open_project(&root, &cancel))
                });
                let result = opening
                    .await
                    .unwrap_or_else(|cause| Err(Error::Internal(cause.to_string())));
                // Refused once the server has stopped.
                let _ = client.emit(Opened { request, result });
            });
        }
        while openings.join_next().await.is_some() {}
    }
}

/// What to say about the folder `name` once it was read.
fn told(name: &str, result: &Result<Option<OpenProject>, Error>) -> Vec<Told> {
    match result {
        Ok(Some(project)) => {
            let warnings = project.warnings.iter();
            let count = project.rules.rules.len();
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
    let rules = rules::read_source(&workspace).await?;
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
    Ok(Some(OpenProject { rules, warnings }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri() -> Url {
        Url::parse("file:///project").unwrap_or_else(|e| panic!("{e}"))
    }

    fn opened(number: u64, result: Result<Option<OpenProject>, Error>) -> Opened {
        let request = Request { uri: uri(), number };
        Opened { request, result }
    }

    #[test]
    fn a_folder_closed_while_it_opens_says_nothing() {
        let (mut folders, _opener) = Folders::new();
        folders.open(uri(), PathBuf::from("/project"));
        folders.close(&uri());
        let late = Err(Error::Internal("late".to_owned()));
        assert_eq!(folders.opened(opened(1, late)), []);
    }

    #[test]
    fn only_the_last_opening_of_a_folder_counts() {
        let (mut folders, _opener) = Folders::new();
        folders.open(uri(), PathBuf::from("/project"));
        folders.close(&uri());
        folders.open(uri(), PathBuf::from("/project"));
        assert_eq!(folders.opened(opened(2, Ok(None))).len(), 1);
        let late = Err(Error::Internal("late".to_owned()));
        assert_eq!(folders.opened(opened(1, late)), []);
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
        let told = folders.opened(opened(1, result));
        assert!(matches!(told.as_slice(), [Told::Log(_)]), "{told:?}");
        assert!(matches!(
            folders.by_uri.get(&uri()),
            Some((_, Folder::Project(rules))) if rules.rules.is_empty()
        ));
    }

    #[test]
    fn a_document_belongs_to_the_deepest_project_around_it() {
        let base = std::env::temp_dir();
        let url = |path: &str| {
            Url::from_file_path(base.join(path)).unwrap_or_else(|()| panic!("absolute: {path}"))
        };
        let mut folders = Folders::new().0;
        for (path, folder) in [
            ("a", Folder::Project(RuleSet::empty())),
            ("a/ignored", Folder::NotAProject),
            ("a/failed", Folder::Failed),
        ] {
            folders.by_uri.insert(url(path), (1, folder));
        }
        assert!(folders.rules_for(&url("a/x.rs")).is_some());
        assert!(folders.rules_for(&url("a/ignored/x.rs")).is_some());
        assert!(folders.rules_for(&url("a/failed/x.rs")).is_none());
        assert!(folders.rules_for(&url("ab/x.rs")).is_none());
        let unsaved = Url::parse("untitled:x").unwrap_or_else(|e| panic!("{e}"));
        assert!(folders.rules_for(&unsaved).is_none());
    }
}
