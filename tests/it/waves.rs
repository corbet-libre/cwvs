//! Actual encrypted Storage checkpoints. No manufactured accepted proof exists.
use cwlt::wave::WaveContext;
use cwst::{Change, Store, backend::Memory};
use cwvs::{Error, State, Waves};
use futures::executor::block_on;
use sha2::{Digest, Sha256};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

struct Time(u64);
impl ckmg::Clock for Time {
    fn now(&mut self) -> std::result::Result<u64, ckmg::Error> {
        Ok(self.0)
    }
}
fn contexts() -> (WaveContext, WaveContext) {
    let sender = WaveContext {
        community: Sha256::digest(b"alpha").into(),
        owner: [1; 32],
        peer: [2; 32],
        role: 0,
        nonce: [3; 32],
        group: [4; 32],
        contact_policy: [5; 32],
        history: [6; 32],
        challenge: [7; 32],
        opened_at: 100,
        expires_at: 200,
        owner_authority: [8; 32],
        peer_authority: [9; 32],
    };
    let mut recipient = sender.clone();
    recipient.role = 1;
    recipient.owner = sender.peer;
    recipient.peer = sender.owner;
    recipient.owner_authority = sender.peer_authority;
    recipient.peer_authority = sender.owner_authority;
    recipient.challenge = [10; 32];
    (sender, recipient)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn offers_checkpoint_exact_deadlines_without_releasing_content() {
    block_on(async {
        let backend = Memory::new();
        let prf = ckmg::passkey::PrfOutput::from_bytes(&[11; 32]).unwrap();
        let cipher = ckmg::passkey::store_cipher(&prf, "alpha").unwrap();
        let mut store = Store::create(backend.clone(), &cipher, "alpha")
            .await
            .unwrap();
        let (s, r) = contexts();
        let mut time = Time(110);
        let dropped = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap();
        drop(dropped);
        assert!(
            Waves::load("alpha", s.owner, &store)
                .unwrap()
                .reservations()
                .is_empty()
        );
        let competing = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap();
        let committed = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap()
            .commit(&mut store, [20; 32], &mut time)
            .await
            .unwrap();
        assert_eq!(committed.reservations()[0].state, State::Prepared);
        assert_eq!(committed.offer(&s.nonce), Some((&s, &r)));
        assert_eq!(committed.offer(&[99; 32]), None);
        assert!(store.load_pending().unwrap().is_empty());
        assert!(matches!(
            competing.commit(&mut store, [21; 32], &mut time).await,
            Err(Error::Conflict)
        ));
        drop(store);
        let store = Store::open(backend, &cipher, "alpha").await.unwrap();
        let restored = Waves::load("alpha", s.owner, &store).unwrap();
        assert_eq!(restored.offer(&s.nonce), Some((&s, &r)));
        assert_eq!(restored.reservations()[0].expires_at, 200);
        assert!(matches!(
            restored.prepare_offer(s.clone(), r.clone(), &mut time),
            Err(Error::Replay)
        ));
        let mut other_s = s.clone();
        let mut other_r = r.clone();
        other_s.nonce = [22; 32];
        other_r.nonce = [22; 32];
        assert!(matches!(
            Waves::load("alpha", s.owner, &store)
                .unwrap()
                .prepare_offer(other_s, other_r, &mut time),
            Err(Error::Replay)
        ));
        time.0 = 200;
        assert!(matches!(
            Waves::load("alpha", s.owner, &store)
                .unwrap()
                .prepare_offer(s.clone(), r, &mut time),
            Err(Error::Expired)
        ));
        // Expiry does not erase accepted obligations or allow another deadline.
        assert_eq!(
            Waves::load("alpha", s.owner, &store)
                .unwrap()
                .reservations()[0]
                .expires_at,
            200
        );
    });
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn counterpart_splicing_and_changed_deadlines_are_refused() {
    block_on(async {
        let prf = ckmg::passkey::PrfOutput::from_bytes(&[12; 32]).unwrap();
        let cipher = ckmg::passkey::store_cipher(&prf, "alpha").unwrap();
        let mut store = Store::create(Memory::new(), &cipher, "alpha")
            .await
            .unwrap();
        let (s, r) = contexts();
        let mut time = Time(110);
        for field in 0..13 {
            let mut wrong = r.clone();
            match field {
                0 => wrong.community = [33; 32],
                1 => wrong.owner = [33; 32],
                2 => wrong.peer = [33; 32],
                3 => wrong.role = 0,
                4 => wrong.nonce = [33; 32],
                5 => wrong.group = [33; 32],
                6 => wrong.contact_policy = [33; 32],
                7 => wrong.history = [33; 32],
                8 => wrong.opened_at = 101,
                9 => wrong.expires_at = 201,
                10 => wrong.owner_authority = [33; 32],
                11 => wrong.peer_authority = [33; 32],
                _ => wrong.challenge = [0; 32],
            }
            assert!(
                Waves::load("alpha", s.owner, &store)
                    .unwrap()
                    .prepare_offer(s.clone(), wrong, &mut time)
                    .is_err()
            );
        }
        assert!(matches!(
            Waves::load("beta", s.owner, &store),
            Err(Error::Scope)
        ));
        assert!(matches!(
            Waves::load("alpha", [0; 32], &store),
            Err(Error::Scope)
        ));
        assert!(matches!(
            Waves::load("alpha", [33; 32], &store)
                .unwrap()
                .prepare_offer(s.clone(), r.clone(), &mut time),
            Err(Error::Scope)
        ));
        let candidate = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap();
        time.0 = 200;
        assert!(matches!(
            candidate.commit(&mut store, [23; 32], &mut time).await,
            Err(Error::Expired)
        ));
        assert!(store.load_pending().unwrap().is_empty());
        time.0 = 110;
        let candidate = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s, r, &mut time)
            .unwrap();
        time.0 = 109;
        assert!(matches!(
            candidate.commit(&mut store, [24; 32], &mut time).await,
            Err(Error::Clock)
        ));
    });
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn malformed_owned_checkpoint_never_becomes_an_empty_journal() {
    block_on(async {
        let prf = ckmg::passkey::PrfOutput::from_bytes(&[13; 32]).unwrap();
        let cipher = ckmg::passkey::store_cipher(&prf, "alpha").unwrap();
        let mut store = Store::create(Memory::new(), &cipher, "alpha")
            .await
            .unwrap();
        store
            .commit(
                store.version().unwrap(),
                [25; 32],
                &[Change::Put {
                    owner: "cwvs",
                    key: b"reservations.v1",
                    value: b"incomplete",
                }],
                &[],
            )
            .await
            .unwrap();
        assert!(matches!(
            Waves::load("alpha", [1; 32], &store),
            Err(Error::Encoding)
        ));
        assert!(store.load_pending().unwrap().is_empty());
    });
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn staged_journal_shares_one_transaction_with_a_companion_owner() {
    block_on(async {
        let prf = ckmg::passkey::PrfOutput::from_bytes(&[12; 32]).unwrap();
        let cipher = ckmg::passkey::store_cipher(&prf, "alpha").unwrap();
        let mut store = Store::create(Memory::new(), &cipher, "alpha")
            .await
            .unwrap();
        let (s, r) = contexts();
        let mut time = Time(110);
        let staged = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap()
            .stage(&store, &mut time)
            .unwrap();
        // Staging writes nothing; a dropped Staged publishes nothing.
        assert!(
            Waves::load("alpha", s.owner, &store)
                .unwrap()
                .reservations()
                .is_empty()
        );
        let version = store
            .commit(
                staged.expected(),
                [30; 32],
                &[
                    staged.change(),
                    Change::Put {
                        owner: "companion",
                        key: b"k",
                        value: b"v",
                    },
                ],
                &[],
            )
            .await
            .unwrap();
        let waves = staged.finish(version);
        assert_eq!(waves.reservations()[0].state, State::Prepared);
        assert_eq!(store.read("companion", b"k").unwrap(), Some(&b"v"[..]));
        let reloaded = Waves::load("alpha", s.owner, &store).unwrap();
        assert_eq!(reloaded.offer(&s.nonce), Some((&s, &r)));
        // The returned handle is fenced at the new version.
        let next = waves
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .map(|_| ());
        assert_eq!(next, Err(Error::Replay));
    });
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn a_conversation_is_never_linked_before_the_reservations_are_accepted() {
    block_on(async {
        let prf = ckmg::passkey::PrfOutput::from_bytes(&[13; 32]).unwrap();
        let cipher = ckmg::passkey::store_cipher(&prf, "alpha").unwrap();
        let store = Store::create(Memory::new(), &cipher, "alpha")
            .await
            .unwrap();
        let (s, r) = contexts();
        let candidate = || {
            Waves::load("alpha", s.owner, &store)
                .unwrap()
                .prepare_offer(s.clone(), r.clone(), &mut Time(110))
                .unwrap()
        };
        assert_eq!(
            candidate().link_conversation([0; 32]).err(),
            Some(cwvs::Error::Scope)
        );
        assert_eq!(
            candidate().link_conversation([5; 32]).err(),
            Some(cwvs::Error::State)
        );
        let waves = Waves::load("alpha", s.owner, &store).unwrap();
        assert!(!waves.answered(&[5; 32], &r.owner, &[6; 32]));
    });
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn a_claimed_answer_needs_accepted_reservations_and_the_recipients_own_device() {
    block_on(async {
        let prf = ckmg::passkey::PrfOutput::from_bytes(&[14; 32]).unwrap();
        let cipher = ckmg::passkey::store_cipher(&prf, "alpha").unwrap();
        let mut store = Store::create(Memory::new(), &cipher, "alpha")
            .await
            .unwrap();
        let (s, r) = contexts();
        let mut time = Time(110);
        // The sender's device is not the recipient: nothing to claim.
        let sender = Waves::load("alpha", s.owner, &store)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap()
            .commit(&mut store, [30; 32], &mut time)
            .await
            .unwrap();
        assert_eq!(
            sender.claim_answer(&s.nonce, [6; 32], &mut time).err(),
            Some(Error::Scope)
        );
        let sender = Waves::load("alpha", s.owner, &store).unwrap();
        assert_eq!(
            sender.revert_claim(&s.nonce, &mut time).err(),
            Some(Error::State)
        );
        // The recipient's device (its own Store) cannot claim before the
        // reservations are accepted.
        let mut other = Store::create(Memory::new(), &cipher, "alpha")
            .await
            .unwrap();
        Waves::load("alpha", r.owner, &other)
            .unwrap()
            .prepare_offer(s.clone(), r.clone(), &mut time)
            .unwrap()
            .commit(&mut other, [31; 32], &mut time)
            .await
            .unwrap();
        let recipient = Waves::load("alpha", r.owner, &other).unwrap();
        assert_eq!(
            recipient.claim_answer(&s.nonce, [6; 32], &mut time).err(),
            Some(Error::State)
        );
        let recipient = Waves::load("alpha", r.owner, &other).unwrap();
        assert_eq!(
            recipient.claim_answer(&[99; 32], [6; 32], &mut time).err(),
            Some(Error::State)
        );
        let recipient = Waves::load("alpha", r.owner, &other).unwrap();
        assert!(!recipient.claimed(&[5; 32], &s.owner, &[6; 32]));
        let recipient = Waves::load("alpha", r.owner, &other).unwrap();
        assert_eq!(
            recipient.revert_claim(&s.nonce, &mut time).err(),
            Some(Error::State)
        );
    });
}
