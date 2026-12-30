//! Deterministic integration tests for `account-model` 0.2.0.
//! All addresses are fixed constants so runs are reproducible.

use account_model::{
    create_address, Account, ApplyResult, Error, StateTransition, WorldState, TRANSFER_TOPIC,
};

const ALICE: [u8; 20] = [0x11; 20];
const BOB: [u8; 20] = [0x22; 20];
const CAROL: [u8; 20] = [0x33; 20];

fn transfer(
    from: [u8; 20],
    to: [u8; 20],
    value: u64,
    nonce: u64,
    gas_used: u64,
) -> StateTransition {
    StateTransition {
        from,
        to: Some(to),
        value,
        nonce,
        gas_used,
    }
}

fn total_balances(state: &WorldState, addresses: &[[u8; 20]]) -> u64 {
    addresses
        .iter()
        .filter_map(|addr| state.get_account(addr))
        .map(|account| account.balance)
        .sum()
}

#[test]
fn supply_is_conserved_except_for_burned_gas() {
    let mut state = WorldState::new();
    state.mint(ALICE, 1_000_000).unwrap();
    let genesis_supply = state.total_supply().unwrap();

    let mut gas_burned = 0u64;
    let steps = [
        transfer(ALICE, BOB, 250_000, 0, 21_000),
        transfer(BOB, CAROL, 100_000, 0, 21_000),
        transfer(CAROL, ALICE, 40_000, 0, 21_000),
    ];
    for tx in &steps {
        let result = state.transfer(tx).unwrap();
        gas_burned += result.gas_used;
    }

    let supply = state.total_supply().unwrap();
    assert_eq!(supply, genesis_supply - gas_burned);
    assert_eq!(supply, 1_000_000 - 63_000);
    assert_eq!(total_balances(&state, &[ALICE, BOB, CAROL]), supply);
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 729_000 + 40_000);
    assert_eq!(
        state.get_account(&BOB).unwrap().balance,
        250_000 - 100_000 - 21_000
    );
    assert_eq!(
        state.get_account(&CAROL).unwrap().balance,
        100_000 - 40_000 - 21_000
    );
}

#[test]
fn nonce_replay_is_rejected_and_state_is_unchanged() {
    let mut state = WorldState::new();
    state.mint(ALICE, 1_000_000).unwrap();
    let tx = transfer(ALICE, BOB, 10_000, 0, 21_000);
    state.transfer(&tx).unwrap();

    let replay = state.transfer(&tx).unwrap_err();
    assert_eq!(
        replay,
        Error::NonceMismatch {
            expected: 1,
            got: 0
        }
    );
    assert_eq!(
        state.get_account(&ALICE).unwrap().balance,
        1_000_000 - 10_000 - 21_000
    );
    assert_eq!(state.get_account(&ALICE).unwrap().nonce, 1);
    assert_eq!(state.get_account(&BOB).unwrap().balance, 10_000);

    // A future nonce is also rejected.
    let future = transfer(ALICE, BOB, 1_000, 2, 21_000);
    assert_eq!(
        state.transfer(&future),
        Err(Error::NonceMismatch {
            expected: 1,
            got: 2
        })
    );
}

#[test]
fn insufficient_funds_and_missing_account_are_rejected() {
    let mut state = WorldState::new();
    let missing = transfer(ALICE, BOB, 1, 0, 0);
    assert_eq!(state.transfer(&missing), Err(Error::AccountNotFound));

    state.mint(ALICE, 30_000).unwrap();
    // value alone fits, but value + gas does not.
    let tx = transfer(ALICE, BOB, 10_000, 0, 21_000);
    assert_eq!(
        state.transfer(&tx),
        Err(Error::InsufficientBalance {
            have: 30_000,
            need: 31_000,
        })
    );
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 30_000);
    assert_eq!(state.get_account(&ALICE).unwrap().nonce, 0);
    assert!(state.get_account(&BOB).is_none());
    assert_eq!(state.account_count(), 1);

    // Exact balance (value + gas == balance) succeeds and leaves zero.
    let exact = transfer(ALICE, BOB, 10_000, 0, 20_000);
    state.transfer(&exact).unwrap();
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 0);
    assert_eq!(state.get_account(&BOB).unwrap().balance, 10_000);
}

