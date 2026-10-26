//! P5: online-only Wave state machine + symmetric accounting.
//!
//! Pure logic for DESIGN-state-model-2026-10-26 §8 and the STATUS.md
//! 2026-10-26 rows (online-only Waves, symmetric reciprocity, one union
//! budget, Q6 newcomer dampening on both sides, Q7 observed-disconnect
//! lapse). No timers, no I/O, no proofs, no circuits, no wiring into cmsg:
//! a lapse happens only on an explicitly observed last-device fact, holds end
//! by predicate on read, and a pre-Open failure constructs no Wave at all.
//!
//! Contract-card check: no retry, timeout, cleanup job, TTL, offline queue,
//! late Answer, or re-Hello. Waiting is a derived reservation restriction
//! (a predicate over signed time), never a Wave awaiting an offline peer.
//!
//! Deliberately out of scope: Punish (a separate two-sided interaction fact),
//! the firewall rule engine (callers pass the verdict in), the standing fold
//! `S(m,t)` itself, and any zero-knowledge relation. If production ever needs
//! different enforced weights, that is circuit work for Claude/Opus review,
//! not a change to this module.

use std::collections::{BTreeMap, BTreeSet};

/// Account identity. Opaque here; production passes the member digest.
pub type MemberId = [u8; 32];
/// One live endpoint of a member. Callers map their device keys onto these.
pub type DeviceId = u64;
/// Distinct Wave nonce.
pub type WaveId = u64;
/// Terminal receipt digest. Duplicates collapse to one effect.
pub type Receipt = [u8; 32];
/// Community tick (15 s community seconds). Any monotone u64 works.
pub type Tick = u64;

/// `Open -> Claimed -> Answered / Closed / Lapsed`. A pre-Open failure is not
/// a state: it constructs no Wave. A Claim is never terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Claimed,
    Answered,
    Closed,
    Lapsed,
}

impl State {
    /// Open and Claimed Waves count against both ends' budgets.
    pub fn counts_against_budget(self) -> bool {
        matches!(self, State::Open | State::Claimed)
    }

    /// The single terminal outcome of this Wave, if it has one.
    pub fn terminal(self) -> Option<Terminal> {
        match self {
            State::Answered => Some(Terminal::Answered),
            State::Closed => Some(Terminal::Closed),
            State::Lapsed => Some(Terminal::Lapsed),
            State::Open | State::Claimed => None,
        }
    }
}

/// Exactly one terminal outcome per Wave, chosen by agreed order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    Answered,
    Closed,
    Lapsed,
}

/// Joint Open admission verdict, evaluated by the caller from signed facts:
/// both admitted/live, firewall passes, each side has free budget. One logical
/// receipt binds both account versions and both reservations; there is no
/// durable unilateral hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admission {
    pub both_live: bool,
    pub firewall_pass: bool,
    pub initiator_free: u64,
    pub responder_free: u64,
}

/// A failed pre-Open attempt: absent peer, failed handshake, no slot. It
/// yields no Wave and hence neither positive nor negative standing change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenRefusal {
    PeerOffline,
    Firewall,
    NoCapacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimError {
    NotRecipient,
    NotOpen,
}

/// Terminal event kinds. There is deliberately no Claim kind: a Claim is never
/// terminal, so arbitration cannot select one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalKind {
    Answer,
    Close,
    Lapse,
}

