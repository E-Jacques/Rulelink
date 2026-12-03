---
title: Code scan settings
description: Find the type, default, accepted values and an example for each setting of the code scan in rulelink.toml.
---

# Code scan settings

The code scan finds the Annotations in the files of your project. You change what it reads in the optional `[scan]` section of `rulelink.toml`. This page lists the keys of that section.

## Overview

| Setting        | Type         | Required | Default             |
| -------------- | ------------ | -------- | ------------------- |
| `scan.exclude` | list of text | no       | `[]` (skip nothing) |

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

The scan already skips the files named in `.gitignore`, `.ignore` and `.rulelinkignore`, hidden files, symbolic links, binary files, files that are not UTF-8 and files over 2 MB. See [which files are scanned](../concepts/specify-rules-in-code.md#which-files-are-scanned).

A pattern is an error when it:

- is empty or holds only spaces;
- starts with `!`. List only what to skip;
- is not a valid pattern, or cannot be used together with the other patterns;
- is not text in quotes.

If `exclude` is not a list, that is an error too.

## Other keys

Any other key under `[scan]` is an error. A key that starts with `x-` is accepted and ignored.

## Next steps

- [rulelink.toml reference](rulelink-toml.md)
- [Configuration](../concepts/configuration.md)
- [Write Annotations in code](../concepts/specify-rules-in-code.md)
