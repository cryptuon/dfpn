# Security Policy

## Reporting a vulnerability

Please do not report security problems in public issues, discussions or pull requests.

1. **Preferred:** use GitHub private vulnerability reporting. Open the repository's **Security** tab and choose **Report a vulnerability** (direct link: https://github.com/cryptuon/dfpn/security/advisories/new).
2. **Fallback:** email **contact@cryptuon.com** with the subject line `[security] dfpn`.

Expect an initial acknowledgement within a few working days.

When reporting, please include:

- A description of the vulnerability and its potential impact
- Steps to reproduce, or a proof-of-concept where possible
- The affected commit
- Any mitigations or workarounds you've identified

## Coordinated disclosure

We'll work with you to understand the issue, assess severity, and prepare a fix. We ask that you:

- Give a reasonable window for a fix to land before any public disclosure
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
