# Waves contract

The reservation journal commits Prepared → ReservationsAccepted. Both
actual Wallet extension-proof capabilities must match the exact previously
checkpointed sender and recipient contexts. The journal stores public proof
contexts, never account openings, proof-worker state or a duplicate balance.

Community encoding is Accounting's SHA-256 of the canonical community string;
member encoding is Accounting's SHA-256 of the canonical 48-byte CPSD pseudonym.
The trusted runtime supplies that member identity. This journal does not grant
membership or map arbitrary display strings into pseudonyms.

The pair binds reversed owner/peer and authority fields, sender role zero,
recipient role one, common nonce/group/policy/history and immutable opening and
expiry times. Each proof binds its own independently selected one-use challenge.
A previously used nonce or either challenge cannot identify a fresh offer. The
clock is rechecked at commit, and rollback below the durable observation refuses.
Expired entries remain stored; there is no deletion/reset or silent pruning.
Competing candidates compare the exact base journal and Storage generation.
Unknown writes require reopening the same encrypted Store and inspecting the
original nonce. Drop before commit publishes nothing; no reservation transaction
emits a transport output.

Release still needs the same atomic checkpoint as the actual first message,
Contacts and Wallet adoption. Delivery currently accepts Established contacts
only; enabling Pending requires the sealed first-contact release capability,
not a blanket relaxed contact check. ReservationsAccepted cannot be supplied as
`cthr::DirectAuthority` and cannot fabricate a `ctcs::OutcomeAuthority` Answer.

Answer refunds both; Close refunds the recipient immediately and the sender at
the original deadline; silence refunds only the sender at that deadline. Wallet
owns transitions, arithmetic, proofs and uncertain reconciliation. Its concrete
settled-outcome capability is consumed by `record_outcome`. Delivery ACK is separate from all
these outcomes. The MVP requires the original Beacon record-frontier epoch
commitment and zero-knowledge inclusion plus punishment. These remain required
owner integrations; no currentness boolean, per-member query or proof substitute
can grant first-contact release.

`record_outcome` accepts only Wallet's private-constructor VerifiedWaveOutcome,
matched to the exact retained context. Answer requires both reservation proofs
already recorded and the local member's settled slot. Close records the
recipient's real decision; Silence records only the sender's refund after the
original deadline. The two refund facts can arrive in either order. Each role
can be consumed once, and Answer cannot mix with Close or Silence. Original
receipt digests are retained; no new deadline or implicit recipient decision is
introduced. Delayed valid Answer/Close evidence can be recorded after expiry
because Wallet verifies its original accepted-at time.

OutcomeRecorded is evidence progress, not an adopted Wallet checkpoint or an
established Contact. No current method grants release, produces an MLS output,
implements OutcomeAuthority, or bypasses the required combined transaction.

Proof-backed positive tests must use the actual extension relation and independent
counterpart verifier. Private constructors, deserialization, a bool/callback or
legacy peer-v3 reservations cannot manufacture accepted test capabilities.
All native/browser and 100% reachable line/branch gates remain required.
