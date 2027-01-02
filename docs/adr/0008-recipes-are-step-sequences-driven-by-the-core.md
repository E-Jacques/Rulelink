# Recipes are sequences of Steps driven by the core

Teams should not have to write in advance what to import, such as one Jira issue: they want to be guided, for example from the current sprint to one issue. Each team works differently (Jira, GitHub, GitLab, its own tools), and the need goes beyond import (export, changes). So we add Recipes: a Recipe is a sequence of Steps that leads to a result, and knows by itself which services and adapters to use. The core runs it: it calls `next` with the whole history (Questions, Answers and the Recipe's memos) until the Recipe is done, and passes each Question to the application, which asks it in its own way. A Recipe keeps no state and never talks to the application. It reads outside services with its own code and writes through the project's Source, which the core gives it. Every import becomes a Recipe, run with `rulelink recipe exec <id>`: `rulelink import file` is replaced by the `file-import` Recipe, and the planned `import jira`, `import csv`, `import github` and `import gitlab` commands are not built. Design in [11](../architecture/11-recipes.md).

## Considered options

- One import pipeline with a fixed skeleton (select, fetch, extract, reconcile, write), where a Recipe only fills the select step: rejected. It covers import only, and each source would need a Storage adapter that reads items.
- The Recipe drives and pauses on each Question: rejected. The core would not know where a run stands, and a Recipe would keep its own state.
- The Recipe hands its Rules to the core, which writes them with the import invariants: rejected. The Recipe holds the logic, including how it writes.
- Exploring an outside service as a capability of Storage adapters: rejected. Listing sprints is not reading Rules or Imported items.
- A declarative recipe file (TOML): rejected as the base. Anyone can write a Recipe that reads such a file.
- Recipe identifiers with dots (`file.import`): rejected, `[recipe.file.import]` is a nested table in TOML.

## Consequences

- The import invariants (only `proposed` Rules, known statements skipped) hold only for Recipes that use the import logic Rulelink provides (05). Rulelink does not enforce them on others.
- Rulelink defines no trait for External service adapters: the clients it ships live in a `rulelink-external-services` crate that depends on no Rulelink crate.
- Removing `rulelink import file` is a breaking change. The `rulelink-bootstrap` Skill loses its preview (`--dry-run`), which Recipes do not have yet: the person reviews each `proposed` Rule instead.
- Rulelink only passes Answers on: a Recipe decides whether an Answer is acceptable. An Answer whose identifier no Question of the Recipe uses is a warning.
- Running a Recipe with nobody to ask (an agent, CI) is not handled: whoever runs the command gives every Answer with `--answer`.
- Recipes other than the built-in ones need a discovery mechanism, designed together with the discovery of adapters.