#[test]
fn overflow_is_rejected_everywhere() {
    // Mint overflow.
    let mut state = WorldState::new();
    state.mint(ALICE, u64::MAX).unwrap();
    assert_eq!(state.mint(ALICE, 1), Err(Error::Overflow));
    assert_eq!(state.get_account(&ALICE).unwrap().balance, u64::MAX);
    assert_eq!(state.total_supply().unwrap(), u64::MAX);

    // total_supply overflow.
    state.mint(BOB, 1).unwrap();
    assert_eq!(state.total_supply(), Err(Error::Overflow));

    // Recipient credit overflow: sender is solvent, recipient is at u64::MAX.
    let mut state = WorldState::new();
    state.mint(ALICE, 1_000_000).unwrap();
    state.mint(BOB, u64::MAX).unwrap();
    let credit = transfer(ALICE, BOB, 1, 0, 0);
    assert_eq!(state.transfer(&credit), Err(Error::Overflow));
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 1_000_000);
    assert_eq!(state.get_account(&ALICE).unwrap().nonce, 0);
    assert_eq!(state.get_account(&BOB).unwrap().balance, u64::MAX);

    // value + gas_used overflow.
    let mut state = WorldState::new();
    state.mint(ALICE, u64::MAX).unwrap();
    let cost = transfer(ALICE, BOB, u64::MAX, 0, 1);
    assert_eq!(state.transfer(&cost), Err(Error::Overflow));
    assert_eq!(state.get_account(&ALICE).unwrap().balance, u64::MAX);
    assert_eq!(state.get_account(&ALICE).unwrap().nonce, 0);

    // Nonce increment overflow.
    let mut state = WorldState::new();
    state.get_or_create(ALICE).balance = 1_000;
    state.get_or_create(ALICE).nonce = u64::MAX;
    let last_nonce = transfer(ALICE, BOB, 1, u64::MAX, 0);
    assert_eq!(state.transfer(&last_nonce), Err(Error::Overflow));
    assert_eq!(state.get_account(&ALICE).unwrap().nonce, u64::MAX);
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 1_000);
    assert!(state.get_account(&BOB).is_none());
}

#[test]
fn burn_and_mint_use_checked_arithmetic() {
    let mut state = WorldState::new();
    assert_eq!(state.burn(&ALICE, 1), Err(Error::AccountNotFound));
    state.mint(ALICE, 100).unwrap();
    assert_eq!(state.mint(ALICE, 0), Ok(()));
    assert_eq!(
        state.burn(&ALICE, 101),
        Err(Error::InsufficientBalance {
            have: 100,
            need: 101
        })
    );
    assert_eq!(state.burn(&ALICE, 100), Ok(()));
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 0);
}

#[test]
fn self_transfer_costs_only_gas() {
    let mut state = WorldState::new();
    state.mint(ALICE, 100_000).unwrap();
    let tx = transfer(ALICE, ALICE, 40_000, 0, 21_000);
    let result = state.transfer(&tx).unwrap();

    let account = state.get_account(&ALICE).unwrap();
    assert_eq!(account.balance, 79_000);
    assert_eq!(account.nonce, 1);
    assert_eq!(state.account_count(), 1);
    assert_eq!(state.total_supply().unwrap(), 79_000);
    assert_eq!(result.logs.len(), 1);
    assert_eq!(result.logs[0].address, ALICE);
    assert_eq!(result.logs[0].topics[1], result.logs[0].topics[2]);
    assert_eq!(result.logs[0].data, 40_000u64.to_le_bytes().to_vec());
}

