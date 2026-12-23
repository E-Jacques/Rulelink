# A Remote holds the Source, the levels and the results; the CLI checks locally

Teams with several repositories want one place that holds their Rules and their check policy, and that collects what each repository finds, instead of a `rules.json` and a `[check.levels]` copied into every repository. So a project may delegate to a **Remote**: a server that follows a contract Rulelink publishes, and that Rulelink does not build. `rulelink.toml` names it in a `[remote]` section (`url`, `tenant`, `project`); with that section, `[source]`, `rules.prefix` and `[check.levels]` are refused, since each setting has one home. `[scan]`, `[recipe.<id>]` and `[adapters]` stay local: they describe the repository or the machine. Every check and every Recipe still runs on the developer's machine; only the data moves.

- **Contract**: HTTP and JSON, described by a versioned OpenAPI document under `schemas/`. An unauthenticated `GET /.well-known/rulelink` gives the contract version, the SSH address, the OIDC issuer and client, and the token exchange endpoint. Rulelink ships the contract and a fake server for its own tests, not a production server.
- **Reading**: every command asks the Remote for the current state (Rules, the record used to number them, levels) and keeps it in a cache in the user's cache folder, outside the repository. When the Remote cannot be reached, the command uses the cache with a warning; with no cache either, it stops with exit code 4. A successful write refreshes the cache.
- **Writing**: commands that change Rules write through the Remote, which allocates Identifiers. A Recipe sends candidate Rules; the Remote creates the `proposed` Rules and names each duplicate it skips, which the CLI shows as a warning.
- **Results**: every `check` sends its `rulelink/check-report/v1` report, the SHA of the last commit, and whether at least one scanned file is not committed. Nothing more: the Remote knows who sent it from the authentication, and decides what to keep. A failed send is a warning; it never changes the exit code.
- **Authentication**, first match wins: `RULELINK_TOKEN`, sent only when `RULELINK_TOKEN_URL` names the Remote of `rulelink.toml`, so that a repository cannot draw the token to its own host; the identity token of a CI job (`RULELINK_ID_TOKEN`, or asked of GitHub Actions), whose audience must be the Remote, exchanged on the Remote's own host for a short-lived token (RFC 8693), so that CI stores no secret; the session of `rulelink login` (OIDC, authorization code with PKCE, or device code with `--device`), kept in the OS keychain or, on Linux and without one, in a file only the user can read; an SSH key, through `ssh <address> rulelink-authenticate <tenant>/<project>`, which returns a short-lived token for HTTPS.
- **Mismatches**: a Remote answers "not implemented" to what it cannot do; for a command whose purpose it is, that is exit code 4, while for the send of `check` it is a warning. A Remote setting the CLI cannot understand (a missing field, an unknown level on a known Finding) stops every command with exit code 4. An unknown key is accepted; an unknown Finding name is ignored with a warning. Every message names what failed and what to do next.

## Considered options

- A snapshot versioned in Git, read offline by `check` (as ADR-008 of the architecture dossier does for a Source on Jira): rejected for the Remote. The Remote is meant to carry the load, and a snapshot committed by each repository would drift from it. ADR-008 still applies to a Source on Jira.
- Local settings overriding the Remote's: rejected, two repositories of one project could apply different policies unseen.
- The CLI allocating Identifiers with a local prefix: rejected, two repositories writing to one project at the same time would allocate the same Identifier.
- Sending results only on request (`check --report`): rejected, the Remote can tell kinds of users apart and filter on its side.
- A second transport carrying the whole contract over SSH, or a JSON-RPC contract like external adapters: rejected, a server author would implement two transports or a less common protocol. SSH only issues a token.
- Rulelink shipping a reference server: rejected, a multi-tenant server is another product for a project run by one person (ADR-0001).

## Consequences

- `check`, `explain`, `where` and `context` call the network when a Remote is configured, which reverses the rule of the architecture dossier (00, section 9.5) for that case. Without `[remote]`, nothing changes: no account, no network.
- With a Remote, a `check` is no longer reproducible for a given commit: it depends on the Remote's state when it runs.
- For a Remote, Identifiers are allocated by the Remote, not by the caller as ADR-0007 states for Storage adapters.
- Remote errors and "not implemented" share exit code 4 with network and authentication errors; the message tells them apart.
- A generic Source over HTTP (an API Source) is a separate Storage adapter, not a Remote; the Source part of the contract is designed so that it can reuse it.
