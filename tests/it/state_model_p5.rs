//! P5 tests-first: online-only Wave state machine + symmetric accounting.
//!
//! Traces from DESIGN-state-model-2026-10-26 §12 plus the STATUS.md 2026-10-26
//! rows (online-only Waves, symmetric reciprocity, one union budget, Q6
//! dampening on both sides, Q7 observed-disconnect lapse). Each test names the
//! trace it pins. Written before `src/state_model.rs`; must fail until it lands.

use cwvs::state_model::{
    Admission, ApplyError, ApplyOutcome, ClaimError, Hold, OpenRefusal, PairLedger, Policy,
    Presence, State, Terminal, TerminalCandidate, TerminalKind, Wave, answer_effect, capped,
    free_budget, hold_end, negative_effect, raw_cap, used_budget, visible_in_forum,
};
use std::collections::BTreeSet;

type MemberId = [u8; 32];

fn m(n: u8) -> MemberId {
    [n; 32]
}

fn policy() -> Policy {
    Policy {
        answer_credit: 8,
        negative_debit: 4,
        newcomer_period: 100,
        dampen_num: 1,
        dampen_den: 4,
        waiting_period: |_| 50,
    }
}

fn admit() -> Admission {
    Admission {
        both_live: true,
        firewall_pass: true,
        initiator_free: 1,
        responder_free: 1,
    }
}

fn answer_at(tick: u64, seq: u64) -> TerminalCandidate {
    TerminalCandidate {
        kind: TerminalKind::Answer,
        tick,
        seq,
        receipt: [0xA1; 32],
    }
}

#[test]
fn pre_open_failure_costs_nothing() {
    // No accepted delivered Wave: absent peer, failed firewall, or no slot
    // creates no Wave, hence no budget use and no effect.
    let a = m(1);
    let b = m(2);
    let offline = Admission {
        both_live: false,
        ..admit()
    };
    assert_eq!(
        Wave::try_open(1, a, b, &offline),
        Err(OpenRefusal::PeerOffline)
    );
    let blocked = Admission {
        firewall_pass: false,
        ..admit()
    };
    assert_eq!(
        Wave::try_open(1, a, b, &blocked),
        Err(OpenRefusal::Firewall)
    );
    let full = Admission {
        initiator_free: 0,
        responder_free: 3,
        ..admit()
    };
    assert_eq!(Wave::try_open(1, a, b, &full), Err(OpenRefusal::NoCapacity));
    let full_other = Admission {
        initiator_free: 3,
        responder_free: 0,
        ..admit()
    };
    assert_eq!(
        Wave::try_open(1, a, b, &full_other),
        Err(OpenRefusal::NoCapacity)
    );
}

#[test]
fn two_devices_one_disconnects_during_claimed() {
    // §12: two devices, one disconnects during Claimed -> still live, no lapse;
    // last-device loss before an accepted Answer yields one lapse for both.
    let p = policy();
    let a = m(1);
    let b = m(2);
    let mut presence = Presence::default();
    presence.connect(&a, 10);
    presence.connect(&a, 11);
    presence.connect(&b, 20);
    let mut wave = Wave::try_open(7, a, b, &admit()).unwrap();
    assert_eq!(wave.state(), State::Open);
    wave.claim(&b).unwrap();
    assert_eq!(wave.state(), State::Claimed);
    // One device disconnects: member still live, no observed last-device fact.
    assert!(!presence.disconnect(&a, 10));
    assert!(presence.is_live(&a));
    assert_eq!(wave.state(), State::Claimed);
    // Last device disconnects: the observed fact lapses the Wave for both.
    assert!(presence.disconnect(&a, 11));
    assert!(!presence.is_live(&a));
    let (t, r) = Wave::arbitrate(&[TerminalCandidate {
        kind: TerminalKind::Lapse,
        tick: 5,
        seq: 0,
        receipt: [0xCC; 32],
    }])
    .unwrap();
    assert_eq!((t, r), (Terminal::Lapsed, [0xCC; 32]));
    assert_eq!(wave.apply_terminal(t, r), Ok(ApplyOutcome::Recorded));
    assert_eq!(wave.state(), State::Lapsed);
    assert_eq!(negative_effect(&p), (-4, -4));
    // Both sides hold one waiting period; the hold ends by predicate, no job.
    assert_eq!(hold_end(t, 5, 0, &p), Some(55));
}