#[test]
fn contract_creation_derives_address_and_credits_it() {
    let mut state = WorldState::new();
    state.mint(BOB, 200_000).unwrap();
    let tx = StateTransition {
        from: BOB,
        to: None,
        value: 10_000,
        nonce: 0,
        gas_used: 53_000,
    };
    let result = state.transfer(&tx).unwrap();

    let expected = create_address(&BOB, 0);
    // Pinned bytes for create_address([0x22; 20], 0).
    assert_eq!(
        expected,
        [
            0xa8, 0xb4, 0x45, 0x4f, 0x92, 0x5c, 0x56, 0x0a, 0xe3, 0xba, 0xd8, 0x8f, 0xd2, 0xc4,
            0x69, 0x7b, 0x3e, 0x45, 0x0e, 0x28
        ]
    );
    assert_eq!(result.created, Some(expected));
    assert_eq!(result.gas_used, 53_000);
    assert_eq!(state.get_account(&BOB).unwrap().balance, 137_000);
    assert_eq!(state.get_account(&BOB).unwrap().nonce, 1);
    let created = state.get_account(&expected).unwrap();
    assert_eq!(created.address, expected);
    assert_eq!(created.balance, 10_000);
    assert_eq!(created.nonce, 0);
    assert_eq!(state.account_count(), 2);
    assert_eq!(state.total_supply().unwrap(), 147_000);

    // Log is associated with the created address and names it in topics[2].
    let log = &result.logs[0];
    assert_eq!(log.address, expected);
    assert_eq!(log.topics[0], TRANSFER_TOPIC);
    assert_eq!(&log.topics[1][12..], &BOB);
    assert_eq!(&log.topics[2][12..], &expected);
    assert_eq!(log.data, 10_000u64.to_le_bytes().to_vec());

    // Next creation from the same sender uses nonce 1 and yields a new address.
    let tx2 = StateTransition {
        from: BOB,
        to: None,
        value: 1_000,
        nonce: 1,
        gas_used: 53_000,
    };
    let result2 = state.transfer(&tx2).unwrap();
    let second = result2.created.unwrap();
    assert_ne!(second, expected);
    assert_eq!(second, create_address(&BOB, 1));
    assert_eq!(state.account_count(), 3);
    assert_eq!(state.get_account(&BOB).unwrap().balance, 83_000);
    assert_eq!(state.get_account(&BOB).unwrap().nonce, 2);
    assert_eq!(state.get_account(&second).unwrap().balance, 1_000);
    assert_eq!(state.total_supply().unwrap(), 94_000);

    // Creation updates an existing destination account instead of replacing it.
    let mut state = WorldState::new();
    let dest = create_address(&BOB, 0);
    state.mint(BOB, 100_000).unwrap();
    state.mint(dest, 7).unwrap();
    let tx = StateTransition {
        from: BOB,
        to: None,
        value: 500,
        nonce: 0,
        gas_used: 1_000,
    };
    let result = state.transfer(&tx).unwrap();
    assert_eq!(result.created, Some(dest));
    assert_eq!(state.get_account(&dest).unwrap().balance, 507);
    assert_eq!(state.account_count(), 2);
}

#[test]
fn rollback_restores_state_and_discards_new_accounts() {
    let mut state = WorldState::new();
    state.mint(ALICE, 1_000_000).unwrap();
    let tx = transfer(ALICE, BOB, 100_000, 0, 21_000);
    state.transfer(&tx).unwrap();
    let snapshot = state.snapshot();

    let tx2 = transfer(BOB, CAROL, 50_000, 0, 21_000);
    state.transfer(&tx2).unwrap();
    state.mint(CAROL, 1_000).unwrap();
    assert_eq!(state.account_count(), 3);
    assert_eq!(state.total_supply().unwrap(), 1_000_000 - 42_000 + 1_000);

    state.rollback(snapshot);
    assert_eq!(state.account_count(), 2);
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 879_000);
    assert_eq!(state.get_account(&BOB).unwrap().balance, 100_000);
    assert_eq!(state.get_account(&BOB).unwrap().nonce, 0);
    assert!(state.get_account(&CAROL).is_none());
    assert_eq!(state.total_supply().unwrap(), 979_000);

    // Replaying the rolled-back transfer succeeds again.
    state.transfer(&tx2).unwrap();
    assert_eq!(state.get_account(&CAROL).unwrap().balance, 50_000);
}

