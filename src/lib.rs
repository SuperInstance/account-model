//! Illustrative account-based world state: balances, nonces, transfers, gas,
//! logs, contract creation, and snapshots.
//!
//! This crate is a small, dependency-free model of an Ethereum-style account
//! state. It is meant for teaching, tests, and prototyping. It is **not** an
//! EVM: balances and gas are `u64`, there is no bytecode execution, no
//! signature verification, and no real cryptography. Contract addresses are
//! derived with a simple illustrative mixing function, not Ethereum's
//! keccak-based scheme.
//!
//! # What is modeled
//!
//! - [`Account`]: address, nonce, balance, optional code hash and storage root.
//! - [`StateTransition`]: an unsigned transaction (`from`, optional `to`,
//!   `value`, `nonce`, `gas_used`).
//! - [`WorldState`]: address to [`Account`] map with checked
//!   [`WorldState::transfer`], [`WorldState::mint`], [`WorldState::burn`], and
//!   snapshot/rollback.
//! - [`ApplyResult`] and [`Log`]: the outcome of a successful transition,
//!   including one transfer-shaped log.
//! - [`Error`]: typed errors for missing accounts, nonce mismatches,
//!   insufficient balance, and `u64` overflow.
//!
//! # Gas model
//!
//! A transaction's `gas_used` is charged to the sender as part of the debit:
//! the sender pays `value + gas_used` (checked), the recipient (or created
//! contract) is credited `value`, and `gas_used` is burned — it is not
//! credited to any account. A successful transfer therefore reduces
//! [`WorldState::total_supply`] by exactly `gas_used`.
//!
//! # Quick start
//!
//! ```
//! use account_model::{StateTransition, WorldState};
//!
//! let mut state = WorldState::new();
//! let alice = [0x11; 20];
//! let bob = [0x22; 20];
//!
//! state.mint(alice, 1_000_000).unwrap();
//! let tx = StateTransition {
//!     from: alice,
//!     to: Some(bob),
//!     value: 250_000,
//!     nonce: 0,
//!     gas_used: 21_000,
//! };
//! let result = state.transfer(&tx).unwrap();
//!
//! assert_eq!(result.gas_used, 21_000);
//! assert_eq!(result.logs.len(), 1);
//! assert_eq!(result.created, None);
//! assert_eq!(state.get_account(&alice).unwrap().balance, 729_000);
//! assert_eq!(state.get_account(&bob).unwrap().balance, 250_000);
//! assert_eq!(state.total_supply().unwrap(), 979_000);
//! ```
//!
//! # Limits
//!
//! - Balances, value, gas, and nonces are `u64`; all arithmetic is checked and
//!   overflow returns [`Error::Overflow`].
//! - There is no EVM, no code execution, no real cryptography, and no
//!   signature or transaction-encoding support.
//! - [`create_address`] is an illustrative deterministic rule, not
//!   `keccak256(rlp([sender, nonce]))`.
//! - Errors never mutate [`WorldState`]: every check runs before any write.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fmt;

/// FNV-1a 64-bit offset basis used by [`create_address`].
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime used by [`create_address`].
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Event tag placed in `Log::topics[0]` for transfer-shaped logs.
///
/// The tag is the ASCII bytes `Transfer`, left-aligned and zero-padded to 32
/// bytes. It is an illustrative substitute for a hashed event signature.
///
/// ```
/// use account_model::TRANSFER_TOPIC;
/// assert_eq!(&TRANSFER_TOPIC[..8], b"Transfer");
/// assert!(TRANSFER_TOPIC[8..].iter().all(|&b| b == 0));
/// ```
pub const TRANSFER_TOPIC: [u8; 32] = {
    let mut topic = [0u8; 32];
    let tag = *b"Transfer";
    let mut i = 0;
    while i < tag.len() {
        topic[i] = tag[i];
        i += 1;
    }
    topic
};

