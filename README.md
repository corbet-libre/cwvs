# cwvs — Waves

First-contact release and outcome coordination on member devices.

## Scope

### Purpose

First contact sends a wave, releases the protected first content once both reservations are accepted, and records an Answer, a respectful Close, or a Punish.

### Owns

- One sender introduction reservation and one recipient slot reservation for each wave; Answer refunds both together, Close refunds the recipient at once and the sender after the waiting period, silence refunds only the sender after that period, Punish burns both and blocks.
- Block and punish at any time in any conversation, using established-chat punishment and debt mechanics provided by cblc.
- Outcome receipt meaning for the public record as relative shares after a quorum.
- First contact originating from a group costs a Wave.

### Never

- Treat a Delivery ACK as an Answer, keep a second ledger, report success from disabled proofs, discard owed outcome evidence, allow offline first contact, or allow free unlimited messaging.

### States

Idle to Prepared to ReservationsAccepted to Released to Answered, Closed, SilentWaiting, or PunishmentPending to Settled.

### Test obligations

- Real proofs reserve both slots before release, with the refund rules above; Punish burns both and blocks.
- Retries and restarts cannot release twice, reset deadlines, or suppress owed outcomes.
- Established-chat punishment only through a verified cblc capability; the first wave from a group costs a Wave while joins do not.
- Full line and branch coverage with real round trips and no mocks of owned logic, covering injected delay, duplication, loss, cancellation, clock regression, corruption, and storage conflicts.
- State machine behavior with explicit states, legal inputs, outputs, and failure semantics; clock, randomness, storage, and network through injected ports.
- Atomic publication with durable acceptance before acknowledgement; unknown outcomes reconcile without regenerating keys, proofs, or effects.
- Community isolation, bounded sizes and work, errors without identifiers, plaintext, or secrets, identical test vectors on native and WebAssembly, reuse of maintained third-party code with no custom cryptography, and no personal identifiers in outbound requests.

## Status

Stream A scaffold only. Current owner capabilities do not establish the required
extension-state reservation/current-record proof or anonymous settlement.
First-contact release and punishment remain unavailable. No registry publication
or implementation acceptance. See [contract](docs/CONTRACT.md).
