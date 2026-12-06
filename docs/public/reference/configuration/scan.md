---
title: Scan configuration reference
description: Find the type, default, accepted values and an example for each key of the scan section.
sidebar:
  label: Scan
---

# Scan configuration reference

The `[scan]` section changes which files Rulelink reads to find Annotations. It is optional.

| Key       | Type         | Required | Default             |
| --------- | ------------ | -------- | ------------------- |
| `exclude` | list of text | no       | `[]` (skip nothing) |

## scan.exclude

The files the scan skips, on top of the files it always skips.

- **Type:** list of text. Each item is a pattern.
- **Required:** no
- **Default:** an empty list. Nothing more is skipped.
- **Accepted values:** patterns in `.gitignore` syntax, relative to the root of your project. Spaces around a pattern are removed.

```toml
[scan]
exclude = ["vendor/", "*.gen.rs"]
```

The files skipped by default are listed in [which files are scanned](../../concepts/specify-rules-in-code.md#which-files-are-scanned).

A pattern is an error when it:

- is empty or holds only spaces;
- starts with `!`. List only what to skip;
- is not a valid pattern, or cannot be used together with the other patterns;
- is not text in quotes.

If `exclude` is not a list, that is an error too.

## Related

- [Overview](README.md)
- [Write Annotations in code](../../concepts/specify-rules-in-code.md)
- [Configuration](../../concepts/configuration.md)
