# Security Policy

## Reporting a vulnerability

DFPN is pre-launch. Security findings are tracked in **public issues** on purpose, so that fixes and discussion stay visible.

1. **Default:** open an issue with the `security` label: https://github.com/cryptuon/dfpn/issues/new
2. **If a finding must stay private** (for example, it affects a deployment someone else runs), use **[Report a vulnerability](https://github.com/cryptuon/dfpn/security/advisories/new)** instead, or email **contact@cryptuon.com** with the subject line `SECURITY: dfpn`.

Expect an initial acknowledgement within a few working days.

When reporting, please include:

- A description of the vulnerability and its potential impact
- Steps to reproduce, or a proof-of-concept where possible
- The affected commit
- Any mitigations or workarounds you've identified

## Coordinated disclosure

We'll work with you to understand the issue, assess severity, and prepare a fix. We ask that you:

- If you reported privately, give a reasonable window for a fix to land before disclosing it publicly
- Test only against a local validator or your own devnet deployment, never against other people's deployments, funds or data
- Don't use the vulnerability beyond what's needed to demonstrate it

Once a fix is shipped, we're happy to credit the reporter unless they prefer to remain anonymous.

## Scope

This policy covers the source code in this repository: the on-chain programs, off-chain services, SDKs and web front ends. It does not cover:

- Third-party dependencies (please report those upstream first)
- Issues in user infrastructure caused by misconfiguration
- Vulnerabilities that require physical access to the system

Note that this project is a research prototype that has not been audited or deployed to mainnet. Known design-level gaps are tracked as public issues labelled `security`; you don't need to report those again.

## Supported versions

Only the `main` branch is supported. There are no tagged releases yet.

## Bug bounty

We don't operate a bug bounty program. Reports are appreciated and credited, but we don't offer monetary rewards at this time.
