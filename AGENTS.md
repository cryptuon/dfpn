# AGENTS.md

Notes for coding agents (and humans) working on DFPN, a prototype Solana protocol for deepfake and synthetic-media detection. Staked workers run open-source detectors off-chain and commit-reveal their verdicts on-chain.

The project is a research prototype: nothing is deployed and nothing is audited. Never deploy to mainnet, never use a funded wallet or real keys, and do not add tests that need network access to a public cluster.

## Commands

These match `.github/workflows/ci.yml`.

```sh
# Rust workspace (Anchor programs built for the host, worker, indexer)
cargo test --workspace
cargo clippy --workspace --all-targets      # warnings are reported but not fatal yet
cargo test -p dfpn-worker                   # one crate

# TypeScript SDK and Anchor test sources (run from the repo root; use Node 22 / npm 10)
npm ci
npx tsc --noEmit -p .
npm test -w @dfpn/sdk                       # builds sdk/dfpn-sdk and runs node:test against dist/

# Dashboard
cd dashboard && npm ci && npm run build
```

Not in CI yet:

- `anchor build` / `anchor test` (needs the Anchor CLI and a local validator; `tests/dfpn.ts` is out of sync with the programs, see #11).
- `cargo fmt --all -- --check` (the tree is not formatted yet, see #19).
- The Python model wrappers in `models/` (need PyTorch and downloaded weights).
- The Astro marketing site in `site/` and the MkDocs site in `documentation/`.

Toolchain: Rust 1.95.0 (pinned in CI: `solana-client` 1.18 fails to compile on newer Rust), Anchor 0.30.1 and Solana 1.18 crates (both outdated, see #10), Node 22.

## Layout

- `programs/`: Anchor programs, one crate each.
  - `shared`: types, constants, errors, PDA seeds and the hand-built CPI into `rewards` (`cpi` feature).
  - `analysis-marketplace`: requests, commit/reveal, finalize, disputes.
  - `worker-registry`, `model-registry`: staking and registration.
  - `content-registry`: content hashes and provenance claims.
  - `rewards`: treasury, fee split, reward accounts, epochs.
- `worker/dfpn-worker`: node operator daemon (Rust, Tokio). `client.rs` builds raw instructions, `task.rs` is the poll/commit/reveal loop, `inference.rs` wraps detectors (external Python script, HTTP service, dummy).
- `indexer/`: Axum REST API over a Tantivy index of on-chain accounts and events.
- `sdk/dfpn-sdk`: TypeScript client. Tests in `sdk/dfpn-sdk/test/` run against the compiled `dist/`.
- `tests/dfpn.ts`: Anchor integration tests (mocha, needs a validator).
- `models/`: Python wrappers and weight download scripts for the four detectors.
- `dashboard/`: Vue 3 explorer. `site/`: Astro marketing site. `docs/`: design docs. `documentation/`: MkDocs user docs.

## Conventions

- Program IDs live in three places that must agree: `declare_id!` in each program, `Anchor.toml`, and the copies in `worker/dfpn-worker/src/client.rs`, `indexer/src/subscriber.rs`, `sdk/dfpn-sdk/src/constants.ts` and `dashboard/src/api/solana.ts`. The SDK test checks the SDK copy.
- Anchor discriminators are `sha256("global:<ix>")[..8]` for instructions and `sha256("account:<Type>")[..8]` / `sha256("event:<Type>")[..8]` for accounts and events. Compute them (see `anchor_sighash` in `worker/dfpn-worker/src/client.rs`); never hardcode bytes without a test that checks them.
- Account layouts are Borsh with Anchor padding at the end. Decode with `BorshDeserialize::deserialize(&mut &data[..])`, not `try_from_slice`.
- Privileged instructions must check the caller against a stored authority or a PDA signer. A bare `Signer<'info>` named `authority` is not an access check.
- Add a unit test for any behaviour change. Tests must not need network access.
- Keep GitHub Actions pinned by commit SHA.

## Do not touch

- Accuracy, latency, cost and tokenomics figures in `README.md`, `docs/`, `documentation/`, `dashboard/` and `site/`. Do not add or change numbers without a reproducible benchmark in the repo.
- Program IDs and keypairs, unless the issue is about them. Never commit a keypair file.
- `site/` deploy files (`captain-definition`, `Dockerfile`, `entrypoint.sh`, `nginx.conf`), which are used for the hosted site.
- `Cargo.lock` and the `package-lock.json` files beyond what your change needs.

## Picking work

- Look for issues labelled [`agent-ready`](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready): they name the files involved and list "Done when" criteria.
- All open work is on the roadmap board: https://github.com/orgs/cryptuon/projects/1
- Comment on the issue to claim it, keep the PR to one issue, and link it with `Fixes #N`.
- See `CONTRIBUTING.md` for the PR flow and `SECURITY.md` for reporting security findings (public issues with the `security` label by default).
