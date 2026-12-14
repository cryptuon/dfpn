<p align="center">
  <img src="assets/banner.png" alt="DFPN Banner" width="100%" />
</p>

<h1 align="center">DFPN</h1>
<h3 align="center">A decentralized AI-verification network for synthetic media — on Solana</h3>

<p align="center">
  <a href="https://solana.com"><img src="https://img.shields.io/badge/Built%20on-Solana-9945FF?style=for-the-badge&logo=solana&logoColor=white" alt="Solana" /></a>
  <a href="https://www.anchor-lang.com"><img src="https://img.shields.io/badge/Anchor-0.30.1-blue?style=for-the-badge" alt="Anchor" /></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-1.77+-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green?style=for-the-badge" alt="MIT License" /></a>
</p>
<p align="center">
  <a href="https://vuejs.org"><img src="https://img.shields.io/badge/Dashboard-Vue%203-4FC08D?style=flat-square&logo=vue.js&logoColor=white" alt="Vue 3" /></a>
  <a href="https://www.typescriptlang.org"><img src="https://img.shields.io/badge/SDK-TypeScript-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="TypeScript" /></a>
  <a href="https://pytorch.org"><img src="https://img.shields.io/badge/Models-PyTorch-EE4C2C?style=flat-square&logo=pytorch&logoColor=white" alt="PyTorch" /></a>
  <a href="https://dfpn.cryptuon.com"><img src="https://img.shields.io/badge/Site-dfpn.cryptuon.com-8b5cf6?style=flat-square" alt="Site" /></a>
  <a href="https://github.com/cryptuon/dfpn/actions/workflows/ci.yml"><img src="https://github.com/cryptuon/dfpn/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
</p>

<p align="center">
  <b><a href="https://dfpn.cryptuon.com/">🌐 Site</a> · <a href="https://docs.cryptuon.com/dfpn/">📚 Docs</a> · <a href="https://github.com/cryptuon">🔬 Cryptuon Research</a></b>
</p>

<br/>

> **DFPN is a decentralized coordination layer for deepfake detection on Solana.** It connects clients who need media verified with independent node operators running their own detection models and GPU infrastructure. Economic incentives -- staking, rewards, and slashing -- ensure honest, accurate results without any central authority.

> **In 2026 terms:** DFPN is *verifiable AI as DePIN*. Many independent operators run detection models on their own GPUs; a commit-reveal protocol stops them copying each other; outliers get slashed; and every verdict is meant to be anchored on-chain with a reconstructable audit trail. It sits at the intersection of two of the year's strongest theses — **on-chain & verifiable AI** and **decentralized physical infrastructure (DePIN)** — applied to the one AI output nobody can afford to take on trust: whether a piece of media is real. See the [**ROADMAP**](ROADMAP.md) for the phased path to mainnet and the cheapest route to production.

