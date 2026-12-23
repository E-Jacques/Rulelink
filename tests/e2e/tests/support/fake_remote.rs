//! A fake Remote for the end-to-end tests: it serves the published contract from memory, and
//! checks every request it receives and every answer it gives against
//! `schemas/remote.openapi.json`, so the tests and the contract cannot drift apart.

#![allow(dead_code)] // Each test file uses part of it.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rulelink_e2e::{Repo, Run};
use serde_json::{Value, json};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

pub const TENANT: &str = "acme";
pub const PROJECT: &str = "payments";
pub const TOKEN: &str = "ci-token";
pub const PREFIX: &str = "PAY";

const OPENAPI: &str = include_str!("../../../../schemas/remote.openapi.json");
const OPENAPI_URL: &str =
    "https://raw.githubusercontent.com/E-Jacques/Rulelink/main/schemas/remote.openapi.json";
const RULES: &str = include_str!("../../../../schemas/rules.schema.json");
const RULES_URL: &str =
    "https://raw.githubusercontent.com/E-Jacques/Rulelink/main/schemas/rules.schema.json";
const REPORT: &str = include_str!("../../../../schemas/check-report.schema.json");
const REPORT_URL: &str =
    "https://raw.githubusercontent.com/E-Jacques/Rulelink/main/schemas/check-report.schema.json";

fn registry() -> &'static jsonschema::Registry<'static> {
    static REGISTRY: OnceLock<jsonschema::Registry<'static>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let parse = |text: &str| serde_json::from_str::<Value>(text).expect("schema is JSON");
        jsonschema::Registry::new()
            .add(OPENAPI_URL, parse(OPENAPI))
            .and_then(|r| r.add(RULES_URL, parse(RULES)))
            .and_then(|r| r.add(REPORT_URL, parse(REPORT)))
            .and_then(jsonschema::RegistryBuilder::prepare)
            .expect("the published schemas form a registry")
    })
}

/// The errors of `value` against the component `name` of the contract; empty if it conforms.
pub fn contract_errors(name: &str, value: &Value) -> Vec<String> {
    let schema = json!({"$ref": format!("{OPENAPI_URL}#/components/schemas/{name}")});
    let validator = jsonschema::options()
        .offline()
        .with_registry(registry())
        .build(&schema)
        .unwrap_or_else(|e| panic!("component {name} compiles: {e}"));
    validator
        .iter_errors(value)
        .map(|e| format!("{}: {e}", e.instance_path()))
        .collect()
}

fn conforms(name: &str, value: &Value) {
    let errors = contract_errors(name, value);
    assert!(
        errors.is_empty(),
        "{name} breaks the contract: {errors:?}\n{value:#}"
    );
}

/// What the fake holds and how it behaves; tests change it between runs.
#[derive(Debug)]
pub struct Behaviour {
    /// The Rules, as a rules file.
    pub rules: Value,
    /// The levels, by Finding name.
    pub levels: Value,
    /// The tokens accepted; a request with another one, or none, gets `401`.
    pub tokens: BTreeSet<String>,
    /// The discovery document.
    pub discovery: Value,
    /// Operations answered `501 not_implemented`: `createRule`, `replaceRule`, `sendCandidates`,
    /// `sendResult`, `readState`.
    pub not_implemented: BTreeSet<&'static str>,
    /// A message for `403` on `replaceRule`.
    pub forbid_replace: Option<String>,
    /// The bodies of the results received.
    pub results: Vec<Value>,
    /// The repository whose CI jobs may exchange their identity token at `/oauth/token`.
    pub trusted_repository: Option<String>,
    /// Replaces the whole state answer, to send something the contract does not allow.
    pub raw_state: Option<Value>,
}

/// A Remote on a loopback port.
pub struct FakeRemote {
    pub server: MockServer,
    pub behaviour: Arc<Mutex<Behaviour>>,
}

fn rule(id: &str, title: &str, statement: &str, status: &str) -> Value {
    json!({"id": id, "title": title, "statement": statement, "status": status})
}

