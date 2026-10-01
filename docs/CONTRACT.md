# Waves contract

Idle → Prepared → ReservationsAccepted → Released → Answered / Closed /
SilentWaiting / PunishmentPending → Settled. These are required owner states,
not a claim that this scaffold implements their successful transitions.

Release requires actual accepted outgoing and incoming obligations and current
record checks for the exact parties/community/conversation and immutable deadline.
Answer refunds both; Close refunds the recipient immediately and the sender at
the original deadline; silence refunds only the sender at that deadline. Punish
burns both and blocks. Wallet owns arithmetic, proofs, accepted journal and
uncertain settlement reconciliation. No second ledger or transcript version.

The existing peer-reservation-v3 verifier proves legacy account-state-v2, not the
extension state carrying inbox, debt and quorum. AccountAcceptance alone is not
peer capacity/currentness. Missing owner evidence must refuse, never simulate a
success. An issuer observation does not prove that no later obligation exists.

Pending proof/capability contracts are an external integration dependency. Domain
outputs require a shared cwst candidate/checkpoint with Contacts/Threads/Delivery
before release. Delivery ACK is distinct from every Wave outcome.
