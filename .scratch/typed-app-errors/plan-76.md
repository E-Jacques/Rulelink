# Plan #76: typed causes in app::Error

## Scope
`Input`, `Config`, `Source` keep typed causes. Messages and exit codes unchanged.
`Import` unchanged. `Internal` stays a message (not in the issue; CLI and LSP build it).

## Shape
- `InputError`: Draft, BlankSearchText, BlankRuleId, Add, Lifecycle, Edit, Storage, Target, UnknownRule(RuleId)
- `ConfigError`: Load, Prefix, AlreadyInitialised, Storage, Exclude
- `SourceError`: Storage, IdentifiersExhausted(AddError), SharedIdentifier, Transition (both with the rules file path)
- Library error types re-exported from `app`, so a caller can match them.

## Design
- One module (`error.rs`) holds the mapping from library error to category.
- The rules file path is data on the variant, formatted by Display only.
- Each cause is `#[error(transparent)]`: no message is written twice.

## Input boundaries
No new input. Errors section: every refusal keeps its text and exit code (existing e2e).

## Tests
`crates/app`: one test per category, through the public use cases, matching the typed cause.

## Dependent tickets
None open.
