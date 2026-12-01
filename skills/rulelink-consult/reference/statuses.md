# Rule statuses

Every Rule has one status. `rulelink context`, `explain` and `rules list` show it.

| Status      | What it means                                    | In your code                                                                                     | `rulelink check` if code cites it |
| ----------- | ------------------------------------------------ | ------------------------------------------------------------------------------------------------ | --------------------------------- |
| `proposed`  | Waits for a person to review it.                 | Treat it as a hint. Mention in your summary any one you relied on.                               | warning `RL005`                   |
| `validated` | A person approved it. It is in force.            | Implement it and cite it, in the code and in its tests.                                          | nothing                           |
| `obsolete`  | No longer applies. Its Identifier is retired.    | Move the Annotation to the Rule named by `Superseded by` in `rulelink explain`, or remove it.   | warning `RL002` (a team may make it an error) |
| `rejected`  | A person declined it. Its Identifier is retired. | Remove the Annotation. Do not implement it.                                                      | error `RL009`                     |

`check` also warns, with `RL004`, about each `validated` Rule that no code cites.

A person changes a status with `rulelink rules approve`, `reject` or `obsolete`. You never run these: tell the person which command to run and why.