/// One candidate terminal event. `(tick, seq)` is the agreed canonical order;
/// the first valid terminal event wins. A proof completed locally but never
/// accepted is not a candidate at all: only acceptance carries a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalCandidate {
    pub kind: TerminalKind,
    pub tick: Tick,
    pub seq: u64,
    pub receipt: Receipt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyError {
    AlreadyTerminal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    Recorded,
    Duplicate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wave {
    id: WaveId,
    initiator: MemberId,
    responder: MemberId,
    state: State,
    terminal: Option<(Terminal, Receipt)>,
}

impl Wave {
    /// The joint live admission plus delivered Open. Any refusal leaves no
    /// Wave behind: there is no Wave merely because a sender began proving one.
    pub fn try_open(
        id: WaveId,
        initiator: MemberId,
        responder: MemberId,
        admission: &Admission,
    ) -> Result<Wave, OpenRefusal> {
        if !admission.both_live {
            return Err(OpenRefusal::PeerOffline);
        }
        if !admission.firewall_pass {
            return Err(OpenRefusal::Firewall);
        }
        if admission.initiator_free == 0 || admission.responder_free == 0 {
            return Err(OpenRefusal::NoCapacity);
        }
        Ok(Wave {
            id,
            initiator,
            responder,
            state: State::Open,
            terminal: None,
        })
    }

    pub fn id(&self) -> WaveId {
        self.id
    }

    pub fn initiator(&self) -> MemberId {
        self.initiator
    }

    pub fn responder(&self) -> MemberId {
        self.responder
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn terminal(&self) -> Option<(Terminal, Receipt)> {
        self.terminal
    }

    /// The recipient starts the Answer: the conversation may open at once
    /// while the proof runs, both reservations remain, and nothing settles.
    /// Only the responder, only from Open, may claim.
    pub fn claim(&mut self, by: &MemberId) -> Result<(), ClaimError> {
        if *by != self.responder {
            return Err(ClaimError::NotRecipient);
        }
        if self.state != State::Open {
            return Err(ClaimError::NotOpen);
        }
        self.state = State::Claimed;
        Ok(())
    }

    /// Canonical agreed order picks the first valid terminal event. Returns
    /// `None` when there is no terminal event yet: Open/Claimed continue.
    pub fn arbitrate(candidates: &[TerminalCandidate]) -> Option<(Terminal, Receipt)> {
        let mut ordered: Vec<&TerminalCandidate> = candidates.iter().collect();
        ordered.sort_by_key(|c| (c.tick, c.seq));
        ordered.first().map(|c| {
            let terminal = match c.kind {
                TerminalKind::Answer => Terminal::Answered,
                TerminalKind::Close => Terminal::Closed,
                TerminalKind::Lapse => Terminal::Lapsed,
            };
            (terminal, c.receipt)
        })
    }

    /// Record the arbitrated terminal outcome. Exactly one terminal outcome
    /// per Wave: a repeat of the identical receipt is a `Duplicate` (the
    /// caller must not count the effect twice); anything else after
    /// termination is refused. Terminal states never reopen: no re-Hello,
    /// no late Answer resurrecting a Closed/Lapsed Wave.
    pub fn apply_terminal(
        &mut self,
        terminal: Terminal,
        receipt: Receipt,
    ) -> Result<ApplyOutcome, ApplyError> {
        if let Some((settled, settled_receipt)) = self.terminal {
            if settled == terminal && settled_receipt == receipt {
                return Ok(ApplyOutcome::Duplicate);
            }
            return Err(ApplyError::AlreadyTerminal);
        }
        self.state = match terminal {
            Terminal::Answered => State::Answered,
            Terminal::Closed => State::Closed,
            Terminal::Lapsed => State::Lapsed,
        };
        self.terminal = Some((terminal, receipt));
        Ok(ApplyOutcome::Recorded)
    }
}

/// Standing-policy parameters. Weights and periods are parameters, never
/// researched ratings: communities tune them within platform bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// `+a`: credit each side receives for an Answered Wave.
    pub answer_credit: u64,
    /// `d`: debit each side receives for a Closed/Lapsed Wave, applied as −d.
    pub negative_debit: u64,
    /// Accounts younger than this count as newcomers. Same unit as ages.
    pub newcomer_period: u64,
    /// Newcomer dampening factor, applied to BOTH sides equally (Q6).
    pub dampen_num: u64,
    pub dampen_den: u64,
    /// `wait(standing_at_terminal)`: signed waiting period in ticks. An Answer
    /// carries no hold; a Closed/Lapsed Wave holds for this long.
    pub waiting_period: fn(i64) -> u64,
}

/// Answered: the same `+a` for both sides at the same logical instant. A pair
/// already rewarded counts zero for both (pair counted once for +). When
/// either account is younger than the newcomer period, BOTH sides are
/// dampened equally (Q6: the main brake on rings of fresh accounts). Negative
/// debits are never dampened: symmetry there is the full −d for both.
pub fn answer_effect(
    policy: &Policy,
    age_initiator: u64,
    age_responder: u64,
    pair_already_rewarded: bool,
) -> (i64, i64) {
    if pair_already_rewarded {
        return (0, 0);
    }
    let mut credit = policy.answer_credit as i64;
    if age_initiator < policy.newcomer_period || age_responder < policy.newcomer_period {
        credit = credit * policy.dampen_num as i64 / policy.dampen_den.max(1) as i64;
    }
    (credit, credit)
}

/// Closed or Lapsed: the same `−d` for both sides. Exactly one terminal event
/// gives both sides this debit; there is no later Answer.
pub fn negative_effect(policy: &Policy) -> (i64, i64) {
    let debit = policy.negative_debit as i64;
    (-debit, -debit)
}

/// Unordered pairs that already counted their one `+`. Suppression is always
/// for both sides, never only one: pair-based anti-farming cannot punish a
/// veteran for answering a farmed newcomer harder than the newcomer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PairLedger(BTreeSet<(MemberId, MemberId)>);

impl PairLedger {
    pub fn new() -> Self {
        Self(BTreeSet::new())
    }

    fn key(x: &MemberId, y: &MemberId) -> (MemberId, MemberId) {
        if x <= y { (*x, *y) } else { (*y, *x) }
    }

    /// Marks the pair rewarded. Returns false when the pair already counted
    /// its `+`: the caller then applies `(0, 0)` to both sides.
    pub fn mark_rewarded(&mut self, x: &MemberId, y: &MemberId) -> bool {
        self.0.insert(Self::key(x, y))
    }

    pub fn is_rewarded(&self, x: &MemberId, y: &MemberId) -> bool {
        self.0.contains(&Self::key(x, y))
    }
}

/// `RawCap(m) = 1 + floor(sqrt(2 * max(0, S)))`, floor 1. Integer square root:
/// no float, exact for the full u64 range.
pub fn raw_cap(standing: i64) -> u64 {
    let non_negative = standing.max(0) as u64;
    1 + non_negative.saturating_mul(2).isqrt()
}

/// The existing signed standing brake/cap policy applied to the raw cap. The
/// floor stays 1: a cap reduction prevents new Waves, it never forcibly
/// closes an existing one.
pub fn capped(raw: u64, brake: fn(u64) -> u64) -> u64 {
    brake(raw).max(1)
}

/// One terminal negative reservation whose signed waiting period has not
/// ended at `hold_end`. An Answer never creates one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hold {
    pub wave: WaveId,
    pub hold_end: Tick,
}

