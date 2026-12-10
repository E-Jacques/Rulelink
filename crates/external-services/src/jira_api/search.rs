//! Search by JQL, page by page: Cloud follows `nextPageToken`, Data Center `startAt`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Edition, Issue, JiraClient, JiraError, adf, wiki};

/// Fields asked for each issue.
const FIELDS: [&str; 2] = ["summary", "description"];

/// One issue as Jira sends it.
#[derive(Deserialize)]
pub(super) struct RawIssue {
    key: String,
    #[serde(default)]
    fields: RawFields,
}

#[derive(Deserialize, Default)]
struct RawFields {
    #[serde(default)]
    summary: Option<String>,
    /// ADF (Cloud) or wiki markup (Data Center), or `null`.
    #[serde(default)]
    description: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloudPage {
    #[serde(default)]
    issues: Vec<RawIssue>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DataCenterPage {
    #[serde(default)]
    issues: Vec<RawIssue>,
    // Some Cloud endpoints leave it out.
    #[serde(default)]
    total: Option<u64>,
}

impl JiraClient {
    /// Every issue `jql` matches, read page by page, with its description as plain text.
    ///
    /// # Errors
    /// [`JiraError::Rejected`] with Jira's messages for an invalid query; any failure to
    /// reach or read Jira.
    pub async fn search(&self, jql: &str) -> Result<Vec<Issue>, JiraError> {
        let raw = match self.edition {
            Edition::Cloud => self.search_cloud(jql).await?,
            Edition::DataCenter => self.search_data_center(jql).await?,
        };
        Ok(raw.into_iter().map(|issue| self.issue(issue)).collect())
    }

    async fn search_cloud(&self, jql: &str) -> Result<Vec<RawIssue>, JiraError> {
        let url = self.api("search/jql");
        let mut issues = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut body = json!({"jql": jql, "fields": FIELDS, "maxResults": self.page_size});
            if let Some(token) = &token {
                body["nextPageToken"] = json!(token);
            }
            let request = self.http.post(&url).json(&body);
            let page: CloudPage = self.http.json(request, &self.auth, &url).await?;
            issues.extend(page.issues);
            match page.next_page_token {
                // A token sent twice would loop for ever.
                Some(next) if token.as_ref() == Some(&next) => {
                    return Err(JiraError::InvalidResponse {
                        url,
                        cause: "the same nextPageToken was sent twice".to_owned(),
                    });
                }
                Some(next) => token = Some(next),
                None => return Ok(issues),
            }
        }
    }

    async fn search_data_center(&self, jql: &str) -> Result<Vec<RawIssue>, JiraError> {
        self.issues_by_offset(&self.api("search"), &[("jql", jql)])
            .await
    }

    /// Every issue of an endpoint paged by `startAt` (Data Center search, issues
    /// of a sprint), with `query` added to each request.
    pub(super) async fn issues_by_offset(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<RawIssue>, JiraError> {
        let mut issues: Vec<RawIssue> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        loop {
            let start = issues.len().to_string();
            let request = self.http.get(url).query(query).query(&[
                ("startAt", start.as_str()),
                ("maxResults", &self.page_size.to_string()),
                ("fields", &FIELDS.join(",")),
            ]);
            let page: DataCenterPage = self.http.json(request, &self.auth, url).await?;
            if page.issues.is_empty() {
                return Ok(issues);
            }
            // A server that ignores `startAt` would send the same page for ever.
            if page
                .issues
                .iter()
                .all(|issue| !seen.insert(issue.key.clone()))
            {
                return Err(JiraError::InvalidResponse {
                    url: url.to_owned(),
                    cause: format!("the page at {start} repeats issues already read"),
                });
            }
            issues.extend(page.issues);
            let read = u64::try_from(issues.len()).unwrap_or(u64::MAX);
            // Without `total`, the end is the first empty page.
            if page.total.is_some_and(|total| read >= total) {
                return Ok(issues);
            }
        }
    }

    pub(super) fn issue(&self, raw: RawIssue) -> Issue {
        // The shape of the value decides, not the edition: some endpoints of Jira Cloud send
        // wiki markup too.
        let description = match &raw.fields.description {
            Value::String(markup) => wiki::to_text(markup),
            document @ Value::Object(_) => adf::to_text(document),
            _ => String::new(),
        };
        Issue {
            url: self.issue_url(&raw.key),
            summary: raw.fields.summary.unwrap_or_default(),
            key: raw.key,
            description,
        }
    }
}