/// Errors returned by state transitions and balance operations.
///
/// ```
/// use account_model::Error;
///
/// assert_eq!(
///     Error::NonceMismatch { expected: 1, got: 0 }.to_string(),
///     "nonce mismatch: expected 1, got 0"
/// );
/// assert_eq!(
///     Error::InsufficientBalance { have: 5, need: 9 }.to_string(),
///     "insufficient balance: have 5, need 9"
/// );
/// let boxed: Box<dyn std::error::Error> = Box::new(Error::Overflow);
/// assert_eq!(boxed.to_string(), "arithmetic overflow");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The referenced account does not exist in the world state.
    AccountNotFound,
    /// The transaction nonce does not match the sender's current nonce.
    NonceMismatch {
        /// The sender's nonce in the world state.
        expected: u64,
        /// The nonce carried by the transaction.
        got: u64,
    },
    /// The sender cannot cover the debit.
    ///
    /// For transfers the debit is `value + gas_used`; for [`WorldState::burn`]
    /// it is `amount`.
    InsufficientBalance {
        /// The balance available to spend.
        have: u64,
        /// The amount required.
        need: u64,
    },
    /// Checked `u64` arithmetic overflowed (balance credit/debit, nonce
    /// increment, supply sum, or `value + gas_used`).
    Overflow,
    /// Structurally invalid transaction.
    ///
    /// Reserved for callers that validate transactions before handing them to
    /// [`WorldState::transfer`]; the built-in methods of this crate currently
    /// do not return this variant.
    InvalidTransaction,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::AccountNotFound => f.write_str("account not found"),
            Error::NonceMismatch { expected, got } => {
                write!(f, "nonce mismatch: expected {expected}, got {got}")
            }
            Error::InsufficientBalance { have, need } => {
                write!(f, "insufficient balance: have {have}, need {need}")
            }
            Error::Overflow => f.write_str("arithmetic overflow"),
            Error::InvalidTransaction => f.write_str("invalid transaction"),
        }
    }
}

impl std::error::Error for Error {}

/// An account in the world state.
///
/// ```
/// use account_model::Account;
///
/// let account = Account::new([0x11; 20])
///     .with_balance(1_000)
///     .with_code([0xAB; 32])
///     .with_storage_root([0xCD; 32]);
/// assert_eq!(account.nonce, 0);
/// assert_eq!(account.balance, 1_000);
/// assert_eq!(account.code_hash, Some([0xAB; 32]));
/// assert_eq!(account.storage_root, Some([0xCD; 32]));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// 20-byte account address.
    pub address: [u8; 20],
    /// Number of transactions successfully sent from this account.
    pub nonce: u64,
    /// Balance in the smallest unit modeled by this crate.
    pub balance: u64,
    /// Optional code hash; stored verbatim and never executed.
    pub code_hash: Option<[u8; 32]>,
    /// Optional storage root; stored verbatim and not interpreted.
    pub storage_root: Option<[u8; 32]>,
}

impl Account {
    /// Create an empty account: zero nonce, zero balance, no code hash, no
    /// storage root.
    ///
    /// ```
    /// use account_model::Account;
    /// let account = Account::new([0x11; 20]);
    /// assert_eq!(account.address, [0x11; 20]);
    /// assert_eq!(account.nonce, 0);
    /// assert_eq!(account.balance, 0);
    /// assert_eq!(account.code_hash, None);
    /// assert_eq!(account.storage_root, None);
    /// ```
    pub fn new(address: [u8; 20]) -> Self {
        Self {
            address,
            nonce: 0,
            balance: 0,
            code_hash: None,
            storage_root: None,
        }
    }

    /// Builder helper: set the account balance.
    ///
    /// ```
    /// use account_model::Account;
    /// assert_eq!(Account::new([0x11; 20]).with_balance(42).balance, 42);
    /// ```
    pub fn with_balance(mut self, balance: u64) -> Self {
        self.balance = balance;
        self
    }

    /// Builder helper: set the account code hash.
    ///
    /// ```
    /// use account_model::Account;
    /// let account = Account::new([0x11; 20]).with_code([0xAB; 32]);
    /// assert_eq!(account.code_hash, Some([0xAB; 32]));
    /// ```
    pub fn with_code(mut self, hash: [u8; 32]) -> Self {
        self.code_hash = Some(hash);
        self
    }