fn error(status: u16, code: &str, message: &str) -> ResponseTemplate {
    let body = json!({"error": {"code": code, "message": message}});
    conforms("Error", &body);
    ResponseTemplate::new(status).set_body_json(body)
}

fn answer(status: u16, component: &str, body: Value) -> ResponseTemplate {
    conforms(component, &body);
    ResponseTemplate::new(status).set_body_json(body)
}

impl FakeRemote {
    /// A Remote holding one `validated` Rule, `PAY-001`, and the level `orphan-rule = "off"`,
    /// accepting [`TOKEN`].
    pub async fn start() -> Self {
        // Not pooled: dropping it closes the port, which the offline tests rely on.
        let server = MockServer::builder().start().await;
        let behaviour = Arc::new(Mutex::new(Behaviour {
            rules: json!({
                "format": 1,
                "sequences": {PREFIX: 1},
                "rules": [rule("PAY-001", "Refunds", "A refund never exceeds the payment.", "validated")],
            }),
            levels: json!({"orphan-rule": "off"}),
            tokens: BTreeSet::from([TOKEN.to_owned()]),
            discovery: json!({"contract": 1}),
            not_implemented: BTreeSet::new(),
            forbid_replace: None,
            results: Vec::new(),
            trusted_repository: None,
            raw_state: None,
        }));
        let shared = Arc::clone(&behaviour);
        let url = server.uri();
        Mock::given(wiremock::matchers::any())
            .respond_with(move |request: &Request| respond(&shared, &url, request))
            .mount(&server)
            .await;
        Self { server, behaviour }
    }

    /// Changes what the Remote holds or does.
    pub fn with(&self, change: impl FnOnce(&mut Behaviour)) {
        change(&mut self.behaviour.lock().expect("lock"));
    }

    /// `url` as written in `rulelink.toml`.
    pub fn url(&self) -> String {
        self.server.uri()
    }

    /// The `[remote]` section naming this Remote.
    pub fn section(&self) -> String {
        format!(
            "[remote]\nurl = \"{}\"\ntenant = \"{TENANT}\"\nproject = \"{PROJECT}\"\n",
            self.url()
        )
    }

    /// The Rules the Remote holds now.
    pub fn rules(&self) -> Vec<Value> {
        let behaviour = self.behaviour.lock().expect("lock");
        behaviour.rules["rules"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// The result bodies received.
    pub fn results(&self) -> Vec<Value> {
        self.behaviour.lock().expect("lock").results.clone()
    }

    /// Every request received, as `METHOD path`.
    pub async fn requests(&self) -> Vec<String> {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|r| format!("{} {}", r.method, r.url.path()))
            .collect()
    }

    /// The `Authorization` headers received, in order.
    pub async fn authorizations(&self) -> Vec<String> {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.headers.get("authorization"))
            .filter_map(|v| v.to_str().ok().map(str::to_owned))
            .collect()
    }
}

fn respond(behaviour: &Mutex<Behaviour>, url: &str, request: &Request) -> ResponseTemplate {
    let mut b = behaviour.lock().expect("lock");
    let path = request.url.path();
    if request.method.as_str() == "GET" && path == "/.well-known/rulelink" {
        return answer(200, "Discovery", b.discovery.clone());
    }
    if request.method.as_str() == "POST" && path == "/oauth/token" {
        return exchange(&b, url, request);
    }
    let (operation, route) = match route(&b, request) {
        Ok(found) => found,
        Err(refusal) => return refusal,
    };
    let body = || -> Value { serde_json::from_slice(&request.body).expect("a JSON body") };
    match operation {
        "readState" => match &b.raw_state {
            Some(raw) => ResponseTemplate::new(200).set_body_json(raw.clone()),
            None => answer(
                200,
                "State",
                json!({"rules": b.rules.clone(), "levels": b.levels.clone()}),
            ),
        },
        "createRule" => create_rule(&mut b, &body()),
        "replaceRule" => replace_rule(&mut b, &route, body()),
        "sendCandidates" => candidates(&mut b, &body()),
        "sendResult" => {
            let sent = body();
            conforms("CheckResult", &sent);
            b.results.push(sent);
            ResponseTemplate::new(202)
        }
        _ => unreachable!(),
    }
}

