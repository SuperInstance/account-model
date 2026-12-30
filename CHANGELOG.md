# Changelog

All notable changes to this crate are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the crate follows [Semantic Versioning](https://semver.org/).

## [0.2.1] - 2026-12-30

### Changed
- Metadata only: add `repository` (GitHub) and `homepage` (crates.io) links; no code changes.

## [0.2.0] - 2026-12-29

### Added

- Public `Error` enum (`AccountNotFound`, `NonceMismatch { expected, got }`,
  `InsufficientBalance { have, need }`, `Overflow`, `InvalidTransaction`) with
  hand-written `Display` and `std::error::Error`; zero dependencies.
- Gas charging: the sender pays `value + gas_used` (checked), the destination
  is credited `value`, and `gas_used` is burned. Documented on the crate root
  and `WorldState::transfer`.
- Transfer-shaped `Log` emission on every successful transition
  (`TRANSFER_TOPIC`, left-padded sender/destination topics, value as 8
  little-endian bytes); `ApplyResult.logs` now carries it.
- Contract creation (`to: None`): destination derived deterministically with
  `create_address(&from, nonce)` (illustrative FNV-1a rule, not Ethereum
  keccak), account created or updated, `created: Some(addr)`, value credited,
  log emitted.
- `Account::with_storage_root` builder helper.
- `PartialEq`/`Eq` on `Account`, `StateTransition`, `ApplyResult`, and `Log`.
- Crate-level and per-item rustdoc with 25 doctests.
- `README.md` (quick start, worked scenario, error table, models and limits),
  `examples/demo.rs` (deterministic proof-of-work scenario),
  `tests/account_model.rs` (12 integration tests), and `RESULTS.md`.
- Manifest metadata: expanded description, `documentation`, `readme`,
  `keywords`, `categories`.

### Changed — breaking (0.1.0 -> 0.2.0)

- `WorldState::transfer` and `WorldState::burn` now return
  `Result<_, Error>` instead of `Result<_, String>`.
- `WorldState::mint` now returns `Result<(), Error>` instead of `()`; overflow
  is reported instead of wrapping/panicking.
- `WorldState::total_supply` now returns `Result<u64, Error>` instead of `u64`;
  the sum is checked.
- `WorldState::transfer` charges `gas_used`: the sender is debited
  `value + gas_used` and must cover that total, so balances after a transfer
  are lower than in 0.1.0 and a sender that could cover `value` but not
  `value + gas_used` is rejected with `InsufficientBalance`.
- `WorldState::transfer` with `to: None` now creates/updates the derived
  contract account, credits `value`, emits a log, and sets
  `ApplyResult.created = Some(addr)` instead of only debiting the sender and
  incrementing the nonce.
- Successful transfers now return one log in `ApplyResult.logs` instead of
  always `vec![]`.
- `gas_used` in `ApplyResult` is now the gas actually charged.
- Errors from `transfer`/`burn` are no longer plain `String`; callers matching
  on error text must match on `Error` variants instead.

### Fixed

- Replaced unchecked arithmetic (`balance -= value`, `balance += value`,
  `nonce += 1`, `mint`'s `+=`, `total_supply`'s sum) with checked operations
  that return `Error::Overflow` instead of release wrap or debug panic.
- `gas_used` is no longer accepted and echoed without being charged.
- `to: None` contract creation no longer ignores the destination and `created`.
- `logs` is no longer always empty.

### Limits

- Balances, value, gas, and nonces are `u64`; there is no big-integer support.
- Illustrative account model only: no EVM, no code execution, no receipts, no
  signatures, no transaction encoding, no block/coinbase model.
- No real cryptography: `create_address` is an FNV-1a-based deterministic rule
  (not collision resistant, not keccak); `TRANSFER_TOPIC` is an ASCII tag.
- `Error::InvalidTransaction` is reserved for caller-side validation and is not
  returned by the built-in methods.
- Snapshots are full clones of the account map, not persistent data structures.

## [0.1.0] - initial published release

- Minimal account state: `Account`, `StateTransition`, `ApplyResult`, `Log`,
  `WorldState`, `StateSnapshot`; `transfer`, `mint`, `burn`, `total_supply`,
  `snapshot`/`rollback`; two unit tests.
