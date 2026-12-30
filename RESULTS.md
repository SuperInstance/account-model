# RESULTS — account-model 0.2.0

Task: cue-02 (area crate-improve, P1). Working copy:
`.research-cache/outside-fixes/account-model-0.1.0/`, extracted from the
published 0.1.0 tarball and bumped to 0.2.0. Publication was **not** performed.

Evidence labels used in this document:

- **[proved]** — checked by executable assertions/doctests/tests run in this
  session.
- **[measured]** — captured directly from command output in this session.
- **[design]** — a rule or convention chosen and documented here; not
  externally mandated.
- **[inferred]** — follows from code or measurements without a direct test.
- **[unverified]** — not checked in this session.

## Environment [measured]

- `cargo 1.99.1 (5f94df478 2026-08-27)`
- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- `clippy 0.1.99 (58cf8f9c35 2026-10-13)`
- `rustfmt 1.10.0-stable (58cf8f9c35 2026-10-13)`
- Linux (Ubuntu 26.04.1 LTS, WSL2), edition 2021, zero dependencies, no
  `unsafe` (`#![forbid(unsafe_code)]`).

## Gates [measured]

All commands were run from `.research-cache/outside-fixes/account-model-0.1.0/`.

| command | result |
|---|---|
| `cargo test` | PASS — 3 unit + 12 integration + 25 doctests |
| `cargo test --release` | PASS — 3 unit + 12 integration + 25 doctests |
| `cargo test --doc` | PASS — 25 doctests |
| `cargo clippy --all-targets -- -D warnings` | PASS — no warnings |
| `cargo fmt --check` | PASS — no diff |
| `cargo run --example demo` | PASS — exit 0, outputs below |
| `cargo package --allow-dirty --no-verify` | PASS — `target/package/account-model-0.2.0.crate` |

The package archive sha256 is recorded in `outside-fixes/OFIX-STATUS.md`
(computed on the final archive that includes this file, so it is not repeated
here to avoid a self-referential digest).

## Source digests [measured]

`sha256sum` of the authored files at validation time:

| file | sha256 |
|---|---|
| `src/lib.rs` | `463f86e3522a9e27784187d2c9704a472ff6b0aec7f4043805f7147b4983f508` |
| `tests/account_model.rs` | `a5b32a11886a64055a8dde62f1bf108688f4f2f23c5f61d78d687e5e6fcb095a` |
| `examples/demo.rs` | `d6d99a3c3471ad3fe55490efa54d8b8396a64873255a84595c61cc97032cba4d` |
| `README.md` | `37e3ca1dbfeec31b77d39726bef0f4914665ae9295233b0db67b0af71221da6f` |
| `CHANGELOG.md` | `8e098057f89ba4015fe698a4eec84e381b51090c76ae3205ca3250fada4a1f2b` |
| `Cargo.toml` | `199d41cea880b55a35ca983af9e066d2edb36e398f2768f00bdf7b67a4249349` |
| `Cargo.lock` | `30f28b2b058b16cdba9dd14f36b19b638dcdc697acbb210b40bda1be81ea5792` |

`sha256` of `cargo run --example demo` stdout (before redirecting stderr
separately): `a1bdd7c2d452b0d123eee3c4ae401b4c120e73d6027f6606b95a41a280b73c14`
[measured].

## Golden values from `examples/demo.rs` [measured] [proved]

Fixed addresses: `alice = [0x11; 20]`,
(`1111111111111111111111111111111111111111`), `bob = [0x22; 20]`
(`2222222222222222222222222222222222222222`), `dave = [0x44; 20]`
(branch only). The example asserts the final values before printing.

