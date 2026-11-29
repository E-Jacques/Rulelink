# Plan: what an Identifier names, and whether it is retired

Candidate 1 of the architecture review of 2026-11-29. No ticket. Stacked on #69.

## Decisions (user, 2026-11-29)

| Case | Behaviour |
| --- | --- |
| `approve`, `reject`, `obsolete` on an Identifier that several Rules have | refused, exit 3; other Rules are unaffected |
| `approve` on a `proposed` Rule listed in `retired` | refused, exit 3; `reject` stays allowed and repairs the file |
| `where` on a Retired identifier that has no Rule | prints `<ID> is retired`, then the citations, exit 0 |

## Interface

- `RuleSet::only(id) -> Result<Option<usize>, SeveralRules>`, inside the model: the one Rule stored under `id`. `put` and the transitions both use it.
- `RuleSet::standing(id) -> Option<Standing>`, public: `Standing::Stored(status)` or `Standing::RetiredWithoutRule`.
- `LifecycleError` gains `SharedIdentifier { id, action }` and `ListedAsRetired(id)`.
- `app::links::Located::status` becomes `standing`.

## Design

- **Misuse:** a transition cannot pick a Rule without learning that there are several: `only` returns one or an error.
- **Ownership:** the model decides; `app` maps causes to error classes; the CLI prints.
- **One sentence:** `locate` says how an Identifier stands and where the code cites it. It contains "and", as before: both are what `where` prints.
- **Smells:** domain rules rebuilt by each caller (fixed); blanket `From<LifecycleError>` for what are now two classes (replaced by a match on every variant).
- **DRY:** the filter of `put` becomes `only`; the repair advice follows the Findings page and `PutError::Shared`. `check` is left alone: it reports broken content instead of refusing it.

## Input boundaries

The only new input is hand-edited content of the rules file. Refusals happen before any change, so the file is not written. Errors name the Identifier, the rules file and the repair. Exit codes and untouched files have end-to-end tests. Not applicable: paths, configuration, new arguments.

## Dependent tickets

| Ticket | Reuses | Still missing |
| --- | --- | --- |
| #59 `rules edit` | `only`, through `put` or a new transition | field validation (candidate 3). Through `put`, a `proposed` Rule listed in `retired` is refused as `Refused` (exit 2), while `approve` exits 3. `put` does not require `proposed`, and the check of the `retired` list is in `approve` only |
| #21 import | nothing new | `origin` on drafts, control-character check |

## Not in this change

No open ticket inherits these; each needs a decision.

- `where` on a shared Identifier still answers from the first Rule: it writes nothing, and the answer was not decided.
- `where` says nothing about retirement for a stored `proposed` or `validated` Rule listed in `retired`.
- `obsolete --superseded-by` accepts a replacement that several Rules have.