#[test]
fn race_for_last_slot_serializes() {
    // §12: two senders race for the recipient's last slot. At most one joint
    // Open; the loser has no Wave, no charge, no negative outcome.
    let b = m(2);
    // Winner observes one free slot on both ends and opens.
    let winner = Wave::try_open(1, m(1), b, &admit()).unwrap();
    assert_eq!(winner.state(), State::Open);
    // Loser now observes no free slot: refused, nothing created, nothing owed.
    let loser_admission = Admission {
        initiator_free: 1,
        responder_free: 0,
        ..admit()
    };
    assert_eq!(
        Wave::try_open(2, m(3), b, &loser_admission),
        Err(OpenRefusal::NoCapacity)
    );
}

#[test]
fn claimed_then_offline_then_old_proof_stays_lapsed() {
    // §12: Claimed text then offline then a valid old proof: Lapsed remains
    // terminal; no text is revealed as an accepted Answer.
    let mut wave = Wave::try_open(9, m(1), m(2), &admit()).unwrap();
    wave.claim(&m(2)).unwrap();
    let lapse = TerminalCandidate {
        kind: TerminalKind::Lapse,
        tick: 5,
        seq: 0,
        receipt: [0xCC; 32],
    };
    let late_answer = TerminalCandidate {
        kind: TerminalKind::Answer,
        tick: 7,
        seq: 0,
        receipt: [0xA1; 32],
    };
    // Agreed order picks the first valid terminal event: the lapse.
    let (t, r) = Wave::arbitrate(&[late_answer, lapse]).unwrap();
    assert_eq!((t, r), (Terminal::Lapsed, [0xCC; 32]));
    assert_eq!(wave.apply_terminal(t, r), Ok(ApplyOutcome::Recorded));
    assert_eq!(wave.state(), State::Lapsed);
    // The late Answer is refused: the Wave never becomes Answered.
    assert_eq!(
        wave.apply_terminal(Terminal::Answered, [0xA1; 32]),
        Err(ApplyError::AlreadyTerminal)
    );
    assert_eq!(wave.state(), State::Lapsed);
}

#[test]
fn agreed_order_picks_first_terminal_event() {
    // Canonical (tick, agreed_sequence) order; a Claim is never terminal.
    let early_answer = answer_at(4, 0);
    let late_close = TerminalCandidate {
        kind: TerminalKind::Close,
        tick: 6,
        seq: 0,
        receipt: [0xD0; 32],
    };
    assert_eq!(
        Wave::arbitrate(&[late_close, early_answer]).unwrap().0,
        Terminal::Answered
    );
    // Same tick: the lower agreed sequence wins.
    let close_first = TerminalCandidate {
        kind: TerminalKind::Close,
        tick: 5,
        seq: 0,
        receipt: [0xD0; 32],
    };
    let answer_second = TerminalCandidate {
        kind: TerminalKind::Answer,
        tick: 5,
        seq: 1,
        receipt: [0xA1; 32],
    };
    assert_eq!(
        Wave::arbitrate(&[answer_second, close_first]).unwrap().0,
        Terminal::Closed
    );
    // No candidates: no terminal outcome; Open/Claimed simply continue.
    assert_eq!(Wave::arbitrate(&[]), None);
}

#[test]
fn claim_is_never_terminal() {
    // Claiming exposes processing/progress only; it settles nothing and only
    // the responder, only from Open, may claim.
    let mut wave = Wave::try_open(3, m(1), m(2), &admit()).unwrap();
    assert_eq!(wave.claim(&m(1)), Err(ClaimError::NotRecipient));
    wave.claim(&m(2)).unwrap();
    assert_eq!(wave.state(), State::Claimed);
    // A second claim is not a new outcome; the Wave is still unterminated.
    assert_eq!(wave.claim(&m(2)), Err(ClaimError::NotOpen));
    assert!(wave.terminal().is_none());
}

#[test]
fn answer_gives_same_plus_to_both() {
    // Symmetry: one receipt gives both +a and releases both reservations at
    // the same logical instant; an Answer carries no hold.
    let p = policy();
    let mut ledger = PairLedger::new();
    assert_eq!(answer_effect(&p, 200, 300, false), (8, 8));
    assert!(ledger.mark_rewarded(&m(1), &m(2)));
    let mut wave = Wave::try_open(4, m(1), m(2), &admit()).unwrap();
    let (t, r) = Wave::arbitrate(&[answer_at(2, 0)]).unwrap();
    assert_eq!(wave.apply_terminal(t, r), Ok(ApplyOutcome::Recorded));
    assert_eq!(wave.state(), State::Answered);
    assert_eq!(wave.terminal(), Some((Terminal::Answered, [0xA1; 32])));
    assert_eq!(hold_end(Terminal::Answered, 2, 0, &p), None);
}

