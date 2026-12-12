//! Boards and sprints, through the Agile API (`/rest/agile/1.0`), the same on Cloud and Data
//! Center.

use serde::Deserialize;

use super::{Issue, JiraClient, JiraError};

/// A sprint of a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprint {
    /// Its identifier, as Jira gives it.
    pub id: u64,
    /// Its name, such as `Sprint 42`.
    pub name: String,
    /// Where it stands.
    pub state: SprintState,
}

/// Where a sprint stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SprintState {
    /// Running now.
    Active,
    /// Planned.
    Future,
    /// Ended.
    Closed,
    /// A state this version does not know, as Jira names it.
    Other(String),
}

impl SprintState {
    fn parse(state: &str) -> Self {
        match state {
            "active" => Self::Active,
            "future" => Self::Future,
            "closed" => Self::Closed,
            other => Self::Other(other.to_owned()),
        }
    }

    /// The order sprints are listed in: active first, then future, then closed.
    fn rank(&self) -> u8 {
        match self {
            Self::Active => 0,
            Self::Future => 1,
            Self::Closed => 2,
            Self::Other(_) => 3,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SprintPage {
    #[serde(default)]
    values: Vec<RawSprint>,
    /// Missing on some servers: the end is then the first empty page.
    #[serde(default)]
    is_last: bool,
}

#[derive(Deserialize)]
struct RawSprint {
    id: u64,
    name: String,
    state: String,
}

/// Active, future, closed (most recent first: Jira lists them oldest first), unknown.
fn ordered(sprints: Vec<Sprint>) -> Vec<Sprint> {
    let mut ranked: Vec<(u8, usize, Sprint)> = sprints
        .into_iter()
        .enumerate()
        .map(|(index, sprint)| {
            let order = if sprint.state == SprintState::Closed {
                usize::MAX - index
            } else {
                index
            };
            (sprint.state.rank(), order, sprint)
        })
        .collect();
    ranked.sort_by_key(|(rank, order, _)| (*rank, *order));
    ranked.into_iter().map(|(_, _, sprint)| sprint).collect()
}

impl JiraClient {
    /// Every sprint of the board `board`: active, then future in Jira's order, then closed
    /// with the most recent first, then any state this version does not know.
    ///
    /// # Errors
    /// [`JiraError::Rejected`] with Jira's message: status `404` for a board that does not
    /// exist or that the credentials cannot see, `400` for a board without sprints (Kanban),
    /// `403` without permission on it. [`JiraError::InvalidResponse`] if a page repeats
    /// sprints already read. Any failure to reach or read Jira.
    pub async fn sprints(&self, board: u64) -> Result<Vec<Sprint>, JiraError> {
        let url = self.agile(&format!("board/{board}/sprint"));
        let mut sprints = Vec::new();
        let mut seen = std::collections::HashSet::new();
        loop {
            let start = sprints.len().to_string();
            let request = self.http.get(&url).query(&[
                ("startAt", start.as_str()),
                ("maxResults", &self.page_size.to_string()),
            ]);
            let page: SprintPage = self.http.json(request, &self.auth, &url).await?;
            if page.values.is_empty() {
                return Ok(ordered(sprints));
            }
            // A server that ignores `startAt` would send the same page for ever.
            if page.values.iter().all(|raw| !seen.insert(raw.id)) {
                return Err(JiraError::InvalidResponse {
                    url,
                    cause: format!("the page at {start} repeats sprints already read"),
                });
            }
            let last = page.is_last;
            sprints.extend(page.values.into_iter().map(|raw| Sprint {
                id: raw.id,
                name: raw.name,
                state: SprintState::parse(&raw.state),
            }));
            if last {
                return Ok(ordered(sprints));
            }
        }
    }

    /// Every issue of the sprint `sprint`, with its description as plain text.
    ///
    /// # Errors
    /// [`JiraError::Rejected`] with Jira's message and status `404` for an unknown sprint;
    /// [`JiraError::InvalidResponse`] if a page repeats issues already read; any failure to
    /// reach or read Jira.
    pub async fn sprint_issues(&self, sprint: u64) -> Result<Vec<Issue>, JiraError> {
        let url = self.agile(&format!("sprint/{sprint}/issue"));
        let raw = self.issues_by_offset(&url, &[]).await?;
        Ok(raw.into_iter().map(|issue| self.issue(issue)).collect())
    }
}
