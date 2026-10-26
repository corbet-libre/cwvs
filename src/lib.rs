//! Durable first-contact reservation transcripts on the member device.
//!
//! Both concrete Wallet proofs must match the previously checkpointed offer.
//! This journal records real reservation and settled-outcome evidence. It does
//! not grant content release or update Contacts: those still require the shared
//! Wallet/Contacts/Threads/Delivery checkpoint. ReservationsAccepted is not Answer.
pub use cwlt::wave::{VerifiedWaveOutcome, VerifiedWaveReservation, WaveContext, WaveOutcome};

/// P5: online-only Wave state machine + symmetric accounting as pure logic.
pub mod state_model;
use cwst::{Change, Store, backend::Backend};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const OWNER: &str = "cwvs";
const KEY: &[u8] = b"reservations.v1";
pub const MAX_RESERVATIONS: usize = 128;
pub const MAX_JOURNAL_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Error {
    Encoding,
    Limit,
    Scope,
    Transcript,
    Replay,
    Expired,
    Clock,
    State,
    Conflict,
    Storage,
}
pub type Result<T> = std::result::Result<T, Error>;

/// Committed evidence progress only; no variant alone permits MLS content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum State {
    Prepared,
    ReservationsAccepted,
    /// The recipient answered on this device: the conversation may open at once
    /// while the Answer proof is still being produced. Own action only; the
    /// settled Answer upgrades it, a failed or uncertain proof reverts it.
    Claimed,
    OutcomeRecorded,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ReservationView {
    pub nonce: [u8; 32],
    pub opened_at: u64,
    pub expires_at: u64,
    pub state: State,
    pub outcomes: Vec<WaveOutcome>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordedOutcome {
    kind: WaveOutcome,
    role: u8,
    receipt_digest: [u8; 32],
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    sender: WaveContext,
    recipient: WaveContext,
    state: State,
    #[serde(default)]
    outcomes: [Option<RecordedOutcome>; 2],
    /// The conversation this wave released, linked in the same checkpoint that
    /// creates (sender) or joins (recipient) it. Absent until release.
    #[serde(default)]
    conversation: Option<[u8; 32]>,
    /// Receipt digest of the Answer this device claimed while its proof is
    /// pending; present exactly in `State::Claimed`.
    #[serde(default)]
    claim: Option<[u8; 32]>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    community: String,
    member: [u8; 32],
    observed_at: u64,
    entries: Vec<Entry>,
}

/// The member digest is accounting's SHA-256 of the canonical CPSD pseudonym.
/// The trusted runtime supplies that identity; this is not a membership proof.
pub struct Waves {
    journal: Journal,
    expected: u64,
    base: Option<Vec<u8>>,
}

/// No candidate, context or checkpoint accessor can grant first-content release.
pub struct Candidate {
    waves: Waves,
    changed: usize,
}

impl Waves {
    pub fn load<B: Backend>(community: &str, member: [u8; 32], store: &Store<B>) -> Result<Self> {
        if !store.is_scope(community) || member == [0; 32] {
            return Err(Error::Scope);
        }
        let base = store
            .read(OWNER, KEY)
            .map_err(|_| Error::Storage)?
            .map(<[u8]>::to_vec);
        if base
            .as_ref()
            .is_some_and(|bytes| bytes.len() > MAX_JOURNAL_BYTES)
        {
            return Err(Error::Limit);
        }
        let journal = match &base {
            Some(bytes) => serde_json::from_slice(bytes).map_err(|_| Error::Encoding)?,
            None => Journal {
                version: 1,
                community: community.into(),
                member,
                observed_at: 0,
                entries: vec![],
            },
        };
        if journal.version != 1 || journal.community != community || journal.member != member {
            return Err(Error::Scope);
        }
        validate(&journal)?;
        Ok(Self {
            journal,
            expected: store.version().map_err(|_| Error::Storage)?,
            base,
        })
    }

    /// True only if the wave linked to `conversation` holds a settled Answer
    /// outcome with exactly `receipt_digest`, for this member and `peer`.
    pub fn answered(
        &self,
        conversation: &[u8; 32],
        peer: &[u8; 32],
        receipt_digest: &[u8; 32],
    ) -> bool {
        self.journal.entries.iter().any(|entry| {
            let own = if entry.sender.owner == self.journal.member {
                &entry.sender
            } else {
                &entry.recipient
            };
            entry.conversation.as_ref() == Some(conversation)
                && own.owner == self.journal.member
                && own.peer == *peer
                && entry.outcomes.iter().flatten().any(|outcome| {
                    outcome.kind == WaveOutcome::Answer && outcome.receipt_digest == *receipt_digest
                })
        })
    }
    /// True only if the wave linked to `conversation` holds this member's claimed
    /// (proof pending) Answer with exactly `receipt_digest`, for `peer`.
    pub fn claimed(
        &self,
        conversation: &[u8; 32],
        peer: &[u8; 32],
        receipt_digest: &[u8; 32],
    ) -> bool {
        self.journal.entries.iter().any(|entry| {
            entry.state == State::Claimed
                && entry.conversation.as_ref() == Some(conversation)
                && entry.recipient.owner == self.journal.member
                && entry.recipient.peer == *peer
                && entry.claim.as_ref() == Some(receipt_digest)
        })
    }

    pub fn reservations(&self) -> Vec<ReservationView> {
        self.journal
            .entries
            .iter()
            .map(|entry| ReservationView {
                nonce: entry.sender.nonce,
                opened_at: entry.sender.opened_at,
                expires_at: entry.sender.expires_at,
                state: entry.state,
                outcomes: entry
                    .outcomes
                    .iter()
                    .flatten()
                    .map(|outcome| outcome.kind)
                    .collect(),
            })
            .collect()
    }

    /// Exact public proof contexts retained across restart. They are requests,
    /// never verified capabilities; private account openings remain in Wallet.
    pub fn offer(&self, nonce: &[u8; 32]) -> Option<(&WaveContext, &WaveContext)> {
        self.journal
            .entries
            .iter()
            .find(|entry| &entry.sender.nonce == nonce)
            .map(|entry| (&entry.sender, &entry.recipient))
    }

    /// Persist independently selected exact contexts before requesting proofs.
    /// A retry must reload this offer, retaining its original nonce and deadlines.
    pub fn prepare_offer(
        self,
        sender: WaveContext,
        recipient: WaveContext,
        clock: &mut impl ckmg::Clock,
    ) -> Result<Candidate> {
        let mut waves = self;
        pair(&waves.journal, &sender, &recipient)?;
        let now = clock.now().map_err(|_| Error::Clock)?;
        active(&sender, now, waves.journal.observed_at)?;
        if waves.journal.entries.len() >= MAX_RESERVATIONS {
            return Err(Error::Limit);
        }
        for prior in &waves.journal.entries {
            if overlaps(prior, &sender, &recipient) {
                return Err(Error::Replay);
            }
        }
        let changed = waves.journal.entries.len();
        waves.journal.entries.push(Entry {
            sender,
            recipient,
            state: State::Prepared,
            outcomes: [None, None],
            conversation: None,
            claim: None,
        });
        waves.journal.observed_at = now;
        Ok(Candidate { waves, changed })
    }

    /// Consume both real extension proofs. Caller JSON or signed acceptances
    /// cannot construct either parameter; Wallet owns their verification.
    pub fn accept_reservations(
        self,
        sender: VerifiedWaveReservation,
        recipient: VerifiedWaveReservation,
        clock: &mut impl ckmg::Clock,
    ) -> Result<Candidate> {
        let mut waves = self;
        let s = sender.context();
        let r = recipient.context();
        pair(&waves.journal, s, r)?;
        let now = clock.now().map_err(|_| Error::Clock)?;
        active(s, now, waves.journal.observed_at)?;
        let changed = waves
            .journal
            .entries
            .iter()
            .position(|entry| entry.sender.nonce == s.nonce)
            .ok_or(Error::State)?;
        let entry = &mut waves.journal.entries[changed];
        if entry.sender != *s || entry.recipient != *r {
            return Err(Error::Transcript);
        }
        if entry.state != State::Prepared {
            return Err(Error::Replay);
        }
        entry.state = State::ReservationsAccepted;
        waves.journal.observed_at = now;
        Ok(Candidate { waves, changed })
    }

    /// The recipient claims its own Answer before the proof exists. The receipt
    /// digest comes from the sender's reservation receipt; nothing is settled.
    /// Only the recipient's own device, only once, only while the offer is live.
    pub fn claim_answer(
        self,
        nonce: &[u8; 32],
        receipt_digest: [u8; 32],
        clock: &mut impl ckmg::Clock,
    ) -> Result<Candidate> {
        let mut waves = self;
        let changed = waves
            .journal
            .entries
            .iter()
            .position(|entry| &entry.sender.nonce == nonce)
            .ok_or(Error::State)?;
        let member = waves.journal.member;
        let entry = &mut waves.journal.entries[changed];
        if entry.recipient.owner != member || receipt_digest == [0; 32] {
            return Err(Error::Scope);
        }
        if entry.state != State::ReservationsAccepted {
            return Err(Error::State);
        }
        let now = clock.now().map_err(|_| Error::Clock)?;
        active(&entry.sender, now, waves.journal.observed_at)?;
        entry.state = State::Claimed;
        entry.claim = Some(receipt_digest);
        waves.journal.observed_at = now;
        Ok(Candidate { waves, changed })
    }

    /// A claimed Answer whose proof failed or stayed uncertain returns to the
    /// accepted-reservations state. The conversation the member opened stays
    /// theirs; only the evidence claim is withdrawn so it can be reconciled.
    pub fn revert_claim(self, nonce: &[u8; 32], clock: &mut impl ckmg::Clock) -> Result<Candidate> {
        let mut waves = self;
        let changed = waves
            .journal
            .entries
            .iter()
            .position(|entry| &entry.sender.nonce == nonce)
            .ok_or(Error::State)?;
        let entry = &mut waves.journal.entries[changed];
        if entry.state != State::Claimed {
            return Err(Error::State);
        }
        let now = clock.now().map_err(|_| Error::Clock)?;
        if now < waves.journal.observed_at {
            return Err(Error::Clock);
        }
        entry.state = State::ReservationsAccepted;
        entry.claim = None;
        waves.journal.observed_at = now;
        Ok(Candidate { waves, changed })
    }

    /// The sender records the recipient's settled Answer after verifying its
    /// proof. Only for a wave this member sent, already released into a linked
    /// conversation, and only the recipient's exact transcript.
    pub fn record_peer_answer(
        self,
        proof: VerifiedWaveOutcome,
        clock: &mut impl ckmg::Clock,
    ) -> Result<Candidate> {
        let mut waves = self;
        let context = proof.context();
        let changed = waves
            .journal
            .entries
            .iter()
            .position(|entry| entry.sender.nonce == context.nonce)
            .ok_or(Error::State)?;
        let member = waves.journal.member;
        let entry = &mut waves.journal.entries[changed];
        if entry.sender.owner != member || context.role != 1 || *context != entry.recipient {
            return Err(Error::Transcript);
        }
        if proof.outcome() != WaveOutcome::Answer
            || entry.state != State::ReservationsAccepted
            || entry.conversation.is_none()
            || entry.outcomes.iter().any(Option::is_some)
        {
            return Err(Error::State);
        }
        let outcome = RecordedOutcome {
            kind: WaveOutcome::Answer,
            role: 1,
            receipt_digest: *proof.receipt_digest(),
        };
        validate_outcome(&outcome)?;
        let now = clock.now().map_err(|_| Error::Clock)?;
        outcome_time(&entry.sender, &outcome, now, waves.journal.observed_at)?;
        entry.outcomes[1] = Some(outcome);
        entry.state = State::OutcomeRecorded;
        waves.journal.observed_at = now;
        Ok(Candidate { waves, changed })
    }

    /// Consume the actual Wallet proof of a settled outcome for the retained
    /// transcript. This records evidence only; no Contacts or MLS output exists.
    /// Answer requires this member's settled slot, including its original receipt
    /// and sender acknowledgement verified by Wallet. Close is recipient-only;
    /// Silence is only the sender's fixed-deadline refund, never a recipient act.
    pub fn record_outcome(
        self,
        proof: VerifiedWaveOutcome,
        clock: &mut impl ckmg::Clock,
    ) -> Result<Candidate> {
        let mut waves = self;
        let context = proof.context();
        let changed = waves
            .journal
            .entries
            .iter()
            .position(|entry| entry.sender.nonce == context.nonce)
            .ok_or(Error::State)?;
        let entry = &mut waves.journal.entries[changed];
        let expected = match context.role {
            0 => &entry.sender,
            1 => &entry.recipient,
            _ => return Err(Error::Transcript),
        };
        if context != expected {
            return Err(Error::Transcript);
        }
        if entry.outcomes[usize::from(context.role)].is_some() {
            return Err(Error::Replay);
        }
        if entry
            .outcomes
            .iter()
            .flatten()
            .any(|prior| prior.kind == WaveOutcome::Answer)
        {
            return Err(Error::State);
        }
        if proof.outcome() == WaveOutcome::Answer
            && (!matches!(entry.state, State::ReservationsAccepted | State::Claimed)
                || context.owner != waves.journal.member)
        {
            return Err(Error::State);
        }
        if entry.state == State::Claimed {
            // A claimed Answer can only be settled by exactly the claimed Answer.
            if proof.outcome() != WaveOutcome::Answer {
                return Err(Error::State);
            }
            if entry.claim != Some(*proof.receipt_digest()) {
                return Err(Error::Transcript);
            }
            entry.claim = None;
        }
        let outcome = RecordedOutcome {
            kind: proof.outcome(),
            role: context.role,
            receipt_digest: *proof.receipt_digest(),
        };
        validate_outcome(&outcome)?;
        let now = clock.now().map_err(|_| Error::Clock)?;
        outcome_time(&entry.sender, &outcome, now, waves.journal.observed_at)?;
        entry.outcomes[usize::from(context.role)] = Some(outcome);
        entry.state = State::OutcomeRecorded;
        waves.journal.observed_at = now;
        Ok(Candidate { waves, changed })
    }
}

impl Candidate {
    /// The same answer as [`Waves::answered`], read from this uncommitted
    /// candidate, so a release can be authorized by the evidence it commits.
    pub fn answered(
        &self,
        conversation: &[u8; 32],
        peer: &[u8; 32],
        receipt_digest: &[u8; 32],
    ) -> bool {
        self.waves.answered(conversation, peer, receipt_digest)
    }

    /// The same answer as [`Waves::claimed`], read from this candidate.
    pub fn claimed(
        &self,
        conversation: &[u8; 32],
        peer: &[u8; 32],
        receipt_digest: &[u8; 32],
    ) -> bool {
        self.waves.claimed(conversation, peer, receipt_digest)
    }

    /// True only if the wave this candidate changed is linked to `conversation`
    /// for exactly this member and `peer`, and holds the evidence that permits
    /// establishing it: the sender's accepted reservations, or the recipient's
    /// own settled Answer. Nothing else permits first content to be released.
    pub fn releases(&self, conversation: &[u8; 32], peer: &[u8; 32]) -> bool {
        let journal = &self.waves.journal;
        let entry = &journal.entries[self.changed];
        let (own, role) = if entry.sender.owner == journal.member {
            (&entry.sender, 0)
        } else {
            (&entry.recipient, 1)
        };
        entry.conversation.as_ref() == Some(conversation)
            && own.owner == journal.member
            && own.peer == *peer
            && match role {
                0 => entry.state == State::ReservationsAccepted,
                _ => {
                    entry.state == State::Claimed
                        || entry.outcomes[1]
                            .as_ref()
                            .is_some_and(|outcome| outcome.kind == WaveOutcome::Answer)
                }
            }
    }

    /// Link the released conversation to this wave. Only after the reservations
    /// were accepted; a wave links one conversation and a conversation one wave.
    pub fn link_conversation(mut self, conversation: [u8; 32]) -> Result<Candidate> {
        if conversation == [0; 32] {
            return Err(Error::Scope);
        }
        if self
            .waves
            .journal
            .entries
            .iter()
            .any(|entry| entry.conversation == Some(conversation))
        {
            return Err(Error::Replay);
        }
        let entry = &mut self.waves.journal.entries[self.changed];
        if entry.state == State::Prepared || entry.conversation.is_some() {
            return Err(Error::State);
        }
        entry.conversation = Some(conversation);
        Ok(self)
    }

    /// Atomically checkpoint evidence progress; no message output exists.
    /// Unknown writes must reopen the same Store, not regenerate an offer.
    pub async fn commit<B: Backend>(
        self,
        store: &mut Store<B>,
        operation: [u8; 32],
        clock: &mut impl ckmg::Clock,
    ) -> Result<Waves> {
        let staged = self.stage(store, clock)?;
        let version = store
            .commit(staged.expected, operation, &[staged.change()], &[])
            .await
            .map_err(|_| Error::Storage)?;
        Ok(staged.finish(version))
    }

    /// Run every check `commit` runs and serialize the journal, without writing.
    /// The caller commits `Staged::change` together with companion owners'
    /// changes in ONE Store transaction at `Staged::expected`, then calls
    /// `Staged::finish` with the version that transaction returned.
    pub fn stage<B: Backend>(
        self,
        store: &Store<B>,
        clock: &mut impl ckmg::Clock,
    ) -> Result<Staged> {
        let mut waves = self.waves;
        if !store.is_scope(&waves.journal.community) {
            return Err(Error::Scope);
        }
        if store.read(OWNER, KEY).map_err(|_| Error::Storage)? != waves.base.as_deref() {
            return Err(Error::Conflict);
        }
        let now = clock.now().map_err(|_| Error::Clock)?;
        let entry = &waves.journal.entries[self.changed];
        if entry.state == State::OutcomeRecorded {
            for outcome in entry.outcomes.iter().flatten() {
                outcome_time(&entry.sender, outcome, now, waves.journal.observed_at)?;
            }
        } else if entry.state == State::Claimed || entry.claim.is_some() {
            // Claiming checked the live offer; staging only keeps the clock monotone.
            if now < waves.journal.observed_at {
                return Err(Error::Clock);
            }
        } else {
            active(&entry.sender, now, waves.journal.observed_at)?;
        }
        waves.journal.observed_at = now;
        let bytes = serde_json::to_vec(&waves.journal).map_err(|_| Error::Encoding)?;
        if bytes.len() > MAX_JOURNAL_BYTES {
            return Err(Error::Limit);
        }
        let expected = waves.expected;
        Ok(Staged {
            waves,
            bytes,
            expected,
        })
    }
}

/// A fully checked journal change that has not been written. Dropping it
/// publishes nothing.
pub struct Staged {
    waves: Waves,
    bytes: Vec<u8>,
    expected: u64,
}

impl Staged {
    /// The Store version the shared transaction must be fenced at.
    pub fn expected(&self) -> u64 {
        self.expected
    }
    /// This owner's change for the shared transaction.
    pub fn change(&self) -> Change<'_> {
        Change::Put {
            owner: OWNER,
            key: KEY,
            value: &self.bytes,
        }
    }
    /// Adopt the version returned by the shared transaction that included `change`.
    pub fn finish(self, version: u64) -> Waves {
        let mut waves = self.waves;
        waves.expected = version;
        waves.base = Some(self.bytes);
        waves
    }
}

