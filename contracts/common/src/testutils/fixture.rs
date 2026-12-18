//! Test fixtures: `TestEnv`, escrow and recurring argument builders, and assertions.
//!
//! Re-exported from `testutils`, so `sororail_common::testutils::TestEnv` keeps resolving.

#![allow(clippy::arithmetic_side_effects)]

#[allow(unused_imports)]
use soroban_sdk::{
    testutils::{Address as _, IssuerFlags, Ledger as _},
    token::{StellarAssetClient, TokenClient},
    Address, Env,
};

#[allow(unused_imports)]
use crate::Error;

/// Arguments for an escrow `init` call, with the protocol's safe test defaults.
#[derive(Clone, Debug)]
pub struct EscrowInitArgs {
    /// Depositor that authorizes the escrow.
    pub depositor: Address,
    /// Beneficiary receiving a release.
    pub beneficiary: Address,
    /// Optional arbiter.
    pub arbiter: Option<Address>,
    /// Token used by the escrow.
    pub token: Address,
    /// Amount held by the escrow.
    pub amount: i128,
    /// Refund deadline.
    pub deadline: u64,
    /// Optional dispute timeout.
    pub dispute_timeout: Option<u64>,
    /// Optional reference identifier.
    pub reference: Option<soroban_sdk::BytesN<32>>,
    /// Arbiter fee in basis points.
    pub arbiter_fee_bps: u32,
}

impl EscrowInitArgs {
    /// Creates the defaults used by ordinary escrow fixtures.
    pub fn new(depositor: Address, beneficiary: Address, token: Address, now: u64) -> Self {
        Self {
            depositor,
            beneficiary,
            arbiter: None,
            token,
            amount: 100,
            deadline: now + 86_400,
            dispute_timeout: None,
            reference: None,
            arbiter_fee_bps: 0,
        }
    }

    /// Overrides the escrow amount.
    pub fn with_amount(mut self, amount: i128) -> Self {
        self.amount = amount;
        self
    }
    /// Adds an arbiter to the fixture.
    pub fn with_arbiter(mut self, arbiter: Address) -> Self {
        self.arbiter = Some(arbiter);
        self
    }
    /// Sets a dispute timeout.
    pub fn with_dispute_timeout(mut self, timeout: u64) -> Self {
        self.dispute_timeout = Some(timeout);
        self
    }
    /// Sets an expiry deadline.
    pub fn with_deadline(mut self, deadline: u64) -> Self {
        self.deadline = deadline;
        self
    }
}

/// Arguments for a recurring `authorize` call with fixture-friendly defaults.
#[derive(Clone, Debug)]
pub struct RecurringAuthorizeArgs {
    /// Payer authorizing charges.
    pub payer: Address,
    /// Payee receiving charges.
    pub payee: Address,
    /// Token to charge.
    pub token: Address,
    /// Amount charged each period.
    pub amount_per_period: i128,
    /// Charge cadence in seconds.
    pub period_seconds: u64,
    /// Optional maximum number of charges.
    pub max_periods: Option<u32>,
    /// Optional authorization expiry.
    pub valid_until: Option<u64>,
}

impl RecurringAuthorizeArgs {
    /// Creates the defaults used by ordinary recurring fixtures.
    pub fn new(payer: Address, payee: Address, token: Address) -> Self {
        Self {
            payer,
            payee,
            token,
            amount_per_period: 100,
            period_seconds: 86_400,
            max_periods: None,
            valid_until: None,
        }
    }

    /// Overrides the per-period amount.
    pub fn with_amount(mut self, amount: i128) -> Self {
        self.amount_per_period = amount;
        self
    }
    /// Overrides the charge cadence.
    pub fn with_period(mut self, period_seconds: u64) -> Self {
        self.period_seconds = period_seconds;
        self
    }
    /// Caps the number of charges.
    pub fn with_max_periods(mut self, max_periods: u32) -> Self {
        self.max_periods = Some(max_periods);
        self
    }
    /// Sets the authorization expiry.
    pub fn valid_until(mut self, timestamp: u64) -> Self {
        self.valid_until = Some(timestamp);
        self
    }
}

/// A pre-configured test environment with `mock_all_auths` already enabled.
///
/// Create one per test (or per `Fixture::new` call), then use the helper
/// methods rather than repeating the same boilerplate in each contract's test
/// file.
///
/// ```rust,ignore
/// let te = TestEnv::at(START);
/// let (token, funder) = te.make_token(MINT);
/// let alice = te.make_address();
/// te.advance_to(START + 1_000);
/// ```
pub struct TestEnv {
    env: Env,
}