> **Status (December 2026): research prototype, not deployed, not audited.** The Anchor programs, worker, indexer, SDK and dashboard build and have unit tests, but the end-to-end flow has not been run on a public cluster. The program IDs in `Anchor.toml` are placeholders (some collide with unrelated programs), several privileged instructions do not yet check who is calling them, and there is no DFPN token. Do not deploy this to mainnet or point it at real funds. Open problems are tracked as [issues](https://github.com/cryptuon/dfpn/issues), with [security](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Asecurity) items first, and on the [roadmap board](https://github.com/orgs/cryptuon/projects/1).
>
> **Token:** none exists. The draft token code in this repo is not deployed and has no value. Whether DFPN ever has a token is for the community to decide by consensus; any token would be earned, never sold.

<br/>

<table>
<tr>
<td align="center" width="33%">
<h4>Trustless Verification</h4>
<p>Multiple independent workers analyze every request. Commit-reveal protocol prevents collusion. Results are aggregated into consensus verdicts on-chain.</p>
</td>
<td align="center" width="33%">
<h4>Economic Security</h4>
<p>Workers post a stake as commitment. Accurate work earns a share of request fees. Fraud gets slashed. The goal is incentives that work without a trusted operator (no token exists, and none will be created without community consensus).</p>
</td>
<td align="center" width="33%">
<h4>Open & Composable</h4>
<p>Bring your own models. Bring your own GPUs. The protocol is the coordination layer -- detection capabilities are permissionlessly provided by operators.</p>
</td>
</tr>
</table>

---

## The Problem

AI-generated synthetic media is growing exponentially. Face swaps, voice clones, generated images, and manipulated videos erode trust in digital content. Centralized detection services create single points of failure, lack transparency, and concentrate power over what is deemed "real."

**DFPN decentralizes the solution.** Independent operators run diverse detection models. Economic incentives replace trust. On-chain transparency replaces black boxes.

---

## Why This Matters in 2026

Two narratives are converging, and DFPN sits exactly where they meet:

- **On-chain & verifiable AI.** As AI systems make more consequential decisions, "just trust the model" stops being acceptable. The open question of the year is *how do you verify an AI output without re-running it yourself?* DFPN's answer is economic: have many independent operators run the model, commit-reveal their results so they cannot copy each other, weight the aggregate by reputation, and slash the outliers. The verdict is not one company's opinion — it is a staked, auditable consensus.
- **DePIN (decentralized physical infrastructure).** Detection is GPU-bound physical work. DFPN is a DePIN network whose "physical resource" is inference capacity: operators contribute real GPUs, earn DFPN for accurate work, and the network's capacity scales with whoever plugs in hardware — no central data center, no single kill switch.

Deepfake detection is the ideal first application of verifiable-AI-as-DePIN because the output is a **single, checkable claim** ("manipulated / authentic / inconclusive") with real economic stakes and no privileged party who should own the answer. Newsrooms, platforms, and courts do not want a black-box score from one vendor — they want a verdict they can reconstruct and defend.

DFPN is deliberately *narrow and honest*: it is not a general "AI oracle," not a takedown service, and not a claim that detection is solved. It is a coordination layer that makes decentralized detection economically sound. The phased plan — and the cheapest path to a live network — is in [**ROADMAP.md**](ROADMAP.md).

---

## How It Works

```mermaid
sequenceDiagram
    participant C as Client
    participant S as Solana
    participant W1 as Worker 1
    participant W2 as Worker 2
    participant W3 as Worker 3

    C->>S: Submit request + fee
    S-->>W1: Task available
    S-->>W2: Task available
    S-->>W3: Task available
    W1->>W1: Run detection model
    W2->>W2: Run detection model
    W3->>W3: Run detection model
    W1->>S: Commit (hash of result)
    W2->>S: Commit (hash of result)
    W3->>S: Commit (hash of result)
    Note over S: Commit window closes
    W1->>S: Reveal result
    W2->>S: Reveal result
    W3->>S: Reveal result
    S->>S: Aggregate consensus
    S-->>C: Verdict + confidence
    S-->>W1: Reward
    S-->>W2: Reward
    S-->>W3: Reward
```

**Seven steps. Requests, commitments, reveals and settlement are on-chain; media and inference stay off-chain.**

1. **Submit** -- Client posts media hash + fee + required modalities
2. **Route** -- Workers poll for matching requests
3. **Analyze** -- Each worker runs their models locally (DFPN never sees inference)
4. **Commit** -- Workers lock in result hashes (prevents copying)
5. **Reveal** -- Results are disclosed and verified against commitments
6. **Consensus** -- Reputation-weighted aggregation produces a verdict
7. **Reward** -- Workers and model developers earn based on accuracy

---

## Participate

<table>
<tr>
<td width="33%">

### Run a Node

**For GPU operators and infrastructure providers**

Post an operator stake, run detection models on your hardware, and earn a share of fees for every request you process accurately.

- Min stake: **design parameter, not set**
- Hardware: RTX 3080+ GPU
- Earn: **65% of request fees**

[Get started as a Worker &rarr;](documentation/docs/getting-started/workers.md)

</td>
<td width="33%">

### Verify Media

**For platforms, newsrooms, and applications**

Submit images, videos, or audio for deepfake analysis. Get consensus verdicts from multiple independent workers with full audit trails.

- SDK: TypeScript (Python planned)
- Cost and latency: not measured yet; set by request fee and commit/reveal windows

[Get started as a Client &rarr;](documentation/docs/getting-started/clients.md)

</td>
<td width="33%">

### Build Models

**For ML researchers and algorithm developers**

Register your detection models on the network. Every time a worker uses your model to process a request, you earn a share of the fee.

- Stake: **20,000 DFPN** per model
- Earn: **20% of request fees**
- Supported: Image, Video, Audio, Face, Voice

[Get started as a Model Developer &rarr;](documentation/docs/getting-started/model-developers.md)

</td>
</tr>
</table>

---

## Detection Models

The worker ships wrappers for four open-source detectors, one per major modality. Weights are downloaded separately (`scripts/setup-models.sh`); some must be fetched by hand.

| Model | Modality | Architecture | Upstream benchmark |
|:------|:---------|:-------------|:-------------------|
| **face-forensics** | Face Manipulation | SBI / EfficientNet-B4 | FaceForensics++ (c23) |
| **universal-fake-detect** | AI-Generated Images | CLIP-ViT-L/14 | ProGAN-trained, cross-generator test set |
| **video-ftcn** | Video Authenticity | Xception + Temporal CNN | FaceForensics++ |
| **ssl-antispoofing** | Voice Cloning | wav2vec 2.0 / XLSR-53 | ASVspoof 2021 LA |

Accuracy and latency figures for these models (see `docs/detection-models.md`) are the ones reported by the original authors on their academic benchmarks. They have not been reproduced with these wrappers, and off-the-shelf detectors score far lower on in-the-wild media: [Deepfake-Eval-2024](https://arxiv.org/abs/2503.02857) reports AUC drops of 45-50% versus those benchmarks. A reproducible evaluation harness is planned ([benchmark issues](https://github.com/cryptuon/dfpn/issues?q=is%3Aissue+is%3Aopen+label%3Abenchmark)).

Workers can run any combination of models. Model developers can register new models permissionlessly.

---

## Token Design (withdrawn)

The earlier token design for DFPN has been withdrawn. It included allocations and sales that the Cryptuon Research community rules out. Whether DFPN ever has a token is for the community to decide by consensus, once it is ready for mainnet. Any token would be earned through contribution or protocol work and never sold, with no team, advisor or investor allocation, and the maintainer bound by the same rules as every contributor. Cryptuon Research is community-driven, with no company or legal entity behind it; a DAO will be formed as the community grows.

Operator stake that secures the protocol (with slashing for fraud) remains a design idea, not a source of returns for token holders. See the [notice](documentation/docs/concepts/tokenomics.md).

**Fee Distribution per Request (design)**

```
Workers           ██████████████████████████  65%
Model Developers  ████████                    20%
Treasury          ████                        10%
Insurance Pool    ██                           5%
```

**Scoring:** Accuracy (50%) + Availability (25%) + Latency (15%) + Consistency (10%)

---

## Architecture

```mermaid
graph TB
    subgraph Clients
        A[Web App / SDK]
    end

    subgraph Solana Programs
        B[Content Registry]
        C[Analysis Marketplace]
        D[Worker Registry]
        E[Model Registry]
        F[Rewards & Treasury]
    end

    subgraph Off-Chain
        G[Worker Daemon]
        H[Indexer API]
        I[Storage - IPFS / Arweave / S3]
    end

    subgraph Dashboard
        J[Vue.js SPA]
    end

    A -->|Submit Request| C
    A -->|Register Content| B
    G -->|Poll & Process| C
    G -->|Commit/Reveal| C
    G -->|Fetch Media| I
    D -->|Stake & Register| D
    E -->|Register Models| E
    F -->|Distribute Rewards| F
    H -->|Index On-Chain Data| C
    H -->|Index| D
    H -->|Index| E
    J -->|Query| H
    J -->|Wallet Connect| C
```

---

## Repository Structure

```
programs/               Solana smart contracts (Anchor)
  content-registry/     Media hash and provenance storage
  analysis-marketplace/ Request creation and result tracking
  model-registry/       Model metadata and versioning
  worker-registry/      Worker staking and reputation
  rewards/              Reward distribution and treasury
worker/                 Node operator client (Rust)
indexer/                REST API indexer (Axum + Tantivy)
sdk/                    TypeScript SDK
models/                 Pre-configured detection models
dashboard/              Vue.js web dashboard
documentation/          MkDocs user documentation
```

## Quick Start

```bash
# Run the dashboard locally
cd dashboard && npm install && npm run dev

# Run a worker node
./scripts/setup-models.sh
cargo run --release -p dfpn-worker -- --config config.yaml

# Build documentation
cd documentation && mkdocs serve
```

## Documentation

Full documentation is available at [dfpn.cryptuon.com](https://dfpn.cryptuon.com) and in the [`documentation/`](documentation/) directory:

- [Getting Started](documentation/docs/getting-started/index.md) -- Setup guides for workers, clients, and model developers
- [How It Works](documentation/docs/concepts/how-it-works.md) -- Request lifecycle, commit-reveal, consensus
- [Token design (withdrawn)](documentation/docs/concepts/tokenomics.md) -- Why the earlier token design was withdrawn
- [API Reference](documentation/docs/reference/api.md) -- REST API endpoints and response formats
- [FAQ](documentation/docs/community/faq.md) -- Common questions answered
- [Roadmap](ROADMAP.md) -- Vision, phased milestones, and the cheapest path to production

## Technology

| Layer | Stack |
|:------|:------|
| Blockchain | Solana, Anchor 0.30.1, SPL Token |
| Worker | Rust, Tokio, Clap |
| Indexer | Rust, Axum, Tantivy |
| Dashboard | Vue 3, TypeScript, Tailwind CSS 4, Chart.js |
| SDK | TypeScript, @solana/web3.js |
| Detection | Python, PyTorch, CLIP, wav2vec 2.0 |

## Contributors

Thanks to everyone who has contributed. Pick an issue labelled [`good first issue`](https://github.com/cryptuon/dfpn/issues?q=is%3Aopen+label%3A%22good+first+issue%22)
or browse the [roadmap board](https://github.com/orgs/cryptuon/projects/1) to join them.

[![Contributors](https://contrib.rocks/image?repo=cryptuon/dfpn)](https://github.com/cryptuon/dfpn/graphs/contributors)

See the [org-wide contributors wall](https://github.com/cryptuon/.github/blob/main/CONTRIBUTORS.md).

---

<p align="center">
  <b>DFPN</b> -- Trust, but verify. At scale.<br/>
  <a href="LICENSE">MIT License</a>
</p>

---

## Part of Cryptuon Research

`dfpn` is one of [20 open-source blockchain-infrastructure projects](https://www.cryptuon.com/projects) from **[Cryptuon Research](https://www.cryptuon.com)** — blockchain theory, shipped as protocols.

**Related projects:** [SolanaLM](https://solanalm.cryptuon.com/) · [Mentat](https://mentat.cryptuon.com/) · [Njord](https://njord.cryptuon.com/)

Docs: [docs.cryptuon.com/dfpn](https://docs.cryptuon.com/dfpn/) · Contact: [contact@cryptuon.com](mailto:contact@cryptuon.com)
