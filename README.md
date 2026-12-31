<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.svg">
    <img src=".github/assets/banner-light.svg" alt="DFPN: open deepfake detection by staked, independent workers" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/cryptuon/dfpn/actions/workflows/ci.yml"><img src="https://github.com/cryptuon/dfpn/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <a href="#status"><img src="https://img.shields.io/badge/status-research%20prototype-orange" alt="Status: research prototype"></a>
  <img src="https://img.shields.io/badge/token-none-lightgrey" alt="Token: none">
  <img src="https://img.shields.io/badge/Solana-Anchor%200.30.1-9945FF?logo=solana&logoColor=white" alt="Solana, Anchor 0.30.1">
  <a href="https://github.com/cryptuon/dfpn/issues?q=is%3Aopen+label%3A%22good+first+issue%22"><img src="https://img.shields.io/github/issues/cryptuon/dfpn/good%20first%20issue?label=good%20first%20issues" alt="Good first issues"></a>
  <a href="https://github.com/cryptuon/dfpn/discussions"><img src="https://img.shields.io/github/discussions/cryptuon/dfpn" alt="Discussions"></a>
</p>

<p align="center">
  <a href="https://docs.cryptuon.com/dfpn/">Docs</a> ·
  <a href="https://dfpn.cryptuon.com/">Website</a> ·
  <a href="https://github.com/orgs/cryptuon/projects/1">Roadmap board</a> ·
  <a href="https://github.com/cryptuon/dfpn/discussions">Discussions</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="https://github.com/cryptuon/talent">Talent hub</a>
</p>

**Prototype Solana protocol for deepfake detection: staked workers run open models and commit-reveal their verdicts.**

