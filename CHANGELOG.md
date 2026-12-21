# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

DFPN has no tagged releases yet. It is a research prototype: not deployed and not audited.

### Added

- Anchor programs for the protocol: content registry, analysis marketplace (requests, commit-reveal of verdicts, consensus), worker registry, model registry and rewards.
- Rust worker that polls for requests, runs local detection models and commits then reveals its verdicts; Rust indexer.
- TypeScript SDK (`@dfpn/sdk`), a Vue 3 dashboard, default detection models for workers, and MkDocs documentation.
- CI: Rust tests and clippy, SDK build and tests, dashboard build.
- `AGENTS.md`, issue templates, a Contributors section and a public roadmap.

### Changed

- README and site now state the prototype status plainly and drop unbacked claims.
- Rust toolchain pinned to 1.95.0 in CI until the Solana/Anchor upgrade.

### Removed

- The DFPN token design is withdrawn; there is no DFPN token.

### Fixed

- Rewards CPI discriminator used by `finalize_request`.
- Worker: Anchor discriminators are computed and account decoding is fixed.
- SDK: invalid placeholder program IDs replaced.

[Unreleased]: https://github.com/cryptuon/dfpn/commits/main
