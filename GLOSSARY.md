# Rulelink

Rulelink links business rules to the code that implements them, and reports which rules have no code.

## Language

**Rule**:
An atomic, testable statement of business behaviour with a stable identifier (e.g. `RULE-042`): a single verifiable criterion, either satisfied or not. The only object the registry manages.
_Avoid_: Requirement, user story, ticket, business rule (when ambiguous)

**Imported item**:
External data (a proposal in a Proposals file; later a Jira issue, a CSV row, a GitHub issue) from which candidate Rules are extracted. Never a Rule itself, and treated as untrusted text.
_Avoid_: Ticket, issue (as a synonym for Rule)

**Rule set**:
Everything a project keeps about its Rules: the Rules and the record used to number new Rules. A search result is just Rules, not a Rule set.

**Rules storage**:
Any place that holds actual Rules and that a Storage adapter reads or writes. Imported items are not Rules.

**Source**:
The one Rules storage the project treats as authoritative: the single place where Rules are authored and persisted (a JSON file in the MVP).
_Avoid_: Source of truth (in prose), database, rules.json (as a concept)

**Proposals file**:
The JSON file of Rulelink's own format that the `file-import` Recipe reads: a `proposals` list of Imported items, each with a title and a statement. Other exports (Jira, CSV) can be converted into it first.
_Avoid_: Import file, drafts file

**Publication**:
A generated, read-only copy of the Rules for people or tools to use (e.g. a Confluence page, or a CSV, Markdown or JSON export). Never read back as a Source. To **export** is to create a Publication as a file.
_Avoid_: Export (as a noun for a Confluence page), sync

**Canonical form**:
The one line-oriented, sorted layout in which a JSON Rules file is always written, so independent edits touch different lines.

**Identifier**:
The permanent name of a Rule (e.g. `RULE-042`): an upper-case prefix (a letter, then upper-case letters, digits or `_`), one hyphen, then upper-case letters, digits or `_`. `RULE-042`, `BR-7` and `PRICING_V2-A1` are valid; `rule-042`, `RULE042`, `RULE-` and `1RULE-042` are not. Immutable: it is never changed, reassigned or reused, even after the Rule is rejected or obsolete.
_Avoid_: Code, key, number

## Recipes

**Recipe**:
A sequence of Steps that Rulelink runs to reach a result: import Rules, export them, change them. It guides a person through the choices that cannot be written in advance, for example: the current sprint, then one of its Jira issues. It has an identifier (e.g. `jira-ticket-import`) and a description that says what it does. It knows by itself which services and adapters it uses. Anyone can write one. It never talks to the person directly: Rulelink asks its Questions.
_Avoid_: Import method, workflow, pipeline

**Import**:
A kind of Recipe that brings Imported items into the Source as Rules, such as `file-import` or `jira-ticket-import`. With the import logic Rulelink provides, an Import creates only `proposed` Rules, and skips an Imported item whose statement is already that of a Rule (any status) or of an earlier item, comparing statements without case, accents or extra spaces. A Recipe that writes by other means is not bound by this.
_Avoid_: Import recipe, import command, sync, synchronisation

**Step**:
One stage of a Recipe, such as listing the issues of a sprint. A Step may run on its own or ask a Question.
_Avoid_: Stage, phase

**Question**:
A Step that needs an Answer from the person running the Recipe, such as "which issue?". It has an identifier, which its Recipe gives it, and it says whether one or several choices are allowed. Rulelink describes it the same way everywhere; each tool (command line, editor, web page) asks it in its own way.
_Avoid_: Prompt

**Answer**:
What is given to a Question, either by the person when asked, or in advance by naming the Question's identifier (e.g. `issue=FAC-1402`), so a Recipe can run with nobody to ask. Rulelink passes it on as given: the Recipe decides whether it is acceptable (e.g. whether an issue belongs to the sprint).

## Rule lifecycle

**proposed**:
A Rule awaiting human review. Only a proposed Rule can be edited; to change the meaning of a validated Rule, make it obsolete and add a new one.

**validated**:
A Rule a human has approved. Only validated Rules are expected to have code.