/// An identity token as a CI issues it. The signature is not a real one: the fake Remote
/// checks the claims only.
pub fn identity_token(claims: &Value) -> String {
    let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let header = json!({"alg": "RS256", "typ": "JWT"});
    format!("{}.{}.c2lnbmF0dXJl", part(&header), part(claims))
}

/// Exchanges an identity token whose audience is this Remote (`url`) and whose repository is
/// trusted for [`TOKEN`].
fn exchange(b: &Behaviour, url: &str, request: &Request) -> ResponseTemplate {
    let mut form = request.url.clone();
    form.set_query(Some(&String::from_utf8_lossy(&request.body)));
    let sent: serde_json::Map<String, Value> = form
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), json!(value)))
        .collect();
    let sent = Value::Object(sent);
    conforms("TokenExchange", &sent);
    assert_eq!(
        sent["resource"],
        json!(format!("{url}/v1/tenants/{TENANT}/projects/{PROJECT}"))
    );
    let claims = sent["subject_token"]
        .as_str()
        .and_then(|token| token.split('.').nth(1))
        .and_then(|part| URL_SAFE_NO_PAD.decode(part).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .expect("a JWT");
    let trusted = b.trusted_repository.as_ref().map(|name| json!(name));
    if claims["aud"] != json!(url) || Some(&claims["repository"]) != trusted.as_ref() {
        let refusal = json!({
            "error": "invalid_request",
            "error_description": "This repository may not use payments.",
        });
        return answer(400, "OAuthError", refusal);
    }
    let granted = json!({
        "access_token": TOKEN,
        "issued_token_type": "urn:ietf:params:oauth:token-type:access_token",
        "token_type": "Bearer",
        "expires_in": 300,
    });
    answer(200, "ExchangedToken", granted)
}

/// The operation `request` asks for and its path under the project, or the refusal of an
/// unknown path, a missing token or an operation this Remote does not implement.
fn route(b: &Behaviour, request: &Request) -> Result<(&'static str, String), ResponseTemplate> {
    let base = format!("/v1/tenants/{TENANT}/projects/{PROJECT}");
    let Some(route) = request.url.path().strip_prefix(&base) else {
        return Err(error(404, "not_found", "No such Tenant or project."));
    };
    let token = request
        .headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if !token.is_some_and(|t| b.tokens.contains(t)) {
        return Err(error(
            401,
            "unauthenticated",
            "Sign in with rulelink login.",
        ));
    }
    let operation = match (request.method.as_str(), route) {
        ("GET", "/state") => "readState",
        ("POST", "/rules") => "createRule",
        ("POST", "/candidates") => "sendCandidates",
        ("POST", "/results") => "sendResult",
        ("PUT", r) if r.starts_with("/rules/") => "replaceRule",
        _ => return Err(error(404, "not_found", "No such endpoint.")),
    };
    if b.not_implemented.contains(operation) {
        return Err(error(
            501,
            "not_implemented",
            "This Remote does not do that.",
        ));
    }
    Ok((operation, route.to_owned()))
}

fn create_rule(b: &mut Behaviour, sent: &Value) -> ResponseTemplate {
    conforms("CreateRule", sent);
    let id = allocate(b);
    let mut stored = sent["rule"].clone();
    stored["id"] = json!(id);
    stored["status"] = json!("proposed");
    push(b, stored.clone());
    answer(201, "StoredRule", json!({"rule": stored}))
}

fn replace_rule(b: &mut Behaviour, route: &str, sent: Value) -> ResponseTemplate {
    conforms("StoredRule", &sent);
    if let Some(message) = &b.forbid_replace {
        return error(403, "forbidden", message);
    }
    let id = route.trim_start_matches("/rules/").to_owned();
    if let Some(rules) = b.rules["rules"].as_array_mut() {
        for stored in rules.iter_mut().filter(|r| r["id"] == json!(id)) {
            *stored = sent["rule"].clone();
        }
    }
    answer(200, "StoredRule", sent)
}