| quantity | value |
|---|---|
| genesis supply (mint alice 1_000_000) | `1000000` |
| tx1 alice → bob, value 250_000, gas 21_000, nonce 0 | ok; alice `729000` nonce `1`, bob `250000` nonce `0` |
| tx2 contract creation from bob, value 10_000, gas 53_000, nonce 0 | ok; bob `187000` nonce `1`, created `10000` nonce `0` |
| created address `create_address([0x22; 20], 0)` | `a8b4454f925c560ae3bad88fd2c4697b3e450e28` |
| tx3 nonce replay (alice nonce 0) | rejected: `nonce mismatch: expected 1, got 0` |
| tx4 insufficient balance (value 1_000_000, gas 21_000, alice nonce 1) | rejected: `insufficient balance: have 729000, need 1021000` |
| branch mint `[0x44; 20]` `u64::MAX` | dave balance `18446744073709551615` |
| branch `total_supply()` | rejected: `arithmetic overflow` |
| branch transfer into dave at `u64::MAX` | rejected: `arithmetic overflow` |
| branch transfer value `u64::MAX` gas 1 | rejected: `arithmetic overflow` |
| branch mint dave 1 at `u64::MAX` | rejected: `arithmetic overflow` |
| rollback snapshot | accounts `3`, supply `926000`, `dave_present=false` |
| total gas burned (tx1 + tx2) | `74000` |
| conservation `1_000_000 − 74_000` | `926000` (equals final supply) |

Golden table after rollback:

| account | address | balance | nonce |
|---|---|---:|---:|
| alice | `1111111111111111111111111111111111111111` | 729000 | 1 |
| bob | `2222222222222222222222222222222222222222` | 187000 | 1 |
| created | `a8b4454f925c560ae3bad88fd2c4697b3e450e28` | 10000 | 0 |

Exact stdout:

```text
genesis: mint alice 1000000 -> supply 1000000
tx1 transfer alice->bob value=250000 gas=21000 nonce=0: ok gas_used=21000 created=none logs=1
tx2 create contract from bob value=10000 gas=53000 nonce=0: ok gas_used=53000 created=a8b4454f925c560ae3bad88fd2c4697b3e450e28 logs=1
     expected create_address(bob, 0) = a8b4454f925c560ae3bad88fd2c4697b3e450e28
tx3 nonce replay alice->bob value=1000 gas=21000 nonce=0: rejected: nonce mismatch: expected 1, got 0
tx4 insufficient balance alice->bob value=1000000 gas=21000 nonce=1: rejected: insufficient balance: have 729000, need 1021000
snapshot: accounts=3 supply=926000
tx5 branch mint dave u64::MAX -> dave balance=18446744073709551615
tx6 branch total_supply: rejected: arithmetic overflow
tx7 transfer alice->dave value=1000 gas=21000 nonce=1 (recipient at u64::MAX): rejected: arithmetic overflow
tx8 transfer alice->bob value=u64::MAX gas=1 (value+gas overflow): rejected: arithmetic overflow
tx9 branch mint dave 1 at u64::MAX: rejected: arithmetic overflow
rollback: accounts=3 supply=926000 dave_present=false

golden table (after rollback):
account  address                                         balance  nonce
alice    1111111111111111111111111111111111111111         729000      1
bob      2222222222222222222222222222222222222222         187000      1
created  a8b4454f925c560ae3bad88fd2c4697b3e450e28          10000      0

created_address=a8b4454f925c560ae3bad88fd2c4697b3e450e28
total_supply=926000
total_gas_burned=74000
conservation_genesis_minus_gas=926000
```

## What the tests establish [proved]

Unit tests (`src/lib.rs`, 3): transfer debits `value + gas_used` and increments
nonce; snapshot/rollback restores balance; `Error` `Display` strings.

Doctests (25): crate-level quick start; `Error` formatting and
`std::error::Error`; `Account` + `with_balance`/`with_code`/`with_storage_root`;
`StateTransition`; `ApplyResult`; `Log` shape; `TRANSFER_TOPIC`;
`create_address` determinism; `WorldState::new`; `get_account`;
`get_or_create`; `transfer` (transfer + nonce replay, contract creation);
`mint`; `burn`; `account_count`; `total_supply`; `snapshot`; `rollback`;
`StateSnapshot`.

Integration tests (`tests/account_model.rs`, 12):