**obsolete**:
A previously validated Rule that no longer applies. Its identifier is retired.

**rejected**:
A proposed Rule a human declined. It stays in the Source so it is not proposed again, and its identifier is retired.

**Retired identifier**:
The Identifier of a rejected or obsolete Rule. Rulelink never allocates it again. Deleting the Rule from the Source by hand still keeps its number from being allocated again, but loses its status: code that cites it is then reported as citing an unknown Identifier. Keep rejected and obsolete Rules instead.

## Linking

**Annotation**:
A `@rule <ID>` comment in code that states which Rule the nearby code implements. The `@rule` must sit in a comment and be followed by a space, then one or more Identifiers separated by spaces or commas; the list stops at the first token that is not an Identifier. See `docs/public/concepts/specify-rules-in-code.md` for what is valid and its limits.
_Avoid_: Tag, link (as a noun for the comment)

**Finding**:
One result of `check`, with a severity, about a Rule, an Annotation or the Source.
_Avoid_: Error, violation, issue

## Agents

**Skill**:
A folder of instructions (a `SKILL.md` and its reference files, in the Agent Skills format) that an AI agent loads to work with Rulelink. The MVP ships two: `rulelink-consult` (read-only: the agent reads the Rules and Findings that apply to the code it works on) and `rulelink-bootstrap` (started by a person: propose the Rules of an existing codebase, then write the Annotations of the approved ones). A Skill only runs `rulelink` commands, never reads the Source directly, and never approves a Rule. Installed by hand, from the `skills/` folder.
_Avoid_: Plugin, prompt, agent (for the instructions themselves)

## Adapters

**Storage adapter**:
What connects Rulelink to a place where it reads or writes Rules, Imported items or Publications. That place is not always a Rules storage. It has nothing to do with finding Annotations.
_Avoid_: Adapter (alone, where the difference matters)

**External service adapter**:
What talks to an outside service or tool (an API, a command), for example to list the sprints of a Jira board. Recipes use it; a Storage adapter may use the same one to reach that service. It handles its own authentication. It does not read or write Rules, Imported items or Publications, and it has nothing to do with finding Annotations.
_Avoid_: Storage adapter, connector, client

**Scanner adapter**:
What finds Annotations in code. It does not store or load Rules.
_Avoid_: Adapter (alone, where the difference matters)

## Remote

**Remote**:
A server, built by someone other than Rulelink, that follows Rulelink's remote contract and holds, for one project of a Tenant, its Source, the levels of its Findings and the results sent to it.
_Avoid_: Remote source, Rulelink server, hub

**Tenant**:
The organisation a Remote serves; it groups several projects, each with its own Rules.
_Avoid_: Workspace, account

**Session**:
What `rulelink login` keeps on a machine to authenticate to one Remote and Tenant without signing in again; `rulelink logout` forgets it.
_Avoid_: Login, credentials (alone)

**Identity of a CI job**:
What a CI states about one job (its repository, its branch) in a short-lived signed token, the identity token. A Remote that accepts it exchanges it for a token of its own, so the CI stores no secret.
_Avoid_: Workload identity, CI token

## Documentation

**Public documentation**:
The documentation written for the people who use Rulelink (developers, product owners, functional roles), as opposed to the people who build it. It describes only what the current version does; anything announced appears only on the Roadmap.
_Avoid_: User manual, docs (alone, when the audience matters)

**Contributor documentation**:
The product, architecture and repository documents written for the people who build Rulelink.
_Avoid_: Internal docs, dossier

**Product**:
A distinct deliverable that users install or use: the CLI, or IDE Support. Release notes and the Roadmap are organised by Product, never by crate.
_Avoid_: Component, module, crate (when speaking to users), editor extension (as a Product name)

**Release notes**:
The changes a Product brings between two versions, written for its users and generated from commit messages. Detail per crate belongs to the contributor-facing developer pages, not to Release notes.
_Avoid_: Changelog (for the user-facing text)

**Roadmap**:
The list of what each Product offers now, what comes next and what comes later, without dates.
_Avoid_: Backlog, plan