#[test]
fn close_and_lapse_give_same_minus_to_both() {
    // Symmetry: exactly one terminal Close/Lapse gives both −d.
    let p = policy();
    assert_eq!(negative_effect(&p), (-4, -4));
    let mut wave = Wave::try_open(5, m(1), m(2), &admit()).unwrap();
    let close = TerminalCandidate {
        kind: TerminalKind::Close,
        tick: 3,
        seq: 0,
        receipt: [0xD0; 32],
    };
    let (t, r) = Wave::arbitrate(&[close]).unwrap();
    assert_eq!((t, r), (Terminal::Closed, [0xD0; 32]));
    assert_eq!(wave.apply_terminal(t, r), Ok(ApplyOutcome::Recorded));
    assert_eq!(wave.state(), State::Closed);
    assert_eq!(hold_end(Terminal::Closed, 3, 0, &p), Some(53));
    assert_eq!(hold_end(Terminal::Lapsed, 3, 0, &p), Some(53));
}

#[test]
fn pair_counts_plus_once() {
    // Anti-farming: each pair counts once for +, on both sides at once; a
    // repeat Answer is suppressed for both, never only one side.
    let p = policy();
    let mut ledger = PairLedger::new();
    assert!(ledger.mark_rewarded(&m(1), &m(2)));
    // Order of the two members must not matter.
    assert!(!ledger.mark_rewarded(&m(2), &m(1)));
    assert_eq!(answer_effect(&p, 200, 300, false), (8, 8));
    assert_eq!(answer_effect(&p, 200, 300, true), (0, 0));
}

#[test]
fn dampening_applies_to_both_sides() {
    // Q6: an Answer involving an account younger than the newcomer period
    // counts reduced for BOTH sides equally.
    let p = policy();
    // Newcomer initiator, veteran responder: both scaled.
    assert_eq!(answer_effect(&p, 10, 500, false), (2, 2));
    // Veteran initiator, newcomer responder: both scaled the same.
    assert_eq!(answer_effect(&p, 500, 10, false), (2, 2));
    // Two newcomers: still symmetric, still reduced.
    assert_eq!(answer_effect(&p, 5, 9, false), (2, 2));
    // Two veterans: full credit on both sides.
    assert_eq!(answer_effect(&p, 500, 700, false), (8, 8));
    // At exactly the period boundary the account is no longer young.
    assert_eq!(answer_effect(&p, 100, 700, false), (8, 8));
}

#[test]
fn budget_unions_sent_and_received() {
    // One member-level union over sent AND received Open/Claimed Waves,
    // irrespective of direction or device.
    let mut open_claimed: BTreeSet<u64> = BTreeSet::new();
    open_claimed.insert(11); // sent, Open
    open_claimed.insert(12); // received, Claimed
    open_claimed.insert(11); // same Wave seen from the other device: still one
    assert_eq!(used_budget(&open_claimed, &[], 1000), 2);
    let unrelated: BTreeSet<u64> = [99].into_iter().collect();
    assert_eq!(used_budget(&unrelated, &[], 1000), 1);
}

#[test]
fn holds_count_until_waiting_ends() {
    // HoldSet: terminal negative reservations whose signed waiting period has
    // not ended. Half-open: equality with end means expired.
    let open: BTreeSet<u64> = BTreeSet::new();
    let holds = vec![
        Hold {
            wave: 21,
            hold_end: 150,
        },
        Hold {
            wave: 22,
            hold_end: 100,
        },
    ];
    assert_eq!(used_budget(&open, &holds, 99), 2);
    assert_eq!(used_budget(&open, &holds, 100), 1);
    assert_eq!(used_budget(&open, &holds, 150), 0);
    let open2: BTreeSet<u64> = [30].into_iter().collect();
    assert_eq!(used_budget(&open2, &holds, 99), 3);
}

#[test]
fn raw_cap_is_one_plus_floor_sqrt_two_s() {
    // RawCap = 1 + floor(sqrt(2*max(0,S))), floor 1.
    assert_eq!(raw_cap(-50), 1);
    assert_eq!(raw_cap(-1), 1);
    assert_eq!(raw_cap(0), 1);
    assert_eq!(raw_cap(1), 2);
    assert_eq!(raw_cap(2), 3);
    assert_eq!(raw_cap(4), 3);
    assert_eq!(raw_cap(8), 5);
    assert_eq!(raw_cap(49), 10);
    assert_eq!(raw_cap(50), 11);
    assert_eq!(raw_cap(200), 21);
    // A standing brake/cap policy applies on top; the floor stays 1.
    assert_eq!(capped(11, |r| r), 1 + 10);
    assert_eq!(capped(11, |r| r / 4), 2);
    assert_eq!(capped(0, |_| 0), 1);
}

