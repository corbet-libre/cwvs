# cwvs agent notes

Work in a lane (`~/agents/scratch/lane-new <lane>`); never edit `~/agents/scratch/ws`.
Run commands from the lane root (`<lane>/ws`); `<lane>` below is your lane name.

Build and test (quote the verdict line, never infer from a pipe):
- `~/agents/scratch/cbuild <lane> test -p cwvs` — native vectors, green: `6 passed; 0 failed`, exit 0
- `~/agents/scratch/cbuild <lane> clippy -p cwvs --all-targets -- -D warnings` — must be clean
- `~/agents/scratch/cbuild <lane> fmt -p cwvs -- --check` — must be clean
- Full gate (wasm `--test waves`, nightly coverage) runs in CI only: `.ci/verify.sh`.

Land: `cargo fmt` in touched repos, rebase on main (never force-push),
`cbuild <lane> xtask land --dry`, then `xtask land`.

Invariants (rule -> enforcing test in `tests/waves.rs` unless noted):
- Delivery ACK is never Answer; only `WaveOutcome::Answer` + receipt releases
  -> types only, no dedicated test yet (`src/lib.rs::answered/claimed/releases`)
- No deadline resets; expiry never renews the offer
  -> `offers_checkpoint_exact_deadlines_without_releasing_content`
- Dual real `VerifiedWaveReservation` capabilities; the 13-field transcript must match
  -> `counterpart_splicing_and_changed_deadlines_are_refused`
- No replay: nonce/challenge reuse refused
  -> `offers_checkpoint_exact_deadlines_without_releasing_content`
- No release before `ReservationsAccepted`; drops publish nothing
  -> `a_conversation_is_never_linked_before_the_reservations_are_accepted`
- Claim needs accepted reservations on the recipient's own device, once, while live
  -> `a_claimed_answer_needs_accepted_reservations_and_the_recipients_own_device`
- Monotone clock; rollback refused
  -> `counterpart_splicing_and_changed_deadlines_are_refused`
- Proof authenticity is types + `forbid(unsafe_code)` + clippy; only Wallet
  private-ctor capabilities are accepted (`src/lib.rs::accept_reservations`)
- Punishment/public-record owner integration is still missing and gates release (`README.md`)

Pointers: `src/lib.rs` (only source file), `tests/waves.rs` (only test file),
`docs/CONTRACT.md`, `.ci/verify.sh`.
Commits: explicit paths, imperative, author per `~/agents/AGENT.md`; no AI trailers.
First-party deps follow `main` with one locked revision; LGPL-3.0-only WITH
linking exception, no GPL/AGPL-only deps; no registry publication.