    /// Builder helper: set the account storage root.
    ///
    /// ```
    /// use account_model::Account;
    /// let account = Account::new([0x11; 20]).with_storage_root([0xCD; 32]);
    /// assert_eq!(account.storage_root, Some([0xCD; 32]));
    /// ```
    pub fn with_storage_root(mut self, root: [u8; 32]) -> Self {
        self.storage_root = Some(root);
        self
    }
}

/// A state transition (an unsigned transaction) to apply to a [`WorldState`].
///
/// `to: None` means contract creation; see [`WorldState::transfer`] for the
/// exact rules, gas charging, and logs.
///
/// ```
/// use account_model::{StateTransition, WorldState};
///
/// let mut state = WorldState::new();
/// let alice = [0x11; 20];
/// state.mint(alice, 100_000).unwrap();
/// let tx = StateTransition {
///     from: alice,
///     to: Some([0x22; 20]),
///     value: 1_000,
///     nonce: 0,
///     gas_used: 21_000,
/// };
/// let result = state.transfer(&tx).unwrap();
/// assert_eq!(result.gas_used, 21_000);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTransition {
    /// Sender address; the account must already exist.
    pub from: [u8; 20],
    /// Recipient address, or `None` for contract creation.
    pub to: Option<[u8; 20]>,
    /// Value transferred to the recipient or created contract.
    pub value: u64,
    /// Must equal the sender's current nonce.
    pub nonce: u64,
    /// Gas charged to the sender; burned, not credited to anyone.
    pub gas_used: u64,
}

/// Result of applying a state transition.
///
/// ```
/// use account_model::{StateTransition, WorldState};
///
/// let mut state = WorldState::new();
/// let alice = [0x11; 20];
/// state.mint(alice, 100_000).unwrap();
/// let tx = StateTransition {
///     from: alice,
///     to: None,
///     value: 500,
///     nonce: 0,
///     gas_used: 53_000,
/// };
/// let result = state.transfer(&tx).unwrap();
/// assert_eq!(result.gas_used, 53_000);
/// assert!(result.created.is_some());
/// assert_eq!(result.logs.len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyResult {
    /// Gas charged to the sender for this transition.
    pub gas_used: u64,
    /// Logs emitted by the transition; always exactly one transfer-shaped log.
    pub logs: Vec<Log>,
    /// Address of the created (or updated) contract when `to` was `None`,
    /// otherwise `None`.
    pub created: Option<[u8; 20]>,
}

/// An event log emitted by a successful state transition.
///
/// Transfer-shaped logs always carry:
///
/// - `address`: the destination — the recipient for `to: Some(..)`, or the
///   created address for `to: None`.
/// - `topics[0]`: [`TRANSFER_TOPIC`].
/// - `topics[1]`: the sender address, left-padded with zeros to 32 bytes.
/// - `topics[2]`: the destination address, left-padded with zeros to 32 bytes.
/// - `data`: the transferred `value` as 8 little-endian bytes.
///
/// ```
/// use account_model::{StateTransition, WorldState, TRANSFER_TOPIC};
///
/// let mut state = WorldState::new();
/// let alice = [0x11; 20];
/// let bob = [0x22; 20];
/// state.mint(alice, 100_000).unwrap();
/// let tx = StateTransition {
///     from: alice,
///     to: Some(bob),
///     value: 1234,
///     nonce: 0,
///     gas_used: 21_000,
/// };
/// let result = state.transfer(&tx).unwrap();
/// let log = &result.logs[0];
/// assert_eq!(log.address, bob);
/// assert_eq!(log.topics[0], TRANSFER_TOPIC);
/// assert_eq!(&log.topics[1][12..], &alice);
/// assert_eq!(&log.topics[2][12..], &bob);
/// assert_eq!(log.data, 1234u64.to_le_bytes().to_vec());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Log {
    /// Account the log is associated with (transfer destination or created
    /// contract address).
    pub address: [u8; 20],
    /// Indexed 32-byte topics.
    pub topics: Vec<[u8; 32]>,
    /// Unindexed payload bytes.
    pub data: Vec<u8>,
}

