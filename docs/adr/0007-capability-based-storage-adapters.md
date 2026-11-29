# Storage adapters are split by capability and read and write whole Rules

The application must be able to swap one Storage adapter for another, and features need different things from one. We split the contract by capability: `StorageAdapter` builds an adapter from its settings, `RuleReader` reads the Rule set or one Rule (a read also says whether the stored form is canonical, and a wrong shape is its own error category, so `check` reports both without knowing the format), and `RuleWriter` creates the storage and writes the Rule set or one Rule. The Source requires both. All adapters share one set of error categories, so no caller depends on which adapter it has. Writes take the new state, not a description of the changes: no method applies a `ChangeSet` (what becomes of `ChangeSet` elsewhere is not decided). Signatures and behaviour are in [02, section 5](../architecture/02-sources-of-truth.md#5-detailed-design).

## Considered options

- One trait per feature (source, import, export): rejected, the same methods would be declared several times.
- One trait with every method: rejected, an adapter that cannot read or write would need methods that only fail.
- A separate `inspect` method for `check`: rejected, it is a second way to read the same storage.
- Applying a `ChangeSet` with a fingerprint of what was read, as designed before: replaced by the writes above.

## Consequences

- The compiler checks what each feature needs. It does not tell, while the program runs, which traits an adapter implements.
- Protection against simultaneous writes is postponed to a later release. Until then, two writers can silently lose each other's changes: the last write wins. Adding the protection may change method signatures, which every adapter built on the SDK would have to follow.
- Writing one Rule adds or replaces it, so it cannot tell the two apart. Callers must allocate a new Identifier before saving a new Rule.
