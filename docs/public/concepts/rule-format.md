---
title: Rule format
description: What a Rule is, how it is named and which fields it has.
---

# Rule format

What a Rule is, and how it is named. For the commands that create and change Rules, see the [CLI reference](../cli/).

## Identifier

Every Rule has an Identifier, allocated by `rulelink rules add` or an import Recipe such as `file-import` (`RULE-001`, `RULE-002`, …). It is permanent: it is never changed, reassigned or reused, even after the Rule is rejected or obsolete.

An Identifier is:

1. a prefix: an upper-case ASCII letter, then upper-case letters, digits or `_`;
2. one hyphen;
3. a suffix: one or more upper-case letters, digits or `_`.

| Identifier      | Valid | Why                             |
| --------------- | :---: | ------------------------------- |
| `RULE-042`      |  yes  |                                 |
| `BR-7`          |  yes  |                                 |
| `PRICING_V2-A1` |  yes  |                                 |
| `rule-042`      |  no   | Lower case.                     |
| `RULE042`       |  no   | No hyphen.                      |
| `RULE-`         |  no   | Empty suffix.                   |
| `1RULE-042`     |  no   | The prefix starts with a digit. |
| `RULE-04a`      |  no   | Lower case in the suffix.       |

## Lifecycle

A Rule is `proposed` until a human reviews it, then `validated`, or `rejected`. A validated Rule that no longer applies becomes `obsolete`. The Identifier of a rejected or obsolete Rule is retired: the Rule stays in the Source, and its Identifier is never allocated again.

## Source file

Rules live in one JSON file, the Source, always written in a canonical, line-oriented layout so that independent edits touch different lines. `rulelink rules format` restores that layout, for instance after a Git merge conflict. In that layout, lines end with LF and the file ends with a newline.

The file may have a top-level `$schema` key, so that your editor can validate it as you type. `rulelink init` writes it:

```json
{
  "$schema": "https://raw.githubusercontent.com/E-Jacques/Rulelink/main/schemas/rules.schema.json",
  "format": 1,
  "sequences": {},
  "rules": []
}
```

Rulelink never reads its value. You can change it or remove it: a rewrite keeps your text value unchanged, and places the key first. A file with `$schema` lower down is not in the canonical layout. A Rule cannot have a `$schema` key.

[`rulelink check`](../cli/check.md) reports a file that is not in this layout, and one that is malformed or inconsistent: see [Findings about the rules file](findings.md#findings-about-the-rules-file).
