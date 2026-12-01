# Annotations

An Annotation links code to a Rule. It is a comment that holds `@rule` and the Identifier, and nothing else: the Rule text lives in the Source, never in the code.

```rust
// @rule RULE-042
```

Several Rules in one comment are separated by commas: `@rule RULE-042, RULE-043`.

## Where to write it

Follow this order for each approved Rule, at every place the evidence of its proposal points to:

1. **In the documentation comment of a function** whose body defines and implements the Rule, or a set of Rules.
2. **Otherwise, directly above the line** that applies the Rule.

```java
/**
 * Computes the discount of an order.
 * @rule RULE-042, RULE-043
 */
Money discount(Order order) {
    // @rule RULE-044
    if (order.isStaff()) return Money.ZERO;
    ...
}
```

```rust
/// Computes the discount of an order.
/// @rule RULE-042, RULE-043
fn discount(order: &Order) -> Money {
    // @rule RULE-044
    if order.is_staff() { return Money::ZERO; }
    ...
}
```

A Python docstring (`"""…"""`) is a string, not a comment: Rulelink does not see an Annotation inside it. In Python, write the function's Annotation as a `#` comment on the line above `def`:

```python
# @rule RULE-042, RULE-043
def discount(order):
    # @rule RULE-044
    if order.is_staff:
        return 0
```

Tests that check a Rule cite it the same way.

## What counts as a comment

The scan reads one line at a time. `@rule`, followed by a space, is in a comment when the text before it on the same line has:

- `//`, `#`, `--`, `/*` or `<!--` anywhere before it;
- `;` or `%` as the first non-blank character of the line;
- or the line starts with `*`, as inside a block comment.

In a multi-line block comment, put the Annotation on a line that starts with `*`.

## Prove each one

A malformed Annotation is ignored silently. After writing one, run:

```bash
rulelink where RULE-042
```

The file and line you annotated must be listed. If not, fix the comment and run it again.

## Which Identifiers to cite

Only `validated` Rules, copied exactly as `rulelink` prints them. A `proposed` Rule waits for its review; see `statuses.md`.
