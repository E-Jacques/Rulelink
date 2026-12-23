# Plan 01: authenticate CI with the identity of the job (#126)

Stacked on #125 (PR #130). Surfaces: the Remote contract and `adapters/remote`. No new command or option.

## Open questions, settled

- **Order**: after `RULELINK_TOKEN`, before the session. Someone set `RULELINK_TOKEN` on purpose, while `id-token: write` may be there for another tool. Moving a job to its identity means removing the secret.
- **Platforms**: one generic exchange. Only the origin of the identity token differs: `RULELINK_ID_TOKEN` (GitLab and any other CI), then GitHub Actions' endpoint.

## Interface

`JobIdentity { http, environment, endpoint: &Value }`, one more `CredentialProvider` in `auth::providers`. One sentence: it exchanges the identity token of the CI job for a token of the Remote.

| situation                                                      | outcome       |
| -------------------------------------------------------------- | ------------- |
| no identity in the environment                                 | `Absent`      |
| the Remote offers no exchange                                  | `Unusable`    |
| exchange endpoint of another origin                            | `Unusable`    |
| `RULELINK_ID_TOKEN` not a JWT, or its audience is not only this Remote | `Refused` (exit 2) |
| GitHub or the Remote refuses                                   | `Unusable`    |
| GitHub or the Remote gives no answer, fails, or answers no JSON | `Unreachable` |

`Outcome::Expired` becomes `Outcome::Unusable`: its meaning, "credentials that do not serve, and why", now covers a refused identity too. `find` treats it the same way.

## Misuse and threat

`remote.url` comes from the repository, so a branch controls it. A token must be useless to whoever receives it:

- GitHub is asked for the audience `remote.url`: a hostile Remote gets a token only for itself.
- `RULELINK_ID_TOKEN` gets its audience in the CI file. A branch that only changes `rulelink.toml` would send a token for the real Remote to a hostile one, which could replay it. So the `aud` claim is read and compared before sending. A token with several audiences is refused: any of them could replay it.
- The discovery document cannot name an exchange on another origin.
- `ACTIONS_ID_TOKEN_REQUEST_TOKEN` goes only to `ACTIONS_ID_TOKEN_REQUEST_URL`, both set by the runner; that URL must be `https` (`http` only on the machine itself).

The signature is not checked: the Remote does it, and the check on `aud` only protects the holder of the token.

## input-boundaries

| input | checks |
| ----- | ------ |
| `RULELINK_ID_TOKEN` | trimmed, not blank, three-part JWT, `aud` the URL as written, or a list of exactly it; the token is never echoed, `aud` as one bounded line |
| `ACTIONS_ID_TOKEN_REQUEST_URL` / `_TOKEN` | both filled, `secure_url` |
| `oidc.token_exchange` | `secure_url`, origin of `remote.url` |
| the answers | a non-blank string token without control characters, of type `Bearer`; the OAuth error is shown as one bounded line |

Paths, files, arithmetic: not applicable.

## DRY

Reused: `Http::form` and `Http::json`, `secure_url`, `RemoteUrl`. Extracted: which failures mean "down, not refusing" and the wording of an OAuth error, both from `oidc.rs`, which refreshes the session with the same rules.

## Dependent tickets

None blocked by #126. #110 (API Source) would need the credentials pulled out of `[remote]`, as architecture 5.9 already says.

## Tests

Unit: every row of the table above. End to end: GitHub Actions with a fake issuer and a fake Remote that checks the token and the contract; `RULELINK_ID_TOKEN`; a hostile Remote receives nothing.