DFPN is a coordination layer for deepfake and synthetic-media detection on Solana. A client submits a media hash and a
fee; independent, staked workers run open-source detectors on their own hardware, commit a hash of their verdict,
reveal it after the commit window closes, and the protocol aggregates a reputation-weighted verdict and splits the fee.
It is for ML researchers with detection models, GPU operators, and platforms or newsrooms that want a verdict they can
reconstruct rather than one vendor's black-box score. Off-the-shelf detectors score far lower on in-the-wild media than
on academic benchmarks ([Deepfake-Eval-2024](https://arxiv.org/abs/2503.02857) reports AUC drops of 45-50%), which is
why DFPN treats a verdict as a signal from many independent models rather than a single answer.

<p align="center"><img src=".github/assets/terminal.svg" alt="Terminal session: the worker's commit-reveal unit tests passing and the dfpn-worker command list" width="860"></p>

## Status

> **Research prototype (December 2026): not deployed, not audited.** Do not deploy this to mainnet or point it at real
> funds.

- **Builds and has unit tests:** the five Anchor programs (host build), the worker daemon, the indexer, the TypeScript
  SDK and the dashboard.
- **Not yet working end to end:** the full request, commit, reveal, finalize and reward flow has never run on a public
  cluster, and `commit_result` / `reveal_result` currently reject real worker and model accounts
  ([#7](https://github.com/cryptuon/dfpn/issues/7)).
- **Open P0 security issues (access control):** anyone can drain the fee vault via `allocate_reward` + `claim_rewards`
  ([#3](https://github.com/cryptuon/dfpn/issues/3)); anyone can slash any worker and receive the stake
  ([#4](https://github.com/cryptuon/dfpn/issues/4)); `finalize_request` trusts unverified reveal accounts and an
  unchecked fee vault ([#5](https://github.com/cryptuon/dfpn/issues/5)); `resolve_dispute` has no authority check
  ([#6](https://github.com/cryptuon/dfpn/issues/6)); registry governance instructions accept any signer
  ([#8](https://github.com/cryptuon/dfpn/issues/8)). All
  [security issues](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Asecurity) come first.
- **Placeholders:** program IDs in `Anchor.toml` are placeholders, and some collide with unrelated programs
  ([#9](https://github.com/cryptuon/dfpn/issues/9)). Anchor 0.30.1 and Solana 1.18 are outdated
  ([#10](https://github.com/cryptuon/dfpn/issues/10)).
- **Not measured:** detector accuracy, cost and latency with these wrappers
  ([#16](https://github.com/cryptuon/dfpn/issues/16)).

**Token:** none exists. The draft token code in this repo is not deployed and has no value. Whether DFPN ever has a token is for the community to decide by consensus; any token would be earned, never sold.

## How it works

Requests, commitments, reveals and settlement are on-chain; media and inference stay off-chain. The participants
below are the programs and binaries in this repo.

```mermaid
sequenceDiagram
    participant C as Client (sdk/dfpn-sdk)
    participant M as analysis-marketplace program
    participant W as Workers (worker/dfpn-worker)
    participant WR as worker-registry program
    participant R as rewards program

    W->>WR: register_worker (post stake)
    C->>M: create_request (media hash, modalities, fee)
    W->>M: poll for matching requests
    W->>W: run detection models locally (models/)
    W->>M: commit_result (sha256 of result and salt)
    Note over M: commit window closes
    W->>M: reveal_result (result and salt)
    M->>M: check reveals against commitments
    M->>M: finalize_request (reputation-weighted verdict)
    M->>R: process_request_rewards (fee split)
    M-->>C: verdict and confidence
```

1. **Submit**: the client posts a media hash, fee and required modalities (`create_request`).
2. **Route**: workers poll for matching requests (the [indexer](indexer/) serves a REST view of on-chain state).
3. **Analyze**: each worker runs its models locally; DFPN never sees inference.
4. **Commit**: workers lock in result hashes, which prevents copying.
5. **Reveal**: results are disclosed and verified against the commitments.
6. **Consensus**: reputation-weighted aggregation produces a verdict.
7. **Reward**: workers and model developers are paid from the request fee (design: 65% workers, 20% model developers,
   10% treasury, 5% insurance pool).

The `content-registry` program records media hashes and provenance claims, and `model-registry` tracks detection models.

## Features

| Feature | Status | Link |
|---|---|---|
| Anchor programs: marketplace, worker/model/content registries, rewards | 🚧 builds and unit-tested; P0 access-control fixes open | [`programs/`](programs/) |
| Commit-reveal hashing and verification in the worker | ✅ works (unit-tested) | [`commit_reveal.rs`](worker/dfpn-worker/src/commit_reveal.rs) |
| Worker daemon: poll, commit, reveal | 🚧 in progress | [#7](https://github.com/cryptuon/dfpn/issues/7), [#13](https://github.com/cryptuon/dfpn/issues/13) |
| Wrappers for four open-source detectors | 🚧 in progress (weights fetched separately) | [`models/`](models/), [#15](https://github.com/cryptuon/dfpn/issues/15) |
| Indexer REST API (Axum + Tantivy) | 🚧 in progress (event matching broken) | [#12](https://github.com/cryptuon/dfpn/issues/12) |
| TypeScript SDK | 🚧 in progress (instruction builders tested offline) | [SDK tests](sdk/dfpn-sdk/test/) |
| Vue dashboard | ✅ builds | [`dashboard/`](dashboard/) |
| End-to-end localnet demo | 📋 planned | [#38](https://github.com/cryptuon/dfpn/issues/38) |
| Reproducible accuracy and latency benchmark | 📋 planned | [#16](https://github.com/cryptuon/dfpn/issues/16) |
| C2PA Content Credentials alongside detection | 📋 planned | [#17](https://github.com/cryptuon/dfpn/issues/17) |
| Python SDK | 📋 planned | [#18](https://github.com/cryptuon/dfpn/issues/18) |

The TypeScript SDK exposes `deriveFeeEscrowPDA(contentHash, nonce)` for the per-request escrow.
`DFPNClient` reads the mint from the rewards treasury and fetches the stored request on cancellation.
For direct instruction builders, pass the escrow as `feeVault` on create and cancel, and supply
`dfpnMint` on create. Finalization takes `feeEscrow`, the rewards `feeVault` and `epochConfig`.
Claims also require the rewards `feeVault`. Reveals no longer take `workerAccount`.

## Quick start

Prerequisites: **Rust 1.95.0** (pinned in CI: `solana-client` 1.18 fails to compile on newer Rust), `libudev-dev`,
`pkg-config`, `libssl-dev`, and **Node 22 / npm 10**. These commands mirror
[`.github/workflows/ci.yml`](.github/workflows/ci.yml); tests need no network.

```bash
git clone https://github.com/cryptuon/dfpn.git
cd dfpn
rustup toolchain install 1.95.0 && rustup override set 1.95.0

# Rust workspace (Anchor programs built for the host, worker, indexer)
cargo test --workspace

# TypeScript SDK and Anchor test sources
npm ci
npx tsc --noEmit -p .
npm test -w @dfpn/sdk

# Dashboard
cd dashboard && npm ci && npm run build
```

Run the pieces locally (nothing is deployed, so a worker has no cluster to talk to yet):

```bash
# Dashboard dev server
cd dashboard && npm install && npm run dev

# Stake and reward operations need dfpn_mint in the worker YAML: the SPL mint the programs were initialised with.
# No DFPN token exists; on a local validator, create a test mint and use its address.
# Worker: download model weights, then start the daemon
./scripts/setup-models.sh
cargo run --release -p dfpn-worker -- --config config.yaml start   # config-cpu.yaml for CPU-only

# User documentation
cd documentation && mkdocs serve
```

The worker accepts direct HTTPS media URLs that resolve to public addresses. It skips proxies and refuses
redirects. Set `storage.state_dir` (default `~/.local/state/dfpn`) to a private, persistent directory.
It holds the salts and results needed to resume pending reveals after a restart with the same network and wallet.

Not in CI yet: `anchor build` / `anchor test` (needs the Anchor CLI and a local validator; `tests/dfpn.ts` is out of
sync with the programs, [#11](https://github.com/cryptuon/dfpn/issues/11)), and the Python model wrappers (need
PyTorch and downloaded weights).

## Project layout

```text
programs/               Anchor programs, one crate each
  shared/               types, constants, PDA seeds, commitment helpers, CPI into rewards
  analysis-marketplace/ requests, commit/reveal, finalize, disputes
  worker-registry/      worker staking and reputation
  model-registry/       model metadata and versioning
  content-registry/     media hashes and provenance claims
  rewards/              treasury, fee split, reward accounts, epochs
worker/dfpn-worker/     node operator daemon (Rust, Tokio)
indexer/                REST API indexer (Axum + Tantivy)
sdk/dfpn-sdk/           TypeScript SDK
models/                 Python wrappers and weight download scripts for the four detectors
dashboard/              Vue 3 explorer
tests/                  Anchor integration tests (mocha, need a validator)
site/                   Astro marketing site
docs/                   design docs (architecture, commit-reveal protocol, threat model)
documentation/          MkDocs user documentation (docs.cryptuon.com/dfpn)
```

## Why this matters in 2026

Two narratives meet here. **On-chain and verifiable AI**: as AI systems make more consequential decisions, "just trust
the model" stops being acceptable. DFPN's answer is economic: many independent operators run the model, commit-reveal
their results so they cannot copy each other, the aggregate is weighted by reputation, and outliers are slashed.
**DePIN**: detection is GPU-bound physical work, and the network's capacity would scale with whoever plugs in hardware,
earning a share of request fees, with no central data center.

Deepfake detection suits this because the output is a **single, checkable claim** ("manipulated / authentic /
inconclusive") with real stakes and no privileged party who should own the answer. DFPN is deliberately narrow: not a
general "AI oracle", not a takedown service, and not a claim that detection is solved. The phased plan, and the
cheapest path to a live network, is in [ROADMAP.md](ROADMAP.md).

## Participate (design)

- **Run a node** (GPU operators): post an operator stake (amount is a design parameter, not set), run detection models
  on your hardware (RTX 3080+ suggested), and earn a share of fees (design: 65%) for accurate work.
  [Worker guide](documentation/docs/getting-started/workers.md).
- **Verify media** (platforms, newsrooms, apps): submit images, video or audio and get a verdict from multiple workers
  with an audit trail. TypeScript SDK (Python planned). Cost and latency are not measured yet; they are set by the
  request fee and commit/reveal windows. [Client guide](documentation/docs/getting-started/clients.md).
- **Build models** (ML researchers): register detection models; when a worker uses your model you earn a share of the
  fee (design: 20%). Model stake is a design parameter, not set. Supported modalities: image, video, audio, face, voice.
  [Model developer guide](documentation/docs/getting-started/model-developers.md).

## Reference

### Detection models

The worker ships wrappers for four open-source detectors, one per major modality. Weights are downloaded separately
(`scripts/setup-models.sh`); some must be fetched by hand.

| Model | Modality | Architecture | Upstream benchmark |
|:------|:---------|:-------------|:-------------------|
| **face-forensics** | Face Manipulation | SBI / EfficientNet-B4 | FaceForensics++ (c23) |
| **universal-fake-detect** | AI-Generated Images | CLIP-ViT-L/14 | ProGAN-trained, cross-generator test set |
| **video-ftcn** | Video Authenticity | Xception + Temporal CNN | FaceForensics++ |
| **ssl-antispoofing** | Voice Cloning | wav2vec 2.0 / XLSR-53 | ASVspoof 2021 LA |

Accuracy and latency figures for these models (see `docs/detection-models.md`) are the ones reported by the original
authors on their academic benchmarks. They have not been reproduced with these wrappers, and off-the-shelf detectors
score far lower on in-the-wild media: [Deepfake-Eval-2024](https://arxiv.org/abs/2503.02857) reports AUC drops of
45-50% versus those benchmarks. A reproducible evaluation harness is planned
([benchmark issues](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Abenchmark)).

Workers can run any combination of models. Model developers can register new models permissionlessly.

### Token design (withdrawn)

The earlier token design for DFPN has been withdrawn. It included allocations and sales that the Cryptuon Research
community rules out. Whether DFPN ever has a token is for the community to decide by consensus, once it is ready for
mainnet. Any token would be earned through contribution or protocol work and never sold, with no team, advisor or
investor allocation, and the maintainer bound by the same rules as every contributor.

Operator stake that secures the protocol (with slashing for fraud) remains a design idea, not a source of returns for
token holders. See the [notice](documentation/docs/concepts/tokenomics.md).

**Fee distribution per request (design)**

```
Workers           ██████████████████████████  65%
Model Developers  ████████                    20%
Treasury          ████                        10%
Insurance Pool    ██                           5%
```

**Scoring (design):** Accuracy (50%) + Availability (25%) + Latency (15%) + Consistency (10%)

### Architecture

```mermaid
graph TB
    subgraph Clients
        A["Web app / SDK (sdk/dfpn-sdk)"]
    end

    subgraph Programs["Solana programs (programs/)"]
        B["content-registry"]
        C["analysis-marketplace"]
        D["worker-registry"]
        E["model-registry"]
        F["rewards"]
    end

    subgraph OffChain["Off-chain"]
        G["Worker daemon (worker/dfpn-worker)"]
        H["Indexer API (indexer/)"]
        I["Media storage: IPFS / Arweave / S3"]
    end

    subgraph Dashboard
        J["Vue SPA (dashboard/)"]
    end

    A -->|Submit request| C
    A -->|Register content| B
    G -->|Poll and process| C
    G -->|Commit / reveal| C
    G -->|Stake and register| D
    G -->|Fetch media| I
    C -->|Fee split| F
    H -->|Index on-chain data| C
    H -->|Index| D
    H -->|Index| E
    J -->|Query| H
    J -->|Wallet connect| C
```

### Technology

| Layer | Stack |
|:------|:------|
| Blockchain | Solana, Anchor 0.30.1, SPL Token |
| Worker | Rust, Tokio, Clap |
| Indexer | Rust, Axum, Tantivy |
| Dashboard | Vue 3, TypeScript, Tailwind CSS 4, Chart.js |
| SDK | TypeScript, @solana/web3.js |
| Detection | Python, PyTorch, CLIP, wav2vec 2.0 |

### Documentation

Full documentation is at [docs.cryptuon.com/dfpn](https://docs.cryptuon.com/dfpn/) (source in
[`documentation/`](documentation/)):

- [Getting Started](documentation/docs/getting-started/index.md): setup guides for workers, clients, and model developers
- [How It Works](documentation/docs/concepts/how-it-works.md): request lifecycle, commit-reveal, consensus
- [Token design (withdrawn)](documentation/docs/concepts/tokenomics.md): why the earlier token design was withdrawn
- [API Reference](documentation/docs/reference/api.md): REST API endpoints and response formats
- [FAQ](documentation/docs/community/faq.md): common questions answered
- [Roadmap](ROADMAP.md): vision, phased milestones, and the cheapest path to production
- Design docs in [`docs/`](docs/): [commit-reveal protocol](docs/commit-reveal-protocol.md), [threat model](docs/threat-model.md), [Solana design](docs/solana-design.md)

## Research

DFPN's design comes from the whitepaper "Decentralized Deepfake Detection Blockchain Network using Dynamic Algorithm
management" ([sarkar-dipankar/deepfake-detection-network](https://github.com/sarkar-dipankar/deepfake-detection-network)).
A `CITATION.cff` is tracked in [#49](https://github.com/cryptuon/dfpn/issues/49).

## Contributing

The highest-impact work is the open security fixes, and there are also small, well-scoped worker, SDK and docs issues.

- Start with an issue labelled [`good first issue`](https://github.com/cryptuon/dfpn/issues?q=is%3Aopen+label%3A%22good+first+issue%22)
  or [`agent-ready`](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready)
  (each names the files involved and has "Done when" criteria).
- Security work: [open `security` issues](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Asecurity)
  (see [SECURITY.md](SECURITY.md) for reporting).
- See everything that is planned on the [roadmap board](https://github.com/orgs/cryptuon/projects/1).
- Ask questions or propose ideas in [Discussions](https://github.com/cryptuon/dfpn/discussions).
- Read [CONTRIBUTING.md](CONTRIBUTING.md) for the PR flow and [AGENTS.md](AGENTS.md) for commands, layout and
  conventions (for coding agents and humans alike).
- Looking for a longer-term role? See the [Cryptuon talent hub](https://github.com/cryptuon/talent).

Cryptuon Research is community-driven, with no company or legal entity behind it; a DAO will be formed as the community
grows, and mainnet launches and tokens happen only by community consensus (see the
[charter](https://github.com/cryptuon/.github/blob/main/CHARTER.md)).

## Contributors

Thanks to everyone who has contributed. Pick an issue labelled [`good first issue`](https://github.com/cryptuon/dfpn/issues?q=is%3Aopen+label%3A%22good+first+issue%22)
or browse the [roadmap board](https://github.com/orgs/cryptuon/projects/1) to join them.

[![Contributors](https://contrib.rocks/image?repo=cryptuon/dfpn)](https://github.com/cryptuon/dfpn/graphs/contributors)

See the [org-wide contributors wall](https://github.com/cryptuon/.github/blob/main/CONTRIBUTORS.md).

## License

[MIT](LICENSE)

---

## Part of Cryptuon Research

`dfpn` is one of [20 open-source blockchain-infrastructure projects](https://www.cryptuon.com/projects) from **[Cryptuon Research](https://www.cryptuon.com)**: blockchain theory, shipped as protocols.

**Related projects:** [SolanaLM](https://solanalm.cryptuon.com/) · [Mentat](https://mentat.cryptuon.com/) · [Njord](https://njord.cryptuon.com/)

Docs: [docs.cryptuon.com/dfpn](https://docs.cryptuon.com/dfpn/) · Contact: [contact@cryptuon.com](mailto:contact@cryptuon.com)