#[test]
fn transfer_emits_expected_log() {
    let mut state = WorldState::new();
    state.mint(ALICE, 100_000).unwrap();
    let tx = transfer(ALICE, BOB, 0x1234, 0, 21_000);
    let result = state.transfer(&tx).unwrap();

    assert_eq!(result.logs.len(), 1);
    let log = &result.logs[0];
    assert_eq!(log.address, BOB);
    assert_eq!(log.topics.len(), 3);
    assert_eq!(log.topics[0], TRANSFER_TOPIC);
    assert_eq!(&log.topics[0][..8], b"Transfer");
    assert!(log.topics[0][8..].iter().all(|&b| b == 0));
    assert!(log.topics[1][..12].iter().all(|&b| b == 0));
    assert_eq!(&log.topics[1][12..], &ALICE);
    assert!(log.topics[2][..12].iter().all(|&b| b == 0));
    assert_eq!(&log.topics[2][12..], &BOB);
    assert_eq!(log.data, 0x1234u64.to_le_bytes().to_vec());
    assert_eq!(log.data.len(), 8);
}

#[test]
fn create_address_is_deterministic_and_input_sensitive() {
    let bob0 = create_address(&BOB, 0);
    assert_eq!(bob0, create_address(&BOB, 0));
    assert_ne!(bob0, create_address(&BOB, 1));
    assert_ne!(bob0, create_address(&BOB, u64::MAX));
    assert_ne!(bob0, create_address(&ALICE, 0));
    assert_ne!(create_address(&ALICE, 0), create_address(&ALICE, 1));
}

#[test]
fn account_builders_and_partial_eq() {
    let account = Account::new(ALICE)
        .with_balance(42)
        .with_code([0xAA; 32])
        .with_storage_root([0xBB; 32]);
    assert_eq!(account.address, ALICE);
    assert_eq!(account.nonce, 0);
    assert_eq!(account.balance, 42);
    assert_eq!(account.code_hash, Some([0xAA; 32]));
    assert_eq!(account.storage_root, Some([0xBB; 32]));
    assert_eq!(account, account.clone());
    assert_ne!(account, Account::new(ALICE));

    // Identical runs produce equal ApplyResults (PartialEq, Eq on ApplyResult/Log).
    let run = || -> ApplyResult {
        let mut state = WorldState::new();
        state.mint(ALICE, 100_000).unwrap();
        state
            .transfer(&transfer(ALICE, BOB, 1_234, 0, 21_000))
            .unwrap()
    };
    assert_eq!(run(), run());
}

#[test]
fn errors_display_and_implement_std_error() {
    fn assert_error<E: std::error::Error + Send + Sync + 'static>(err: E) -> String {
        err.to_string()
    }
    assert_eq!(assert_error(Error::AccountNotFound), "account not found");
    assert_eq!(
        assert_error(Error::NonceMismatch {
            expected: 7,
            got: 3
        }),
        "nonce mismatch: expected 7, got 3"
    );
    assert_eq!(
        assert_error(Error::InsufficientBalance { have: 10, need: 12 }),
        "insufficient balance: have 10, need 12"
    );
    assert_eq!(assert_error(Error::Overflow), "arithmetic overflow");
    assert_eq!(
        assert_error(Error::InvalidTransaction),
        "invalid transaction"
    );
}
