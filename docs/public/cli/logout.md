---
title: rulelink logout
description: Forget the session kept on this machine for the Remote of the project.
since: 0.3.0
---

# rulelink logout

Forgets the session that [`rulelink login`](login.md) kept for the Remote and Tenant that `rulelink.toml` names, in the keychain and in the session file. Run it from the project root to sign out, for example on a shared machine. It contacts nothing, and it succeeds when there was no session. `RULELINK_TOKEN`, the identity of a CI job and your SSH key are not affected.

## Example

```bash
rulelink logout
```

```text
Signed out of https://rules.acme.io for the Tenant acme.
```

## Exit codes

| code | meaning                                                            |
| ---- | ------------------------------------------------------------------ |
| `0`  | No session is kept any more for this Remote and Tenant.            |
| `2`  | `rulelink.toml` is missing, invalid or has no `[remote]` section.  |
| `10` | Unexpected internal error, such as a session that cannot be removed. |

## See also

- [`rulelink login`](login.md)
- [Authentication](../remote/authentication.md)
