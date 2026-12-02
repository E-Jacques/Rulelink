# Rule statuses

Every Rule has one status. `rulelink context`, `explain` and `rules list` show it.

| Status      | What it means                                    | For the code                                                                                       | `rulelink check` when code cites it           |
| ----------- | ------------------------------------------------ | -------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| `proposed`  | Waits for a person to review it.                 | A hint, not yet in force. Mention any one you rely on.                                             | warning `RL005`                               |
| `validated` | A person approved it. It is in force.            | Keep it true. Its code and its tests cite it.                                                      | nothing                                       |
| `obsolete`  | No longer applies. Its Identifier is retired.    | Citations move to the Rule named by `Superseded by` in `rulelink explain`, or go away.             | warning `RL002` (a team may make it an error) |
| `rejected`  | A person declined it. Its Identifier is retired. | Not implemented, not cited.                                                                        | error `RL009`                                 |

`check` also warns, with `RL004`, about each `validated` Rule that no code cites.

Only a person changes a status, with `rulelink rules approve`, `reject` or `obsolete`. Never run these: tell the person which command to run and why.
