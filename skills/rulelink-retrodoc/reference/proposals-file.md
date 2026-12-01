# Proposals file

`rulelink import file` reads one JSON object with one key, `proposals`: a list of candidate Rules.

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
      }
    },
    {
      "title": "Invoice has a number",
      "statement": "Every invoice has a number."
    }
  ]
}
```

| Key            | Required | What it holds                                                                                          |
| -------------- | :------: | ------------------------------------------------------------------------------------------------------ |
| `title`        |   yes    | Short title, 1 to 120 characters.                                                                      |
| `statement`    |   yes    | The Rule: one criterion anyone can check, satisfied or not.                                           |
| `module`       |    no    | Functional module.                                                                                     |
| `applications` |    no    | Applications the Rule applies to. Left out: the whole project.                                         |
| `scope`        |    no    | `covered` and `excluded`: lists of the cases the Rule covers and excludes.                             |
| `origin`       |    no    | `kind` (required), `ref`, `url`: where the Rule comes from. Left out: `{"kind": "import"}`.            |

A top-level `$schema`, and `id` or `status` in a proposal, are accepted and ignored. Any other key, at any level, makes the whole file invalid: keep evidence (file and line of the code you read) in the conversation, not in the file. Leave out a key you do not use; `null` is refused. Text must not be empty once trimmed, and a list must not hold the same value twice.

What the import does with the file:

- Every Rule it creates is `proposed`. Rulelink allocates the Identifiers.
- A proposal whose statement is already a Rule's, in any status, `rejected` included, is skipped. So is one that repeats an earlier proposal. Statements are compared ignoring case, accents and extra spaces.
- If one proposal is invalid, nothing is created, and the error lists every invalid proposal by its number (from 1). Fix them and run again.

## A good proposal

- One criterion per Rule. Two criteria are two proposals.
- The statement says what the business expects, not how the code does it: "A discount must not be above 30 percent of the order total", not "`apply_discount` calls `min(rate, 0.3)`".
- Use `scope` for the cases the code treats differently.