fn active(context: &WaveContext, now: u64, observed_at: u64) -> Result<()> {
    if now < observed_at {
        return Err(Error::Clock);
    }
    if now < context.opened_at || now >= context.expires_at {
        return Err(Error::Expired);
    }
    Ok(())
}

fn pair(journal: &Journal, sender: &WaveContext, recipient: &WaveContext) -> Result<()> {
    let community: [u8; 32] = Sha256::digest(journal.community.as_bytes()).into();
    if sender.community != community
        || recipient.community != community
        || (journal.member != sender.owner && journal.member != recipient.owner)
    {
        return Err(Error::Scope);
    }
    if sender.role != 0
        || recipient.role != 1
        || sender.owner == sender.peer
        || sender.owner != recipient.peer
        || recipient.owner != sender.peer
        || sender.owner_authority != recipient.peer_authority
        || sender.peer_authority != recipient.owner_authority
        || sender.nonce != recipient.nonce
        || sender.group != recipient.group
        || sender.contact_policy != recipient.contact_policy
        || sender.history != recipient.history
        || sender.opened_at != recipient.opened_at
        || sender.expires_at != recipient.expires_at
        || sender.nonce == [0; 32]
        || sender.challenge == [0; 32]
        || recipient.challenge == [0; 32]
        || sender.opened_at == 0
        || sender.expires_at <= sender.opened_at
    {
        return Err(Error::Transcript);
    }
    Ok(())
}

