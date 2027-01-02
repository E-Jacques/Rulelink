# Every crate is published to crates.io from the MVP

[ADR-0001](0001-mvp-scope-cut.md) left crates.io out of the MVP and planned it for V1. This ADR brings it into the MVP. The `publish-crates` workflow runs release-plz on every push to `main`: it publishes each crate whose version is not on crates.io yet, in dependency order, and tags the CLI release that starts the dist workflow.

Third parties need the library crates (`rulelink-model`, `rulelink-adapter-sdk`) to write adapters, and `cargo install rulelink-cli` is the natural install path for Rust users. The manifests were already complete and `cargo publish --workspace --dry-run` passes for every crate, so the remaining cost is one workflow and one registry setting.

## Considered options

- Publish by hand with a long-lived token: rejected, a token stored in CI or on a laptop can leak, and the release lifecycle already asks for none.
- Publish only the CLI and its dependencies: rejected, the CLI depends on almost every crate, so a partial set would leave the others unpublished for no gain.
- Tag every crate: rejected, GitHub starts no workflow when more than three tags are pushed at once, so only `rulelink-cli` gets a tag (`v<version>`).

## Consequences

- Trusted publishing replaces any long-lived crates.io token, except for the first publication of a crate: crates.io accepts no trusted publisher for a crate that does not exist yet. That run uses a short-lived token, deleted once each crate has its trusted publisher (repository `E-Jacques/rulelink`, workflow `publish-crates.yml`).
- A published version cannot be deleted, only yanked. Merging the release PR is the point of no return.
- Crate versions stay in lockstep through `workspace.package.version`, so a release PR publishes all 24 crates.
