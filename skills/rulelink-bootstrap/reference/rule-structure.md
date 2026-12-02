# What a Rule is

A Rule is one atomic functional requirement: a single criterion about what the software does for the business, which a person can check as satisfied or not by reading the code or a test.

## Coverage

Every decision the software makes for the business is a Rule. Look for:

- a condition that changes the outcome (`if staff`, `when the order is B2B`);
- a limit or a threshold (`at most 30 percent`, `at least 9 m²`);
- a calculation (`VAT is rounded per line, then summed`);
- a state change and what allows it (`an invoice can be cancelled only while unpaid`);
- a default value (`a new account is inactive`);
- a refusal and its reason (`a negative quantity is refused`).

Technical choices that change nothing for the business are not Rules: a loop, a cache, a retry, a log line, a framework.

## Granularity

One Rule, one criterion. Split until each statement passes all of these:

| Test                                          | Passes                                                          | Fails                                                                  |
| --------------------------------------------- | --------------------------------------------------------------- | ---------------------------------------------------------------------- |
| Yes or no: a person can say if it holds.      | "A discount must not be above 30 percent of the order total."   | "Discounts must be reasonable."                                        |
| One criterion: no "and", no list.             | "The surface field must be filled."                             | "The surface must be filled and must not be above 10,000."             |
| Business words, not code words.               | "A staff order gets no discount."                               | "`apply_discount` returns 0 when `user.is_staff`."                     |
| What, not how.                                | "VAT is rounded to the cent on each invoice line."              | "Use `round(x, 2)` in the loop over lines."                            |
| True on its own, without another Rule.        | "An unpaid invoice can be cancelled."                           | "Same as the previous rule, for credit notes."                         |

When two cases of the code behave differently, write either two Rules or one Rule with `scope.covered` and `scope.excluded`.

## Fields

| Field          | What to write                                                                                   |
| -------------- | ----------------------------------------------------------------------------------------------- |
| `title`        | A short label, up to 120 characters: "Discount is capped".                                      |
| `statement`    | The criterion, as one sentence in the language of the business and of the existing Rules.       |
| `module`       | The functional module, if the project groups Rules that way: "Discounts".                       |
| `applications` | The applications it applies to, if not the whole project.                                       |
| `scope`        | `covered` and `excluded`: the cases the statement covers and the ones it leaves out.            |
| `origin`       | Leave it out: the import records `{"kind": "import"}`.                                          |

The Identifier and the status are not yours to choose: `rulelink import file` allocates the Identifier, and every imported Rule is `proposed`.
