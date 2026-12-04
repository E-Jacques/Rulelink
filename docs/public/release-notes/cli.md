---
title: CLI release notes
description: What changed in each version of the Rulelink CLI.
---

# CLI release notes

What changed in each version of the Rulelink CLI, breaking changes first. These notes are generated from commit messages.

## 0.1.0

Released 2026-12-04.

### Breaking

- Refuse every mistake in rulelink.toml and report them at once

  Migration: an unknown section or key in rulelink.toml, which only warned or was ignored, is now a configuration error, and so is a section written as a list. Every command that reads the file checks scan.exclude patterns.

- Report errors in the rules file with rulelink check

  Migration: rulelink-check::check takes a Source; Report::no_rules is replaced by code_check, Finding::rule is optional, Finding::location is replaced by place, and Levels::set returns a Result. rulelink-adapter-json reports a wrong shape as Error::WrongShape, and UnsupportedFormat::found is a u64.

- Treat every rules storage the same way and exit 3 when it cannot be written

  Migration: a rules file that cannot be written exits with 3 instead of 10, and the rules file is now scanned for Annotations unless .rulelinkignore lists it. The APIs of rulelink-adapter-json, rulelink-adapter-scan-fs, rulelink-config, rulelink-check and rulelink-app changed.

- Never change the wrong Rule or bring a Retired identifier back into use

  Migration: LifecycleError has two new variants and app::links::Located::status became standing.

- Never let the rules file or a file name drive the terminal or forge results

  Migration: the human report of check names the rules file from the project root with /, whatever source.path writes.

- Add rulelink import file

  Migration: `rules add` refuses a value holding a control character other than a line feed or a tab.

- Add rules edit and run the lifecycle through one table

  Migration: `RuleSet::retired`, `Standing`, `RuleSet::standing`, `LifecycleError::ListedAsRetired` and finding code `ReusedRetiredId` are removed; `RuleSet::find` returns `Result&lt;Option&lt;&Rule>, SharedIdentifier>`; the `action` of `LifecycleError` is an `Action`.

- Accept a $schema key in the rules file and write it on init

  Migration: rulelink_model::RuleSet has a new public field, schema.


### Added

- Add init command, Rule model v1 and canonical Source writer
- Add the rules add command
- Add rules approve, reject and obsolete
- Search and filter Rules, and record related Rules
- Add rules format
- Add where and the annotation scan
- Add rulelink check, reporting broken links between Rules and code
- Add check --format json with a published report schema
- Add rulelink explain
- Add rulelink context
- Add rulelink doctor
