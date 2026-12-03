# Plan: top-level `$schema` in the rules file (#74)

## Decisions (user)

- A rewrite keeps `$schema` unchanged and places it first.
- `init` writes it, pointing at the raw `schemas/rules.schema.json` on `main`.

## Interface

```rust
pub struct RuleSet {
    /// `$schema`, kept as written.
    pub schema: Option<serde_json::Value>, // first field: Canonical order
    ..
}
```

`RuleSet::empty()` keeps `schema: None`. The URL is set by the JSON adapter's `init`: it is about that file format, not about a Rule set.

## Misuse

Reading and rewriting carry the field with the value, so no caller has to remember it. A public struct literal must now name `schema`: breaking for library users (none released).

## Ownership

- Model: accept, keep, order (serde derive). The published schema is generated from it.
- JSON adapter: the URL written by `init`.
- `app`, `cli`: unchanged.

One sentence: unchanged `init` creates an empty Source.

## Input boundaries

- `$schema` value: any JSON value, never read, never blocks. `null` is kept too. Parsing into a type, trimming, bounds, duplicates in lists: not applicable, nothing reads it. Nesting depth is bounded by `serde_json`.
- Twice `$schema`: serde refuses a duplicate field.
- Inside a Rule or other object: refused by `deny_unknown_fields`.
- Paths: none. The URL is never fetched.
- Failure: writes stay atomic. Errors: no new error.

## DRY

`crates/import` already ignores `$schema` with `IgnoredAny`; it never rewrites its file, so there is nothing to share.

## Roadmap

No ticket depends on #74.

## Smells

None found: no new call, error or layer.

## Tests

`tests/e2e/tests/check_source.rs`, `init.rs`.