fn overlaps(prior: &Entry, sender: &WaveContext, recipient: &WaveContext) -> bool {
    prior.sender.nonce == sender.nonce
        || [sender.challenge, recipient.challenge]
            .iter()
            .any(|challenge| {
                *challenge == prior.sender.challenge || *challenge == prior.recipient.challenge
            })
}

fn validate(journal: &Journal) -> Result<()> {
    if journal.entries.len() > MAX_RESERVATIONS {
        return Err(Error::Limit);
    }
    for (index, entry) in journal.entries.iter().enumerate() {
        pair(journal, &entry.sender, &entry.recipient)?;
        if journal.observed_at < entry.sender.opened_at {
            return Err(Error::Encoding);
        }
        if (entry.state == State::Claimed) != entry.claim.is_some()
            || (entry.state == State::Claimed
                && (entry.recipient.owner != journal.member || entry.claim == Some([0; 32])))
        {
            return Err(Error::Encoding);
        }
        let outcomes: Vec<_> = entry.outcomes.iter().flatten().collect();
        if outcomes.is_empty() == (entry.state == State::OutcomeRecorded)
            || (outcomes.len() > 1 && outcomes.iter().any(|o| o.kind == WaveOutcome::Answer))
        {
            return Err(Error::Encoding);
        }
        for (role, outcome) in entry.outcomes.iter().enumerate() {
            if let Some(outcome) = outcome {
                validate_outcome(outcome)?;
                if usize::from(outcome.role) != role {
                    return Err(Error::Transcript);
                }
                let owner = if role == 0 {
                    entry.sender.owner
                } else {
                    entry.recipient.owner
                };
                let peer_answer = role == 1
                    && entry.sender.owner == journal.member
                    && entry.conversation.is_some();
                if outcome.kind == WaveOutcome::Answer && owner != journal.member && !peer_answer {
                    return Err(Error::Scope);
                }
                outcome_time(
                    &entry.sender,
                    outcome,
                    journal.observed_at,
                    journal.observed_at,
                )?;
            }
        }
        if journal.entries[..index]
            .iter()
            .any(|prior| overlaps(prior, &entry.sender, &entry.recipient))
        {
            return Err(Error::Replay);
        }
    }
    Ok(())
}

fn validate_outcome(outcome: &RecordedOutcome) -> Result<()> {
    let valid = match outcome.kind {
        WaveOutcome::Answer => outcome.role <= 1 && outcome.receipt_digest != [0; 32],
        WaveOutcome::Close => outcome.role == 1 && outcome.receipt_digest != [0; 32],
        WaveOutcome::Silence => outcome.role == 0 && outcome.receipt_digest == [0; 32],
    };
    if valid {
        Ok(())
    } else {
        Err(Error::Transcript)
    }
}

fn outcome_time(
    context: &WaveContext,
    outcome: &RecordedOutcome,
    now: u64,
    floor: u64,
) -> Result<()> {
    if now < floor {
        return Err(Error::Clock);
    }
    if now < context.opened_at || (outcome.kind == WaveOutcome::Silence && now < context.expires_at)
    {
        return Err(Error::Expired);
    }
    // Wallet has verified the original accepted-at time. A delayed valid Answer
    // or Close can be recorded after expiry; it never renews the offer deadline.
    Ok(())
}