/// `hold_end = terminal_tick + wait(standing_at_terminal, pinned_policy)`.
/// Half-open `[start, end)`: at `hold_end` the hold stops counting without
/// any action. `None` for an Answer: zero hold.
pub fn hold_end(
    terminal: Terminal,
    terminal_tick: Tick,
    standing_at_terminal: i64,
    policy: &Policy,
) -> Option<Tick> {
    match terminal {
        Terminal::Answered => None,
        Terminal::Closed | Terminal::Lapsed => {
            Some(terminal_tick.saturating_add((policy.waiting_period)(standing_at_terminal)))
        }
    }
}

/// `UsedBudget(m, t) = |OpenSet(m)| + |HoldSet(m, t)|`: distinct Open or
/// Claimed Waves involving `m`, sent UNION received (one entry per Wave,
/// irrespective of direction or device), plus terminal negative reservations
/// whose waiting period has not ended at `t`.
pub fn used_budget(open_claimed: &BTreeSet<WaveId>, holds: &[Hold], now: Tick) -> u64 {
    let open = open_claimed.len() as u64;
    let held = holds.iter().filter(|h| now < h.hold_end).count() as u64;
    open.saturating_add(held)
}

/// `Free(m, t) = max(0, Cap(m, t) − UsedBudget(m, t))`.
pub fn free_budget(cap: u64, used: u64) -> u64 {
    cap.saturating_sub(used)
}

/// A member whose Wave budget is full is not shown in public at all while it
/// is full. Shown = online AND budget not full. Nobody gets a "not available"
/// error; full members simply are not listed until they free a slot.
pub fn visible_in_forum(online: bool, free: u64) -> bool {
    online && free > 0
}

/// Live devices per member, deduplicated to members for every count that
/// matters. Connect/disconnect observations come from the transport; only
/// sessions the forum observed live may later produce a disconnect fact, so a
/// restart never emits disconnects for sessions it lost itself (Q7).
#[derive(Clone, Debug, Default)]
pub struct Presence(BTreeMap<MemberId, BTreeSet<DeviceId>>);

impl Presence {
    pub fn connect(&mut self, member: &MemberId, device: DeviceId) {
        self.0.entry(*member).or_default().insert(device);
    }

    /// Notes one observed device disconnect. Returns true iff that disconnect
    /// removed the member's LAST live device: the observed
    /// last-device-disconnected fact that alone may lapse an Open Wave.
    /// One device disconnecting while another is live yields no fact.
    /// Unknown members or devices yield no fact either.
    pub fn disconnect(&mut self, member: &MemberId, device: DeviceId) -> bool {
        let Some(devices) = self.0.get_mut(member) else {
            return false;
        };
        if !devices.remove(&device) {
            return false;
        }
        if devices.is_empty() {
            self.0.remove(member);
            return true;
        }
        false
    }

    pub fn is_live(&self, member: &MemberId) -> bool {
        self.0
            .get(member)
            .is_some_and(|devices| !devices.is_empty())
    }
}