/// Creates each candidate whose statement no Rule has; names the Rule that has it otherwise.
fn candidates(b: &mut Behaviour, sent: &Value) -> ResponseTemplate {
    conforms("Candidates", sent);
    let mut results = Vec::new();
    for candidate in sent["candidates"].as_array().cloned().unwrap_or_default() {
        let draft = &candidate["rule"];
        let same = b.rules["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["statement"] == draft["statement"])
            .map(|r| r["id"].clone());
        let mut result = json!({"label": candidate["label"], "title": draft["title"]});
        if let Some(existing) = same {
            result["duplicate_of"] = existing;
        } else {
            let id = allocate(b);
            let mut stored = draft.clone();
            stored["id"] = json!(id);
            stored["status"] = json!("proposed");
            push(b, stored);
            result["created"] = json!(id);
        }
        results.push(result);
    }
    answer(200, "CandidateResults", json!({"results": results}))
}

fn allocate(b: &mut Behaviour) -> String {
    let next = b.rules["sequences"][PREFIX].as_u64().unwrap_or(0) + 1;
    b.rules["sequences"][PREFIX] = json!(next);
    format!("{PREFIX}-{next:03}")
}

fn push(b: &mut Behaviour, rule: Value) {
    if let Some(rules) = b.rules["rules"].as_array_mut() {
        rules.push(rule);
    }
}

/// A repository whose `rulelink.toml` names `remote`, and its own folders standing for the
/// user's cache and configuration folders.
pub struct RemoteRepo {
    pub repo: Repo,
    pub home: tempfile::TempDir,
    /// The Remote [`TOKEN`] is given for, in `RULELINK_TOKEN_URL`.
    pub token_url: String,
}

impl RemoteRepo {
    pub fn new(remote: &FakeRemote) -> Self {
        Self {
            token_url: remote.url(),
            ..Self::with_config(&format!("version = 1\n\n{}", remote.section()))
        }
    }

    pub fn with_config(config: &str) -> Self {
        let repo = Repo::new();
        repo.write("rulelink.toml", config);
        Self {
            repo,
            home: tempfile::tempdir().expect("home"),
            token_url: String::new(),
        }
    }

    /// The environment of a person's machine: the user folders point into `home`, the
    /// session is kept in a file, and `extra` is added.
    pub fn env(&self, extra: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
        let home = self.home.path();
        let mut env = vec![
            ("HOME", home.display().to_string()),
            ("USERPROFILE", home.display().to_string()),
            ("XDG_CACHE_HOME", home.join("cache").display().to_string()),
            ("XDG_CONFIG_HOME", home.join("config").display().to_string()),
            ("LOCALAPPDATA", home.join("local").display().to_string()),
            ("APPDATA", home.join("roaming").display().to_string()),
            ("RULELINK_SESSION_STORE", "file".to_owned()),
        ];
        env.extend(extra.iter().cloned());
        env
    }

    /// Runs `rulelink <args>` with [`TOKEN`] in `RULELINK_TOKEN`, given for the Remote.
    pub fn run(&self, args: &[&str]) -> Run {
        self.run_env(args, &self.token())
    }

    /// `RULELINK_TOKEN` and `RULELINK_TOKEN_URL` for [`TOKEN`].
    pub fn token(&self) -> [(&'static str, String); 2] {
        [
            ("RULELINK_TOKEN", TOKEN.to_owned()),
            ("RULELINK_TOKEN_URL", self.token_url.clone()),
        ]
    }

    /// Runs `rulelink <args>` with `extra` added to [`RemoteRepo::env`].
    pub fn run_env(&self, args: &[&str], extra: &[(&'static str, String)]) -> Run {
        let env = self.env(extra);
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.repo.run_with(args, &pairs)
    }

    /// Every file under the cache folder, relative to it, `/`-separated.
    pub fn cache_files(&self) -> Vec<String> {
        let mut found = Vec::new();
        let root = self.home.path();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if let Ok(rel) = path.strip_prefix(root) {
                    let rel: Vec<String> = rel
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    found.push(rel.join("/"));
                }
            }
        }
        found.sort();
        found
    }
}
