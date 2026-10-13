# cwvs — Waves

First-contact release and outcome coordination on member devices.

## Scope

Reserve one sender introduction and one recipient slot, release protected first
content only after both actual extension reservations and a shared durable
checkpoint, and retain Answer/Close/silence obligations through uncertain writes.
Delivery ACK never means Answer. Group-origin first contact also costs a Wave.

The MVP and alpha use introduction balance, punishment and the public record
(Julian 2026-10-02 and 2026-10-11). Punishment and record-currentness evidence
are still missing owner interfaces; see the Waves proposal.

## Current candidate

`Waves::load`, `prepare_offer`, `accept_reservations`, `offer` and `reservations`
implement the reservation journal. `Candidate::commit` persists it in the actual
encrypted Storage transaction. Both proofs are concrete
`cwlt::wave::VerifiedWaveReservation` capabilities; requests/JSON cannot substitute.
Counterparty roles, identities, authorities, community, nonce, group, policy,
history and original deadlines must match the previously committed offer. Each
party's independently selected challenge is retained and cannot be reused.

This candidate is uncompiled and depends on Wallet's unreleased extension Wave
API. Storage/restart/refusal vectors are written; accepted-proof integration,
actual browser and strict reachable line/branch coverage remain outstanding.

`ReservationsAccepted` is reservation progress only. No release authority, MLS
content or accepting outcome adapter is exposed. The combined Wallet/Contacts/
Threads/Delivery checkpoint still needs owner integration. `record_outcome`
consumes actual Wallet VerifiedWaveOutcome capabilities into durable evidence,
including independent recipient Close and fixed-deadline sender Silence. It does
not establish Contacts or adopt Wallet state. Outcome proof round-trip tests and
remote compilation remain pending. No registry publication or implementation acceptance.
See [contract](docs/CONTRACT.md).
