//! Shared test-environment helpers for all SoroRail contract test suites.
//!
//! Gated behind the `testutils` feature so it is never compiled into
//! production or WASM builds. Each contract's `[dev-dependencies]` section
//! must include:
//!
//! ```toml
//! sororail-common = { workspace = true, features = ["testutils"] }
//! ```
//!
//! # What is here
//!
//! [`TestEnv`] wraps an [`Env`] that has `mock_all_auths` enabled, with
//! convenience methods for the three things every fixture repeats:
//!
//! * creating a Stellar Asset Contract token (SAC) and minting an initial
//!   supply to a named funder,
//! * generating fresh [`Address`] values without repeating the
//!   `Address::generate(&env)` call everywhere, and
//! * advancing ledger time to a known timestamp.
//!
//! Per-contract `Fixture` structs register their own contracts and drive the
//! protocol — those stay in each test file because they are contract-specific.
//! Only the plumbing that is literally identical across all of them lives here.
//!
//! [`assert_conserved`] is the workspace-wide token supply check: pass every
//! address that may hold the token and the supply minted at the start, and it
//! asserts no funds were created or destroyed.

#![allow(clippy::arithmetic_side_effects)]

// Test-only helpers are split by concern. Both submodules are re-exported, so
// existing `testutils::Item` paths are unchanged.
pub mod fixture;
pub mod mocks;

pub use fixture::*;
pub use mocks::*;

#[allow(unused_imports)]
use soroban_sdk::{
    testutils::{Address as _, IssuerFlags, Ledger as _},
    token::{StellarAssetClient, TokenClient},
    Address, Env,
};

#[allow(unused_imports)]
use crate::Error;

#[cfg(test)]
mod helper_smoke {
    use super::*;

    #[test]
    fn assert_contract_error_accepts_the_expected_error() {
        let result: Result<Result<(), ()>, Result<Error, ()>> = Err(Ok(Error::IdenticalParties));
        assert_contract_error(result, Error::IdenticalParties);
    }

    #[test]
    #[should_panic(
        expected = "expected Error::IdenticalParties (15), got Error::InvalidAmount (4)"
    )]
    fn assert_contract_error_names_both_variants_on_mismatch() {
        let result: Result<Result<(), ()>, Result<Error, ()>> = Err(Ok(Error::InvalidAmount));
        assert_contract_error(result, Error::IdenticalParties);
    }

    #[test]
    #[should_panic(expected = "expected Error::Overflow (6), but the call succeeded with 7")]
    fn assert_contract_error_reports_unexpected_success() {
        let result: Result<Result<i32, ()>, Result<Error, ()>> = Ok(Ok(7));
        assert_contract_error(result, Error::Overflow);
    }

    #[test]
    fn advance_by_moves_the_clock_forward_by_delta() {
        let te = TestEnv::at(1_000);
        te.advance_by(250);
        assert_eq!(te.timestamp(), 1_250);
    }

    #[test]
    #[should_panic(expected = "would overflow u64")]
    fn advance_by_panics_instead_of_wrapping_past_u64_max() {
        let te = TestEnv::at(u64::MAX - 1);
        te.advance_by(2);
    }

    #[test]
    fn advance_to_end_of_sets_the_clock_to_the_boundary() {
        let te = TestEnv::at(1_000);
        te.advance_to_end_of(5_000);
        assert_eq!(te.timestamp(), 5_000);
    }

    #[test]
    #[should_panic(expected = "before the current ledger time")]
    fn advance_to_end_of_refuses_to_move_backwards() {
        let te = TestEnv::at(5_000);
        te.advance_to_end_of(1_000);
    }

    /// Issue #373: the admin can deauthorize a holder, the holder's transfer
    /// is rejected, and restoring authorization lets it succeed again.
    #[test]
    fn make_token_with_admin_lets_the_admin_deauthorize_a_holder() {
        let te = TestEnv::new();
        let (token, admin, funder) = te.make_token_with_admin(1_000);
        let other = te.make_address();

        admin.set_authorized(&funder, &false);
        assert!(
            token.try_transfer(&funder, &other, &100).is_err(),
            "a deauthorized holder must not be able to transfer"
        );
        assert_eq!(
            token.balance(&funder),
            1_000,
            "a rejected transfer moves nothing"
        );

        admin.set_authorized(&funder, &true);
        token.transfer(&funder, &other, &100);
        assert_eq!(token.balance(&other), 100);
    }
}

#[cfg(test)]
mod fee_token_smoke {
    use super::*;

    #[test]
    fn skims_the_configured_basis_points_on_transfer() {
        let env = Env::default();
        env.mock_all_auths();
        let (token_addr, sink) = deploy_fee_on_transfer_token(&env, 100); // 1%
        let client = FeeOnTransferTokenClient::new(&env, &token_addr);

        let alice = Address::generate(&env);
        let bob = Address::generate(&env);
        client.mint_for_tests(&alice, &10_000);

        client.transfer(&alice, &bob, &10_000);

        assert_eq!(client.balance(&alice), 0);
        // 1% skimmed to the sink, 99% delivered.
        assert_eq!(client.balance(&bob), 9_900);
        assert_eq!(client.balance(&sink), 100);
    }

    #[test]
    fn zero_fee_behaves_like_an_ordinary_token() {
        let env = Env::default();
        env.mock_all_auths();
        let (token_addr, _sink) = deploy_fee_on_transfer_token(&env, 0);
        let client = FeeOnTransferTokenClient::new(&env, &token_addr);

        let alice = Address::generate(&env);
        let bob = Address::generate(&env);
        client.mint_for_tests(&alice, &1_000);

        client.transfer(&alice, &bob, &250);

        assert_eq!(client.balance(&alice), 750);
        assert_eq!(client.balance(&bob), 250);
    }

    #[test]
    fn transfer_from_respects_allowance_and_skims_the_fee() {
        let env = Env::default();
        env.mock_all_auths();
        let (token_addr, sink) = deploy_fee_on_transfer_token(&env, 50); // 0.5%
        let client = FeeOnTransferTokenClient::new(&env, &token_addr);

        let owner = Address::generate(&env);
        let spender = Address::generate(&env);
        let dest = Address::generate(&env);
        client.mint_for_tests(&owner, &2_000);
        client.approve(&owner, &spender, &1_000, &(env.ledger().sequence() + 100));

        client.transfer_from(&spender, &owner, &dest, &1_000);

        assert_eq!(client.balance(&owner), 1_000);
        assert_eq!(client.balance(&dest), 995);
        assert_eq!(client.balance(&sink), 5);
        assert_eq!(client.allowance(&owner, &spender), 0);
    }
}