impl TestEnv {
    /// Creates a default [`Env`] with `mock_all_auths` enabled.
    ///
    /// The ledger timestamp is **not** set here — call [`TestEnv::at`] or
    /// [`TestEnv::advance_to`] immediately if the test needs a specific time.
    pub fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        Self { env }
    }

    /// Creates a default [`Env`] with `mock_all_auths` enabled and the ledger
    /// timestamp initialised to `timestamp`.
    pub fn at(timestamp: u64) -> Self {
        let te = Self::new();
        te.env.ledger().with_mut(|l| l.timestamp = timestamp);
        te
    }

    /// Generates a fresh, random [`Address`] in this environment.
    pub fn make_address(&self) -> Address {
        Address::generate(&self.env)
    }

    /// Borrows the wrapped Soroban environment for contract setup and calls.
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// Registers a Stellar Asset Contract, mints `initial_supply` tokens to a
    /// freshly generated funder address, and returns `(TokenClient, funder)`.
    ///
    /// The returned [`TokenClient`] borrows from `self`, so it lives as long as
    /// the `TestEnv` does.
    pub fn make_token(&self, initial_supply: i128) -> (TokenClient<'_>, Address) {
        let token_address = self.register_token();
        let funder = Address::generate(&self.env);
        StellarAssetClient::new(&self.env, &token_address).mint(&funder, &initial_supply);
        let client = TokenClient::new(&self.env, &token_address);
        (client, funder)
    }

    /// Like [`Self::make_token`], but also returns the token's admin client.
    ///
    /// Returns `(TokenClient, StellarAssetClient, funder)`. The admin client can
    /// mint, set authorization and claw back, none of which [`TokenClient`]
    /// exposes. The token is registered as revocable, so a test can deauthorize
    /// a holder with `admin.set_authorized(&holder, &false)`.
    ///
    /// [`Self::make_token`] is unchanged and still registers a non-revocable
    /// token. Use this variant only when the test needs the admin.
    pub fn make_token_with_admin(
        &self,
        initial_supply: i128,
    ) -> (TokenClient<'_>, StellarAssetClient<'_>, Address) {
        let issuer = Address::generate(&self.env);
        let sac = self.env.register_stellar_asset_contract_v2(issuer);
        sac.issuer().set_flag(IssuerFlags::RevocableFlag);
        let token_address = sac.address();
        let admin = StellarAssetClient::new(&self.env, &token_address);
        let funder = Address::generate(&self.env);
        admin.mint(&funder, &initial_supply);
        let client = TokenClient::new(&self.env, &token_address);
        (client, admin, funder)
    }

    /// Mints `amount` tokens of `token` to `recipient`.
    ///
    /// Useful when a test needs a single token but multiple funded accounts.
    pub fn mint(&self, token: &soroban_sdk::Address, recipient: &Address, amount: i128) {
        StellarAssetClient::new(&self.env, token).mint(recipient, &amount);
    }

    /// Sets the ledger timestamp to `ts`.
    pub fn advance_to(&self, ts: u64) {
        self.env.ledger().with_mut(|l| l.timestamp = ts);
    }

    /// Advances the ledger timestamp by `delta` seconds.
    ///
    /// Prefer this over `advance_to(start + N)`: the test states the step, not
    /// the absolute time, so it survives a change to the start time.
    ///
    /// # Panics
    ///
    /// Panics if the new timestamp would overflow `u64`.
    pub fn advance_by(&self, delta: u64) {
        let ts = self
            .timestamp()
            .checked_add(delta)
            .expect("advance_by: ledger timestamp would overflow u64");
        self.advance_to(ts);
    }

    /// Advances the ledger to `ts`, the boundary at which a window ends.
    ///
    /// Use this where a test means "run the clock to the end of a schedule"
    /// (for example a stream's `stop`), so the boundary is named rather than
    /// hand-computed. The ledger is set to `ts` itself.
    ///
    /// # Panics
    ///
    /// Panics if `ts` is earlier than the current ledger time. The clock only
    /// moves forward through this helper.
    pub fn advance_to_end_of(&self, ts: u64) {
        let now = self.timestamp();
        assert!(
            ts >= now,
            "advance_to_end_of: {ts} is before the current ledger time {now}"
        );
        self.advance_to(ts);
    }

    /// Returns the environment's ledger time.
    pub fn timestamp(&self) -> u64 {
        self.env.ledger().timestamp()
    }

    /// Registers an unfunded Stellar Asset Contract and returns its address.
    ///
    /// Use [`Self::make_token`] when a named funder should receive an initial
    /// supply as part of setup.
    pub fn register_token(&self) -> Address {
        let issuer = Address::generate(&self.env);
        self.env
            .register_stellar_asset_contract_v2(issuer)
            .address()
    }
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}

