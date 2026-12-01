# Annotation grammar

An Annotation links code to a Rule. You write it yourself, as a comment, directly above the code that implements or tests the Rule: a function, a block, a test.

```rust
// @rule RULE-042
// @rule RULE-042, RULE-043
// @rule RULE-042 -- rounding applied before the sum
```

```python
# @rule RULE-017
```

```sql
-- @rule RULE-101
```

```html
<!-- @rule RULE-205 -->
```

```java
/**
 * @rule RULE-042
 */
```

## Grammar

- `@rule`, inside a comment, then one space. `@rules` is not an Annotation.
- Then one or more Identifiers, separated by spaces or commas. An Identifier is an upper-case prefix (`RULE` unless the project chose another), one hyphen, then upper-case letters, digits or `_`: `RULE-042`, `BR-7`.
- The list stops at the first token that is not an Identifier, so a note after `--`, or a closing `*/` or `-->`, is fine. A trailing `.`, `:`, `;`, `)`, `]`, `"` or `'` on an Identifier is ignored.

## What counts as a comment

The scan reads one line at a time. `@rule` is in a comment when the text before it on the same line has:

- `//`, `#`, `--`, `/*` or `<!--` anywhere before it;
- `;` or `%` as the first non-blank character of the line (Lisp, ini, assembly, TeX, Matlab);
- or the line starts with `*`, as inside a block comment.

So in a multi-line block comment, put the Annotation on a line that starts with `*`, or on the opening line.

## Check each Annotation

A malformed Annotation is ignored silently: no command reports it. After writing one, run:

```bash
rulelink where RULE-042
```

The file and line you just annotated must be in the output. If they are not, fix the comment and run it again.

## Which Identifiers to cite

- Cite only Identifiers that `rulelink explain <ID>` shows as a Rule. Every other one is an error in `rulelink check`.
- Cite `validated` Rules. Citing a `proposed` one gives a warning, an `obsolete` one a warning, a `rejected` one an error. See `statuses.md`.
- One Rule can be cited in many places, tests included, and one comment can cite several Rules.
- An Identifier is permanent. Copy it exactly as `rulelink` prints it.
