//! Deterministic end-to-end demonstration of the `account-model` crate.
//!
//! Prints golden values for balances, nonces, gas, the created contract
//! address, and total supply. Run with `cargo run --example demo`.

use account_model::{create_address, ApplyResult, Error, StateTransition, WorldState};

const ALICE: [u8; 20] = [0x11; 20];
const BOB: [u8; 20] = [0x22; 20];
const DAVE: [u8; 20] = [0x44; 20];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn show(label: &str, result: Result<ApplyResult, Error>) -> Option<u64> {
    match result {
        Ok(applied) => {
            println!(
                "{label}: ok gas_used={} created={} logs={}",
                applied.gas_used,
                applied
                    .created
                    .map_or_else(|| "none".to_string(), |a| hex(&a)),
                applied.logs.len()
            );
            Some(applied.gas_used)
        }
        Err(err) => {
            println!("{label}: rejected: {err}");
            None
        }
    }
}

fn main() {
    let mut state = WorldState::new();
    let mut total_gas = 0u64;

    state.mint(ALICE, 1_000_000).unwrap();
    println!(
        "genesis: mint alice 1000000 -> supply {}",
        state.total_supply().unwrap()
    );

    let tx1 = StateTransition {
        from: ALICE,
        to: Some(BOB),
        value: 250_000,
        nonce: 0,
        gas_used: 21_000,
    };
    if let Some(gas) = show(
        "tx1 transfer alice->bob value=250000 gas=21000 nonce=0",
        state.transfer(&tx1),
    ) {
        total_gas += gas;
    }

    let created_addr = create_address(&BOB, 0);
    let tx2 = StateTransition {
        from: BOB,
        to: None,
        value: 10_000,
        nonce: 0,
        gas_used: 53_000,
    };
    if let Some(gas) = show(
        "tx2 create contract from bob value=10000 gas=53000 nonce=0",
        state.transfer(&tx2),
    ) {
        total_gas += gas;
    }
    println!(
        "     expected create_address(bob, 0) = {}",
        hex(&created_addr)
    );

    let replay = StateTransition {
        from: ALICE,
        to: Some(BOB),
        value: 1_000,
        nonce: 0,
        gas_used: 21_000,
    };
    show(
        "tx3 nonce replay alice->bob value=1000 gas=21000 nonce=0",
        state.transfer(&replay),
    );

    let too_much = StateTransition {
        from: ALICE,
        to: Some(BOB),
        value: 1_000_000,
        nonce: 1,
        gas_used: 21_000,
    };
    show(
        "tx4 insufficient balance alice->bob value=1000000 gas=21000 nonce=1",
        state.transfer(&too_much),
    );

    let snapshot = state.snapshot();
    println!(
        "snapshot: accounts={} supply={}",
        state.account_count(),
        state.total_supply().unwrap()
    );

    state.mint(DAVE, u64::MAX).unwrap();
    println!(
        "tx5 branch mint dave u64::MAX -> dave balance={}",
        state.get_account(&DAVE).unwrap().balance
    );
    match state.total_supply() {
        Ok(supply) => println!("tx6 branch total_supply={supply}"),
        Err(err) => println!("tx6 branch total_supply: rejected: {err}"),
    }

    let into_max = StateTransition {
        from: ALICE,
        to: Some(DAVE),
        value: 1_000,
        nonce: 1,
        gas_used: 21_000,
    };
    show(
        "tx7 transfer alice->dave value=1000 gas=21000 nonce=1 (recipient at u64::MAX)",
        state.transfer(&into_max),
    );

    let cost_overflow = StateTransition {
        from: ALICE,
        to: Some(BOB),
        value: u64::MAX,
        nonce: 1,
        gas_used: 1,
    };
    show(
        "tx8 transfer alice->bob value=u64::MAX gas=1 (value+gas overflow)",
        state.transfer(&cost_overflow),
    );

    match state.mint(DAVE, 1) {
        Ok(()) => println!("tx9 branch mint dave 1: ok (unexpected)"),
        Err(err) => println!("tx9 branch mint dave 1 at u64::MAX: rejected: {err}"),
    }

    state.rollback(snapshot);
    println!(
        "rollback: accounts={} supply={} dave_present={}",
        state.account_count(),
        state.total_supply().unwrap(),
        state.get_account(&DAVE).is_some()
    );

    println!();
    println!("golden table (after rollback):");
    println!(
        "{:<8} {:<42} {:>12} {:>6}",
        "account", "address", "balance", "nonce"
    );
    for (name, addr) in [("alice", ALICE), ("bob", BOB), ("created", created_addr)] {
        let account = state.get_account(&addr).unwrap();
        println!(
            "{name:<8} {:<42} {:>12} {:>6}",
            hex(&account.address),
            account.balance,
            account.nonce
        );
    }
    println!();
    println!("created_address={}", hex(&created_addr));
    println!("total_supply={}", state.total_supply().unwrap());
    println!("total_gas_burned={total_gas}");
    println!(
        "conservation_genesis_minus_gas={}",
        1_000_000u64 - total_gas
    );

    assert_eq!(total_gas, 74_000);
    assert_eq!(state.total_supply().unwrap(), 926_000);
    assert_eq!(state.get_account(&ALICE).unwrap().balance, 729_000);
    assert_eq!(state.get_account(&ALICE).unwrap().nonce, 1);
    assert_eq!(state.get_account(&BOB).unwrap().balance, 187_000);
    assert_eq!(state.get_account(&BOB).unwrap().nonce, 1);
    assert_eq!(state.get_account(&created_addr).unwrap().balance, 10_000);
    assert_eq!(state.account_count(), 3);
}
