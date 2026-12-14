# Token design (withdrawn)

!!! warning "Withdrawn, December 2026"
    The earlier token design for DFPN has been withdrawn. It included allocations and sales that the Cryptuon Research community rules out. Whether DFPN ever has a token is for the community to decide by consensus, once it is ready for mainnet. Any token would be earned through contribution or protocol work and never sold, with no team, advisor or investor allocation, and the maintainer bound by the same rules as every contributor. Cryptuon Research is community-driven, with no company or legal entity behind it; a DAO will be formed as the community grows.

## What remains as a design idea

DFPN still needs a way to make dishonest detection expensive. The protocol design keeps these ideas, none of which depend on a token or pay returns to token holders:

- **Operator stake (bond).** Workers and model developers lock a stake when they register. It is slashable for invalid results, missed deadlines, fraud or collusion, after a short challenge window. Stake amounts are design parameters and are not set.
- **Fee split.** A per-request fee paid by clients is shared between the workers that did the analysis (65%), the developers of the models used (20%), a community treasury (10%) and an insurance pool for disputes (5%).
- **Performance scoring.** Workers are weighted by accuracy (50%), availability (25%), latency (15%) and consistency (10%).

These are research parameters for a prototype that has not been deployed or audited. They will change as the community reviews them.
