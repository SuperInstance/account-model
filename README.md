# account-model

Illustrative account-based world state in Rust: balances, nonces, transfers,
gas, logs, contract creation, and snapshots — with checked `u64` arithmetic and
typed errors. Zero dependencies, no `unsafe`.

This crate is a small model of an Ethereum-style account state for teaching,
tests, and prototyping. It is **not** an EVM, uses no real cryptography, and
should not be used to custody real assets. See [Models and limits](#models-and-limits).

- Docs: <https://docs.rs/account-model>
- Version: 0.2.0 (breaking changes from 0.1.0 — see [CHANGELOG.md](CHANGELOG.md))

## Install

```toml
[dependencies]
account-model = "0.2"
```

## Quick start

```rust
use account_model::{StateTransition, WorldState};

let mut state = WorldState::new();
let alice = [0x11; 20];
let bob = [0x22; 20];

state.mint(alice, 1_000_000).unwrap();
let tx = StateTransition {
    from: alice,
    to: Some(bob),
    value: 250_000,
    nonce: 0,
    gas_used: 21_000,
};
let result = state.transfer(&tx).unwrap();

assert_eq!(result.gas_used, 21_000);
assert_eq!(result.logs.len(), 1);
assert_eq!(state.get_account(&alice).unwrap().balance, 729_000);
assert_eq!(state.get_account(&bob).unwrap().balance, 250_000);
assert_eq!(state.total_supply().unwrap(), 979_000);
```

### Gas, logs, and contract creation

- **Gas model:** the sender pays `value + gas_used` (checked); the recipient (or
  created contract) receives `value`; `gas_used` is burned — it is not credited
  to any account. A successful transfer therefore lowers `total_supply()` by
  exactly `gas_used`.
- **Logs:** every successful transfer emits exactly one transfer-shaped `Log`:
  - `address` = the destination (recipient, or created address)
  - `topics[0]` = `TRANSFER_TOPIC` (ASCII `Transfer`, zero-padded to 32 bytes)
  - `topics[1]` = sender address, left-padded to 32 bytes
  - `topics[2]` = destination address, left-padded to 32 bytes
  - `data` = `value` as 8 little-endian bytes
- **Contract creation (`to: None`):** the destination is
  `create_address(&from, nonce)` using the pre-increment nonce. That function
  is an illustrative FNV-1a-based mixing rule, **not** Ethereum's
  `keccak256(rlp([sender, nonce]))`. The destination account is created if
  absent or updated if present, credited `value`, `created` is
  `Some(destination)`, and a log is emitted with `address = destination`.
- **Atomicity:** every check runs before any write. A rejected transition
  leaves `WorldState` unchanged.

## Worked scenario

The deterministic scenario in [`examples/demo.rs`](examples/demo.rs)
(`cargo run --example demo`) uses fixed addresses `alice = [0x11; 20]`,
`bob = [0x22; 20]`.

| step | operation | outcome |
|---|---|---|
| genesis | `mint(alice, 1_000_000)` | supply 1_000_000 |
| tx1 | transfer alice → bob, value 250_000, gas 21_000, nonce 0 | alice 729_000 (nonce 1), bob 250_000 |
| tx2 | contract creation from bob, value 10_000, gas 53_000, nonce 0 | bob 187_000 (nonce 1), created `a8b4454f925c560ae3bad88fd2c4697b3e450e28` gets 10_000 |
| tx3 | replay tx1 (nonce 0) | rejected: `nonce mismatch: expected 1, got 0` |
| tx4 | alice sends value 1_000_000, gas 21_000, nonce 1 | rejected: `insufficient balance: have 729000, need 1021000` |
| branch | mint `[0x44; 20]` `u64::MAX`, then transfer into it, value+gas overflow, mint 1 | all overflow attempts rejected: `arithmetic overflow` |
| rollback | restore snapshot | branch changes discarded, 3 accounts |

Golden table after rollback:

| account | address | balance | nonce |
|---|---|---:|---:|
| alice | `1111111111111111111111111111111111111111` | 729000 | 1 |
| bob | `2222222222222222222222222222222222222222` | 187000 | 1 |
| created | `a8b4454f925c560ae3bad88fd2c4697b3e450e28` | 10000 | 0 |

Total supply: `926000` (= 1_000_000 − 74_000 gas burned). Exact output is
recorded in [`RESULTS.md`](RESULTS.md).

## Error table

`Error` implements `Debug`, `Clone`, `PartialEq`, `Eq`, `Display`, and
`std::error::Error`.

| variant | returned when | state after error |
|---|---|---|
| `AccountNotFound` | `transfer` sender missing; `burn` account missing | unchanged |
| `NonceMismatch { expected, got }` | `st.nonce != sender.nonce` | unchanged |
| `InsufficientBalance { have, need }` | sender balance `< value + gas_used`; `burn` amount `> balance` | unchanged |
| `Overflow` | any checked `u64` operation overflows: `value + gas_used`, sender debit, recipient credit, nonce increment, `mint`, `total_supply` | unchanged |
| `InvalidTransaction` | reserved for caller-side validation; no built-in method returns it | n/a |

## Models and limits

- **Balances, value, gas, and nonces are `u64`.** All arithmetic uses
  `checked_add` / `checked_sub`; overflow returns `Error::Overflow` in both
  debug and release builds (no silent wrapping, no debug panic).
- **Illustrative account model, not an EVM.** No bytecode, no execution, no
  receipts, no signature verification, no transaction encoding.
- **No real cryptography.** `create_address` is a simple FNV-1a-based
  deterministic rule (not collision resistant, not keccak) and
  `TRANSFER_TOPIC` is an ASCII tag, not a hashed event signature.
- **`code_hash` and `storage_root` are stored verbatim** and never interpreted;
  `Account::with_code` and `Account::with_storage_root` are builder helpers.
- **Snapshots are full clones** of the account map (`O(n)` memory); rollback
  replaces the whole map, discarding accounts created after the snapshot.
- **Gas is burned**, not paid to any coinbase; there is no block or miner model.
- **Contract creation** derives the address from `(from, nonce)` and creates or
  updates that account with the transferred value; no code is deployed.
- **`Error::InvalidTransaction`** exists for exhaustive matching by callers but
  is not produced by this crate's methods.

## Examples, tests, results

- [`examples/demo.rs`](examples/demo.rs) — deterministic end-to-end scenario and
  golden table: `cargo run --example demo`
- [`tests/account_model.rs`](tests/account_model.rs) — supply conservation,
  nonce replay, insufficient funds, overflow, self-transfer, contract creation,
  rollback, logs, address determinism, error formatting
- [`RESULTS.md`](RESULTS.md) — commands run, measured outputs, golden values,
  digests, and evidence labels
- Inline doctests: `cargo test --doc`

## License

MIT