| test | checks |
|---|---|
| `supply_is_conserved_except_for_burned_gas` | supply = genesis − gas over 3 transfers; sum of balances = supply |
| `nonce_replay_is_rejected_and_state_is_unchanged` | replay and future nonce rejected with `NonceMismatch`, state unchanged |
| `insufficient_funds_and_missing_account_are_rejected` | `AccountNotFound`; `value + gas` check; exact-balance success |
| `overflow_is_rejected_everywhere` | mint, `total_supply`, recipient credit, `value + gas`, nonce increment all return `Overflow` and leave state unchanged |
| `burn_and_mint_use_checked_arithmetic` | `AccountNotFound`, `InsufficientBalance { have, need }`, zero mint, exact burn |
| `self_transfer_costs_only_gas` | net debit = gas; nonce +1; one log to self |
| `contract_creation_derives_address_and_credits_it` | pinned address bytes, debit/credit, nonce, log, second creation address differs, existing destination updated |
| `rollback_restores_state_and_discards_new_accounts` | rollback restores balances/nonces and removes accounts created after snapshot; replay succeeds |
| `transfer_emits_expected_log` | `address`, 3 topics, zero padding, `TRANSFER_TOPIC`, value little-endian (8 bytes) |
| `create_address_is_deterministic_and_input_sensitive` | same inputs equal; different nonce/sender differ |
| `account_builders_and_partial_eq` | `with_storage_root`, `PartialEq`, identical runs give equal `ApplyResult` |
| `errors_display_and_implement_std_error` | all five `Display` strings; `Send + Sync + 'static` error bound |

## Design choices [design]

- **Gas model:** sender pays `value + gas_used` (checked); destination is
  credited `value`; `gas_used` is burned (not credited to any account).
  Supply decreases by exactly `gas_used` on each successful transfer.
- **Logs:** one transfer-shaped log per successful transition. `address` is
  the destination (recipient, or created contract address); `topics[0]` is
  `TRANSFER_TOPIC` (ASCII `Transfer`, zero-padded to 32 bytes); `topics[1]`
  and `topics[2]` are sender and destination left-padded to 32 bytes; `data`
  is `value` as 8 little-endian bytes.
- **Contract creation:** `to: None` derives the destination from
  `create_address(&from, st.nonce)` using the pre-increment nonce. The rule
  is three FNV-1a 64-bit digests (8 + 8 + 4 bytes) over domain tag `b"AMC"`,
  chunk index, creator address, and nonce little-endian. Destination is
  created if absent, updated if present; `created = Some(addr)`. Explicitly
  **not** Ethereum's `keccak256(rlp([sender, nonce]))`.
- **Error taxonomy:** `AccountNotFound`, `NonceMismatch { expected, got }`,
  `InsufficientBalance { have, need }`, `Overflow`,
  `InvalidTransaction` (reserved; not returned by built-in methods).
- **Breaking API changes (0.2.0):** `transfer`/`burn` return `Error` instead of
  `String`; `mint` returns `Result<(), Error>`; `total_supply` returns
  `Result<u64, Error>`; transfers charge gas and emit logs; `to: None`
  creates/updates the contract account and sets `created`.

## Limits and unverified items

- **[unverified]** `crates.io` publication, docs.rs build, and rendered
  README links; publication is left to the root session.
- **[unverified]** MSRV: only rustc 1.99.1 is installed here; no lower
  toolchain was tested. The code uses edition 2021, `let ... else`-free
  constructs, and format-string inline args (`{name}`), so it likely builds
  on recent stable toolchains, but this is not measured.
- **[unverified]** Downstream crates were not tested against 0.2.0; no
  downstream consumer was identified in this working copy.
- **[unverified]** No fuzzing, property testing, or exhaustive address-space
  testing was run. Overflow and log behaviour are pinned by targeted
  deterministic tests only.
- **[inferred]** `total_supply()` returns `Overflow` regardless of HashMap
  iteration order, because all balances are non-negative and the sum is
  order-independent; no test explicitly iterates insertion orders.
- **[design]** `create_address` is not collision resistant and
  `TRANSFER_TOPIC` is not a hash; neither is suitable for production use.
- **[design]** `Account::code_hash` / `storage_root` are stored verbatim; no
  code execution or storage semantics exist.

## Files in 0.2.0

- `src/lib.rs` — library, typed errors, checked arithmetic, gas, logs,
  contract creation, `create_address`, 25 doctests, 3 unit tests
- `tests/account_model.rs` — 12 integration tests with fixed addresses
- `examples/demo.rs` — deterministic proof-of-work scenario + golden table
- `README.md` — quick start, worked scenario, error table, models/limits
- `CHANGELOG.md` — Keep a Changelog entries for 0.2.0 and 0.1.0
- `RESULTS.md` — this file
- `Cargo.toml` — version 0.2.0, expanded metadata, zero dependencies
