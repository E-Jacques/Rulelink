---
title: rulelink doctor
description: Diagnose the setup of your project: its configuration and its rules file.
since: 0.1.0
---

# rulelink doctor

Checks the setup of a project and reports every setup problem it finds at once: that `rulelink.toml` is valid, and that the rules file it names exists, can be read and has a supported `format`. Run it from the project root when another command refuses to start. It changes no file, and it does not check the Rules themselves: use [`rulelink check`](check.md) for that.

## Example

```bash
rulelink doctor
```

For a healthy project, it prints one line per check and exits with `0`:

```text
rulelink.toml is valid.
The rules file rules/rules.json can be read and has a supported format.
```

When the setup has problems, nothing is printed on the standard output. All the problems are listed on the error output, and the exit code says which kind they are:

```text
rulelink: configuration error: invalid rulelink.toml:
  - `rules.prefix`: invalid Identifier prefix `x y`: use upper-case letters, digits and `_`, starting with a letter
  - `scan.exclude` must be a list of patterns, found text
  - unknown section or key `check.bogus`; remove it, or start its name with `x-` to keep it
```

An invalid `rulelink.toml` may hide where the rules file is, so the rules file is checked only once the configuration is valid. Fix the configuration, then run `rulelink doctor` again.

A rules file that is valid JSON but does not hold Rules in the expected shape is not a setup problem: [`rulelink check`](check.md) reports it as a Finding, with its line.

## Exit codes

| code | meaning                                                                                    |
| ---- | ------------------------------------------------------------------------------------------ |
| `0`  | The setup is healthy.                                                                      |
| `2`  | `rulelink.toml` is missing, unreadable or invalid. Every problem found is listed.          |
| `3`  | The configuration is valid, but the rules file is missing, unreadable, not valid JSON or has an unsupported `format`. |
| `10` | Unexpected internal error.                                                                 |

## See also

- [`rulelink init`](init.md)
- [`rulelink check`](check.md)
- [Configuration](../concepts/configuration.md)
