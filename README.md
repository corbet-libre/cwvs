# cwvs — Waves

First-contact release and outcome coordination on member devices.

## Scope

Own the first-contact transcript, release permission, and Answer/Close/silence/
Punish outcome semantics. Require both accepted reservations and current record
checks before releasing protected content. Retain original deadlines and pending
obligations through retry, cancellation, restart and uncertain settlement.

Use Wallet's actual proofs and signed acceptances, Contacts' private relationship
journal, Threads' real encrypted messages and Delivery's durable recipient ACKs.
Never duplicate accounting, equate ACK with Answer, permit offline first contact,
or accept a planner, caller boolean or stale certificate as release authority.

**States.** Idle → Prepared → ReservationsAccepted → Released → Answered, Closed,
SilentWaiting or PunishmentPending → Settled. Original deadlines and uncertain
settlement survive retries and restart.

**Ports.** Prepare/receive offers, authorize release, Answer, Close, Punish, timeout
and resume through Wallet/accounting's verified owner capabilities. Established
punishment uses the same verified accounting owner; no second ledger.

**Invariants and tests.** Both real accepted reservations and current record checks
precede release. Answer refunds both; Close refunds the recipient immediately and
the sender after the waiting period; silence refunds only the sender after that
period; Punish burns both and blocks. Public records expose relative outcome shares
after the configured quorum. Group-origin first contact costs a Wave; group joins
do not. Tests must cover real proofs, retries, original deadlines, exact outcomes
and retained owed evidence. No acceptance from disabled or unavailable proofs.

## Status

Stream A scaffold only. Current owner capabilities do not establish the required
extension-state reservation/current-record proof or anonymous settlement.
First-contact release and punishment remain unavailable. No registry publication
or implementation acceptance. See [contract](docs/CONTRACT.md).