fn fnv1a64(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = seed;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Derive a deterministic 20-byte address for contract creation.
///
/// # Illustrative rule
///
/// The address is the concatenation of three FNV-1a 64-bit digests
/// (8 + 8 + 4 bytes), each seeded with [`FNV_OFFSET`] and fed the domain tag
/// `b"AMC"`, the chunk index, the creator address, and the creator's nonce in
/// little-endian order.
///
/// This is **not** Ethereum's `keccak256(rlp([sender, nonce]))`, offers no
/// collision resistance, and exists only so examples and tests are
/// deterministic.
///
/// ```
/// use account_model::create_address;
///
/// let creator = [0x22; 20];
/// assert_eq!(create_address(&creator, 0), create_address(&creator, 0));
/// assert_ne!(create_address(&creator, 0), create_address(&creator, 1));
/// assert_ne!(create_address(&creator, 0), create_address(&[0x23; 20], 0));
/// ```
pub fn create_address(from: &[u8; 20], nonce: u64) -> [u8; 20] {
    let nonce_bytes = nonce.to_le_bytes();
    let mut address = [0u8; 20];
    for (index, chunk) in address.chunks_mut(8).enumerate() {
        let mut hash = FNV_OFFSET;
        hash = fnv1a64(hash, &[b'A', b'M', b'C', index as u8]);
        hash = fnv1a64(hash, from);
        hash = fnv1a64(hash, &nonce_bytes);
        let digest = hash.to_le_bytes();
        chunk.copy_from_slice(&digest[..chunk.len()]);
    }
    address
}

fn pad_address(address: [u8; 20]) -> [u8; 32] {
    let mut padded = [0u8; 32];
    padded[12..].copy_from_slice(&address);
    padded
}

/// World state: a mapping of addresses to [`Account`]s.
///
/// ```
/// use account_model::WorldState;
///
/// let mut state = WorldState::new();
/// assert_eq!(state.account_count(), 0);
/// state.mint([0x11; 20], 1_000).unwrap();
/// assert_eq!(state.account_count(), 1);
/// assert_eq!(state.total_supply().unwrap(), 1_000);
/// ```
#[derive(Debug, Clone, Default)]
pub struct WorldState {
    accounts: HashMap<[u8; 20], Account>,
}

impl WorldState {
    /// Create an empty world state.
    ///
    /// ```
    /// use account_model::WorldState;
    /// let state = WorldState::new();
    /// assert_eq!(state.account_count(), 0);
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up an account by address.
    ///
    /// ```
    /// use account_model::WorldState;
    /// let mut state = WorldState::new();
    /// assert!(state.get_account(&[0x11; 20]).is_none());
    /// state.mint([0x11; 20], 7).unwrap();
    /// assert_eq!(state.get_account(&[0x11; 20]).unwrap().balance, 7);
    /// ```
    pub fn get_account(&self, addr: &[u8; 20]) -> Option<&Account> {
        self.accounts.get(addr)
    }

    /// Get a mutable account, creating a zero-balance account with nonce 0 if
    /// it does not exist.
    ///
    /// ```
    /// use account_model::WorldState;
    /// let mut state = WorldState::new();
    /// let account = state.get_or_create([0x11; 20]);
    /// assert_eq!(account.address, [0x11; 20]);
    /// assert_eq!(account.balance, 0);
    /// assert_eq!(state.account_count(), 1);
    /// ```
    pub fn get_or_create(&mut self, addr: [u8; 20]) -> &mut Account {
        self.accounts
            .entry(addr)
            .or_insert_with(|| Account::new(addr))
    }

    /// Apply a value transfer or contract creation.
    ///
    /// # Rules
    ///
    /// 1. The sender account must exist, otherwise [`Error::AccountNotFound`].
    /// 2. `st.nonce` must equal the sender's current nonce, otherwise
    ///    [`Error::NonceMismatch`].
    /// 3. The total debit is `value + gas_used`, computed with checked
    ///    arithmetic ([`Error::Overflow`] on overflow). The sender's balance
    ///    must cover it, otherwise [`Error::InsufficientBalance`].
    /// 4. The sender is debited `value + gas_used` and its nonce is
    ///    incremented by one (checked).
    /// 5. With `to: Some(to)` the destination is that address. With `to: None`
    ///    the destination is [`create_address`]`(&st.from, st.nonce)` (the
    ///    pre-increment nonce) and `created` is `Some(destination)`. The
    ///    destination account is created if absent, or updated if it already
    ///    exists, and is credited `value` (checked).
    /// 6. `gas_used` is burned: it is not credited to any account, so a
    ///    successful transfer lowers [`WorldState::total_supply`] by exactly
    ///    `gas_used`.
    /// 7. Exactly one transfer-shaped [`Log`] is emitted: `address` is the
    ///    destination (recipient or created address), `topics[0]` is
    ///    [`TRANSFER_TOPIC`], `topics[1]` is the sender left-padded to 32
    ///    bytes, `topics[2]` is the destination left-padded to 32 bytes, and
    ///    `data` is `value` in 8 little-endian bytes.
    ///
    /// A self-transfer (`to == Some(from)`) is valid: the sender is debited
    /// `value + gas_used` and credited `value`, so its net debit is `gas_used`.
    ///
    /// Every check runs before any write: on error the world state is
    /// unchanged.
    ///
    /// # Errors
    ///
    /// [`Error::AccountNotFound`], [`Error::NonceMismatch`],
    /// [`Error::InsufficientBalance`], or [`Error::Overflow`] as described
    /// above.
    ///
    /// # Examples
    ///
    /// ```
    /// use account_model::{Error, StateTransition, WorldState};
    ///
    /// let mut state = WorldState::new();
    /// let alice = [0x11; 20];
    /// let bob = [0x22; 20];
    /// state.mint(alice, 1_000_000).unwrap();
    ///
    /// let tx = StateTransition {
    ///     from: alice,
    ///     to: Some(bob),
    ///     value: 250_000,
    ///     nonce: 0,
    ///     gas_used: 21_000,
    /// };
    /// let result = state.transfer(&tx).unwrap();
    /// assert_eq!(state.get_account(&alice).unwrap().balance, 729_000);
    /// assert_eq!(state.get_account(&alice).unwrap().nonce, 1);
    /// assert_eq!(state.get_account(&bob).unwrap().balance, 250_000);
    /// assert_eq!(result.gas_used, 21_000);
    /// assert_eq!(result.created, None);
    /// assert_eq!(result.logs.len(), 1);
    ///
    /// // Replaying the same nonce is rejected and leaves state unchanged.
    /// let replay = state.transfer(&tx).unwrap_err();
    /// assert_eq!(replay, Error::NonceMismatch { expected: 1, got: 0 });
    /// assert_eq!(state.get_account(&alice).unwrap().balance, 729_000);
    /// ```
    ///
    /// Contract creation (`to: None`):
    ///
    /// ```
    /// use account_model::{create_address, StateTransition, WorldState};
    ///
    /// let mut state = WorldState::new();
    /// let bob = [0x22; 20];
    /// state.mint(bob, 100_000).unwrap();
    /// let tx = StateTransition {
    ///     from: bob,
    ///     to: None,
    ///     value: 10_000,
    ///     nonce: 0,
    ///     gas_used: 53_000,
    /// };
    /// let result = state.transfer(&tx).unwrap();
    /// let created = result.created.unwrap();
    /// assert_eq!(created, create_address(&bob, 0));
    /// assert_eq!(state.get_account(&bob).unwrap().balance, 37_000);
    /// assert_eq!(state.get_account(&created).unwrap().balance, 10_000);
    /// assert_eq!(result.logs[0].address, created);
    /// ```
    pub fn transfer(&mut self, st: &StateTransition) -> Result<ApplyResult, Error> {
        let sender = self.accounts.get(&st.from).ok_or(Error::AccountNotFound)?;
        if sender.nonce != st.nonce {
            return Err(Error::NonceMismatch {
                expected: sender.nonce,
                got: st.nonce,
            });
        }
        let total_debit = st.value.checked_add(st.gas_used).ok_or(Error::Overflow)?;
        if sender.balance < total_debit {
            return Err(Error::InsufficientBalance {
                have: sender.balance,
                need: total_debit,
            });
        }
        let sender_balance_after = sender
            .balance
            .checked_sub(total_debit)
            .ok_or(Error::Overflow)?;
        let sender_nonce_after = sender.nonce.checked_add(1).ok_or(Error::Overflow)?;

        let (destination, created) = match st.to {
            Some(to) => (to, None),
            None => {
                let addr = create_address(&st.from, st.nonce);
                (addr, Some(addr))
            }
        };

        let destination_balance_before = if destination == st.from {
            sender_balance_after
        } else {
            self.accounts
                .get(&destination)
                .map_or(0, |account| account.balance)
        };
        let destination_balance_after = destination_balance_before
            .checked_add(st.value)
            .ok_or(Error::Overflow)?;

        // All checks passed; apply the mutations atomically.
        let sender_mut = self
            .accounts
            .get_mut(&st.from)
            .expect("sender existence checked above");
        sender_mut.nonce = sender_nonce_after;
        if destination == st.from {
            sender_mut.balance = destination_balance_after;
        } else {
            sender_mut.balance = sender_balance_after;
            self.get_or_create(destination).balance = destination_balance_after;
        }

        let log = Log {
            address: destination,
            topics: vec![
                TRANSFER_TOPIC,
                pad_address(st.from),
                pad_address(destination),
            ],
            data: st.value.to_le_bytes().to_vec(),
        };

        Ok(ApplyResult {
            gas_used: st.gas_used,
            logs: vec![log],
            created,
        })
    }

    /// Mint new tokens to an account, creating it with nonce 0 if absent.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Overflow`] if the resulting balance would exceed
    /// `u64::MAX`; the balance is left unchanged.
    ///
    /// ```
    /// use account_model::{Error, WorldState};
    ///
    /// let mut state = WorldState::new();
    /// let alice = [0x11; 20];
    /// state.mint(alice, u64::MAX - 1).unwrap();
    /// state.mint(alice, 1).unwrap();
    /// assert_eq!(state.get_account(&alice).unwrap().balance, u64::MAX);
    /// assert_eq!(state.mint(alice, 1), Err(Error::Overflow));
    /// assert_eq!(state.get_account(&alice).unwrap().balance, u64::MAX);
    /// ```
    pub fn mint(&mut self, addr: [u8; 20], amount: u64) -> Result<(), Error> {
        let account = self.get_or_create(addr);
        account.balance = account.balance.checked_add(amount).ok_or(Error::Overflow)?;
        Ok(())
    }

    /// Burn tokens from an existing account.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AccountNotFound`] if `addr` is absent, or
    /// [`Error::InsufficientBalance`] if `amount` exceeds the balance.
    ///
    /// ```
    /// use account_model::{Error, WorldState};
    ///
    /// let mut state = WorldState::new();
    /// let alice = [0x11; 20];
    /// state.mint(alice, 1_000).unwrap();
    /// state.burn(&alice, 400).unwrap();
    /// assert_eq!(state.get_account(&alice).unwrap().balance, 600);
    /// assert_eq!(
    ///     state.burn(&alice, 601),
    ///     Err(Error::InsufficientBalance { have: 600, need: 601 })
    /// );
    /// assert_eq!(state.burn(&[0x99; 20], 1), Err(Error::AccountNotFound));
    /// ```
    pub fn burn(&mut self, addr: &[u8; 20], amount: u64) -> Result<(), Error> {
        let account = self.accounts.get_mut(addr).ok_or(Error::AccountNotFound)?;
        if account.balance < amount {
            return Err(Error::InsufficientBalance {
                have: account.balance,
                need: amount,
            });
        }
        account.balance = account.balance.checked_sub(amount).ok_or(Error::Overflow)?;
        Ok(())
    }

    /// Number of accounts currently stored in the world state.
    ///
    /// ```
    /// use account_model::WorldState;
    /// let mut state = WorldState::new();
    /// assert_eq!(state.account_count(), 0);
    /// state.mint([0x11; 20], 1).unwrap();
    /// state.mint([0x22; 20], 1).unwrap();
    /// assert_eq!(state.account_count(), 2);
    /// ```
    pub fn account_count(&self) -> usize {
        self.accounts.len()
    }

    /// Sum of all account balances, using checked arithmetic.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Overflow`] if the sum exceeds `u64::MAX`.
    ///
    /// ```
    /// use account_model::{Error, WorldState};
    ///
    /// let mut state = WorldState::new();
    /// state.mint([0x11; 20], 3).unwrap();
    /// state.mint([0x22; 20], 4).unwrap();
    /// assert_eq!(state.total_supply().unwrap(), 7);
    /// state.mint([0x33; 20], u64::MAX).unwrap();
    /// assert_eq!(state.total_supply(), Err(Error::Overflow));
    /// ```
    pub fn total_supply(&self) -> Result<u64, Error> {
        let mut total = 0u64;
        for account in self.accounts.values() {
            total = total.checked_add(account.balance).ok_or(Error::Overflow)?;
        }
        Ok(total)
    }

    /// Capture a snapshot of the world state for later [`WorldState::rollback`].
    ///
    /// ```
    /// use account_model::WorldState;
    /// let mut state = WorldState::new();
    /// state.mint([0x11; 20], 500).unwrap();
    /// let snapshot = state.snapshot();
    /// state.burn(&[0x11; 20], 500).unwrap();
    /// assert_eq!(state.get_account(&[0x11; 20]).unwrap().balance, 0);
    /// state.rollback(snapshot);
    /// assert_eq!(state.get_account(&[0x11; 20]).unwrap().balance, 500);
    /// ```
    pub fn snapshot(&self) -> StateSnapshot {
        StateSnapshot {
            accounts: self.accounts.clone(),
        }
    }

    /// Restore the world state from a snapshot, discarding all changes made
    /// after it was taken (including accounts created afterwards).
    ///
    /// ```
    /// use account_model::WorldState;
    /// let mut state = WorldState::new();
    /// let snapshot = state.snapshot();
    /// state.mint([0x11; 20], 1).unwrap();
    /// assert_eq!(state.account_count(), 1);
    /// state.rollback(snapshot);
    /// assert_eq!(state.account_count(), 0);
    /// ```
    pub fn rollback(&mut self, snap: StateSnapshot) {
        self.accounts = snap.accounts;
    }
}

/// State snapshot for rollback support.
///
/// Created by [`WorldState::snapshot`] and consumed by
/// [`WorldState::rollback`].
///
/// ```
/// use account_model::WorldState;
/// let mut state = WorldState::new();
/// state.mint([0x11; 20], 10).unwrap();
/// let snapshot = state.snapshot();
/// state.mint([0x11; 20], 10).unwrap();
/// state.rollback(snapshot);
/// assert_eq!(state.total_supply().unwrap(), 10);
/// ```
#[derive(Debug, Clone)]
pub struct StateSnapshot {
    accounts: HashMap<[u8; 20], Account>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transfer() {
        let mut state = WorldState::new();
        let alice = [1u8; 20];
        let bob = [2u8; 20];
        state.mint(alice, 1_000_000).unwrap();

        let st = StateTransition {
            from: alice,
            to: Some(bob),
            value: 300,
            nonce: 0,
            gas_used: 21_000,
        };
        state.transfer(&st).unwrap();

        let alice_acc = state.get_account(&alice).unwrap();
        assert_eq!(alice_acc.balance, 1_000_000 - 300 - 21_000);
        assert_eq!(alice_acc.nonce, 1);
        assert_eq!(state.get_account(&bob).unwrap().balance, 300);
    }

    #[test]
    fn test_snapshot_rollback() {
        let mut state = WorldState::new();
        let addr = [1u8; 20];
        state.mint(addr, 500).unwrap();
        let snap = state.snapshot();
        state.burn(&addr, 500).unwrap();
        assert_eq!(state.get_account(&addr).unwrap().balance, 0);
        state.rollback(snap);
        assert_eq!(state.get_account(&addr).unwrap().balance, 500);
    }

    #[test]
    fn test_error_messages() {
        assert_eq!(Error::AccountNotFound.to_string(), "account not found");
        assert_eq!(Error::Overflow.to_string(), "arithmetic overflow");
        assert_eq!(Error::InvalidTransaction.to_string(), "invalid transaction");
        assert_eq!(
            Error::NonceMismatch {
                expected: 1,
                got: 0
            }
            .to_string(),
            "nonce mismatch: expected 1, got 0"
        );
        assert_eq!(
            Error::InsufficientBalance { have: 2, need: 3 }.to_string(),
            "insufficient balance: have 2, need 3"
        );
    }
}