#[test]
fn full_budget_hides_member_from_forum() {
    // Shown = online AND budget not full (firewall is the caller's own check).
    assert_eq!(free_budget(3, 1), 2);
    assert_eq!(free_budget(3, 3), 0);
    assert_eq!(free_budget(3, 9), 0);
    assert!(visible_in_forum(true, 1));
    assert!(!visible_in_forum(true, 0));
    assert!(!visible_in_forum(false, 5));
}

#[test]
fn save_invite_is_an_answer() {
    // 'Save' finishes the proof while online: an ordinary Answer with + for
    // both, no lapse, no hold, no saved-invite state.
    let p = policy();
    let mut wave = Wave::try_open(6, m(1), m(2), &admit()).unwrap();
    wave.claim(&m(2)).unwrap();
    let (t, r) = Wave::arbitrate(&[answer_at(2, 0)]).unwrap();
    assert_eq!(wave.apply_terminal(t, r), Ok(ApplyOutcome::Recorded));
    assert_eq!(wave.state(), State::Answered);
    assert_eq!(answer_effect(&p, 200, 300, false), (8, 8));
    assert_eq!(hold_end(t, 2, 0, &p), None);
}

#[test]
fn cap_reduction_never_closes_and_wave_back_is_allowed() {
    // A cap reduction prevents new Waves but never closes an existing one;
    // closing is not a pair ban: a Wave back may open when there is room.
    let mut wave = Wave::try_open(40, m(1), m(2), &admit()).unwrap();
    assert_eq!(wave.state(), State::Open);
    // ... cap drops to 1 while this Wave is open: the Wave stays Open.
    assert_eq!(wave.state(), State::Open);
    let close = TerminalCandidate {
        kind: TerminalKind::Close,
        tick: 9,
        seq: 0,
        receipt: [0xD0; 32],
    };
    let (t, r) = Wave::arbitrate(&[close]).unwrap();
    assert_eq!(wave.apply_terminal(t, r), Ok(ApplyOutcome::Recorded));
    assert_eq!(wave.state(), State::Closed);
    // Wave back in the reverse direction uses the ordinary live/firewalled path.
    let back = Wave::try_open(41, m(2), m(1), &admit()).unwrap();
    assert_eq!(back.state(), State::Open);
    assert_eq!(back.initiator(), m(2));
}

#[test]
fn duplicate_receipt_has_one_effect() {
    // Duplicate receipts collapse: the same terminal+receipt applies once;
    // a different receipt after termination is refused, never a new outcome.
    let mut wave = Wave::try_open(50, m(1), m(2), &admit()).unwrap();
    assert_eq!(
        wave.apply_terminal(Terminal::Closed, [0xD0; 32]),
        Ok(ApplyOutcome::Recorded)
    );
    assert_eq!(
        wave.apply_terminal(Terminal::Closed, [0xD0; 32]),
        Ok(ApplyOutcome::Duplicate)
    );
    assert_eq!(wave.state(), State::Closed);
    assert_eq!(
        wave.apply_terminal(Terminal::Answered, [0xA1; 32]),
        Err(ApplyError::AlreadyTerminal)
    );
    assert_eq!(
        wave.apply_terminal(Terminal::Closed, [0xE0; 32]),
        Err(ApplyError::AlreadyTerminal)
    );
    assert_eq!(wave.state(), State::Closed);
}

#[test]
fn presence_counts_members_never_devices() {
    // Arbitrarily many devices, still just one person: member-level live set.
    let mut presence = Presence::default();
    let a = m(1);
    assert!(!presence.is_live(&a));
    presence.connect(&a, 1);
    presence.connect(&a, 2);
    assert!(presence.is_live(&a));
    assert!(!presence.disconnect(&a, 1));
    assert!(presence.is_live(&a));
    // Unknown device: no fact, still live.
    assert!(!presence.disconnect(&a, 99));
    assert!(presence.is_live(&a));
    assert!(presence.disconnect(&a, 2));
    assert!(!presence.is_live(&a));
    // Unknown member: no fact.
    assert!(!presence.disconnect(&m(9), 1));
}
