---
title: Proposals file
description: The JSON file that lists candidate Rules for the file-import Recipe, and what each field may hold.
---

# Proposals file

A proposals file lists candidate Rules, called proposals, for the [`file-import`](../reference/recipes/file-import.md) Recipe. Each proposal that is imported becomes a `proposed` Rule. You can write the file by hand, convert it from another tool, or let an AI agent write it.

Only this format is read. An export from another tool, such as Jira or a spreadsheet, must be converted into it first.

## Example

```json
{
  "proposals": [
    {
      "title": "Discount is capped",
      "statement": "A discount must not be above 30 percent of the order total.",
      "module": "Discounts",
      "applications": ["billing"],
      "scope": {
        "covered": ["B2B orders"],
        "excluded": ["Staff orders"]
      },
      "origin": {
        "kind": "jira",
        "ref": "FAC-1402",
        "url": "https://example.atlassian.net/browse/FAC-1402"
      }
    },
    {
      "title": "Invoice has a number",
      "statement": "Every invoice has a number."
    }
  ]
}
```

## Fields

The file is a JSON object with one key, `proposals`: a list of proposal objects. It may also have a `$schema` key, which is ignored.

A proposal has these keys:

| key            | required | what it holds                                                                                                                          |
| -------------- | :------: | -------------------------------------------------------------------------------------------------------------------------------------- |
| `title`        |   yes    | Short title of the Rule, 1 to 120 characters.                                                                                          |
| `statement`    |   yes    | Statement of the Rule.                                                                                                                 |
| `module`       |    no    | Functional module of the Rule.                                                                                                         |
| `applications` |    no    | List of the applications the Rule applies to. Left out, the Rule applies to the whole project.                                         |
| `scope`        |    no    | Object with `covered` and `excluded`: lists of the cases the Rule covers and the cases it excludes.                                    |
| `origin`       |    no    | Object saying where the Rule comes from: `kind` (required, for example `jira`), `ref` and `url`. Left out, it is `{"kind": "import"}`. |
| `id`           |    no    | Ignored. Rulelink allocates the Identifier.                                                                                            |
| `status`       |    no    | Ignored. An imported Rule is always `proposed`.                                                                                        |

Values follow the same checks as [`rulelink rules add`](../cli/rules-add.md):

- Text is trimmed. Required text, list items, `module`, and the keys of `origin` must not be empty once trimmed.
- A list must not hold the same value twice.
- Text may hold line breaks and tabs, but no other control character. A Windows line break (`\r\n`) is stored as `\n`.

Leave out a key you do not use: `null` is not accepted in its place. Any other key, at any level, makes the file invalid, and so does a value of the wrong type, such as a number for `title` or a list for `scope`.

## Statements already known

A proposal whose statement is already known is skipped, not imported: see [`file-import`](../reference/recipes/file-import.md#what-it-creates-and-skips). Two statements are the same when they differ only by case, accents and extra spaces. `Every invoice has a number.` and `every  INVOICE has a number.` are the same statement.

So if you change the statement of a Rule after importing it, importing the old file again proposes the old statement as a new Rule.

## Limits

- The file is read as UTF-8, without a byte order mark.
- It is at most 2 MiB (2,097,152 bytes).
- An empty `proposals` list is valid: nothing is imported.