/// Asserts that the token balances of `participants` sum to `expected_total`.
///
/// This is the whole-supply conservation check: list every address that can
/// hold the token — both parties, any fee sink, and the contract itself when it
/// can retain funds — and pass the supply minted at the start of the test. A
/// flow that creates or destroys tokens will make the sum drift away from
/// `expected_total` and fail here.
///
/// Balances are summed with checked arithmetic, so an over-large fixture cannot
/// wrap the check and hide a leak.
///
/// # Panics
///
/// Panics when the balances do not sum to `expected_total`, naming the
/// participants so a failing test points at the address that holds the wrong
/// amount.
///
/// ```rust,ignore
/// let (token, funder) = te.make_token(MINT);
/// // ... run the flow ...
/// assert_conserved(&token, &[recipient, sender, contract], MINT);
/// ```
pub fn assert_conserved(token: &TokenClient<'_>, participants: &[Address], expected_total: i128) {
    let actual = participants.iter().fold(0i128, |sum, who| {
        sum.checked_add(token.balance(who))
            .expect("conservation sum overflowed i128")
    });
    assert_eq!(
        actual, expected_total,
        "token balances for {participants:?} do not sum to {expected_total}"
    );
}

/// Asserts that a generated client's `try_*` call failed with `expected`.
///
/// Contract clients return `Result<Result<T, _>, Result<Error, _>>` from
/// `try_*` calls. A plain `assert_eq!` on that shape prints only numeric
/// codes; this names both errors via [`Error::as_str`] (#368):
///
/// ```text
/// expected Error::IdenticalParties (15), got Error::InvalidAmount (4)
/// ```
///
/// ```rust,ignore
/// assert_contract_error(client.try_create(&a, &a, ...), Error::IdenticalParties);
/// ```
pub fn assert_contract_error<T: core::fmt::Debug, C: core::fmt::Debug, I: core::fmt::Debug>(
    result: Result<Result<T, C>, Result<Error, I>>,
    expected: Error,
) {
    match result {
        Err(Ok(actual)) if actual == expected => {}
        Err(Ok(actual)) => panic!(
            "expected Error::{} ({}), got Error::{} ({})",
            expected.as_str(),
            expected as u32,
            actual.as_str(),
            actual as u32
        ),
        Err(Err(invoke)) => panic!(
            "expected Error::{} ({}), but the call failed outside the contract error type: {invoke:?}",
            expected.as_str(),
            expected as u32
        ),
        Ok(Ok(value)) => panic!(
            "expected Error::{} ({}), but the call succeeded with {value:?}",
            expected.as_str(),
            expected as u32
        ),
        Ok(Err(conversion)) => panic!(
            "expected Error::{} ({}), but the call succeeded and its result failed to convert: {conversion:?}",
            expected.as_str(),
            expected as u32
        ),
    }
}

// ─── Fee-on-transfer mock token (#438) ──────────────────────────────────────
//
// Several SoroRail tests need a token that does not conserve value on
// transfer — bridged assets with inner-fee hooks, deflationary tokens, LPs
// that charge on swap. Rather than each test re-inventing the shape, this
// module ships a reusable mock behind the `testutils` feature. The contract
// implements the `token::TokenInterface` methods the SoroRail contracts call
// (`balance`, `transfer`, `transfer_from`, `approve`, `allowance`,
// `decimals`, `name`, `symbol`); on every `transfer`/`transfer_from` it
// skims `fee_bps` basis points to a configured sink and credits the net
// amount to the recipient. The caller is debited the gross amount, matching
// how real FOT tokens work from the sender's perspective.
//
// The mock is intentionally minimal: no supply cap, no pause, no admin
// gating. `mint_for_tests` adds balance from thin air; production code must
// never reach it because the whole module is gated by the `testutils`
// feature.
