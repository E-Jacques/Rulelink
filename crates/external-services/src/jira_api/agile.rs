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
    #[serde(default)]
    is_last: bool,
}

#[derive(Deserialize)]
struct RawSprint {
    id: u64,
    name: String,
    state: String,
}

impl JiraClient {
    /// Every sprint of the board `board`, active first, then future, then closed, each group
    /// in Jira's order.
    ///
    /// # Errors
    /// [`JiraError::Rejected`] with status `404` for a board that does not exist or that the
    /// credentials cannot see; any failure to reach or read Jira.
    pub async fn sprints(&self, board: u64) -> Result<Vec<Sprint>, JiraError> {
        let url = self.agile(&format!("board/{board}/sprint"));
        let mut sprints = Vec::new();
        loop {
            let start = sprints.len().to_string();
            let request = self.http.get(&url).query(&[
                ("startAt", start.as_str()),
                ("maxResults", &self.page_size.to_string()),
            ]);
            let page: SprintPage = self.http.json(request, &self.auth, &url).await?;
            // An empty page that is not the last would loop for ever.
            let done = page.is_last || page.values.is_empty();
            sprints.extend(page.values.into_iter().map(|raw| Sprint {
                id: raw.id,
                name: raw.name,
                state: SprintState::parse(&raw.state),
            }));
            if done {
                sprints.sort_by_key(|sprint| sprint.state.rank());
                return Ok(sprints);
            }
        }
    }

    /// Every issue of the sprint `sprint`, with its description as plain text.
    ///
    /// # Errors
    /// [`JiraError::Rejected`] with status `404` for an unknown sprint; any failure to reach
    /// or read Jira.
    pub async fn sprint_issues(&self, sprint: u64) -> Result<Vec<Issue>, JiraError> {
        let url = self.agile(&format!("sprint/{sprint}/issue"));
        let raw = self.issues_by_offset(&url, &[]).await?;
        Ok(raw.into_iter().map(|issue| self.issue(issue)).collect())
    }
}
