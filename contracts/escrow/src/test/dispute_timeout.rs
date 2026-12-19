// dispute timeout

use super::*;

// ------------------------------------------------------- dispute timeout

const TIMEOUT: u64 = 1_000;
/// Ledger time at which the dispute is raised. Well after `START_TS` and well
/// before `DEADLINE`, so the timeout is measured from the dispute and not from
/// `init` or the deadline.
const DISPUTED_AT: u64 = START_TS + 5_000;

impl Fixture<'_> {
    /// Funded, then disputed at `DISPUTED_AT`, with `TIMEOUT` as the dispute
    /// timeout.
    fn disputed() -> Self {
        let f = Fixture::with_dispute_timeout(TIMEOUT);
        f.client.fund();
        f.env.ledger().with_mut(|l| l.timestamp = DISPUTED_AT);
        f.client.dispute(&f.depositor);
        f
    }
}

#[test]
fn init_stores_the_dispute_timeout_and_leaves_disputed_at_unset() {
    let f = Fixture::with_dispute_timeout(TIMEOUT);
    let e = f.client.get();
    assert_eq!(e.dispute_timeout, Some(TIMEOUT));
    assert_eq!(e.disputed_at, None);
}

#[test]
fn init_rejects_a_zero_dispute_timeout() {
    let env = TestEnv::at(START_TS).env().clone();
    env.mock_all_auths();
    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let arbiter = Address::generate(&env);
    let token = Address::generate(&env);
    let client = EscrowContractClient::new(&env, &env.register(EscrowContract, ()));

    assert_eq!(
        client.try_init(
            &depositor,
            &beneficiary,
            &Some(arbiter),
            &token,
            &AMOUNT,
            &DEADLINE,
            &Some(0),
        ),
        Err(Ok(Error::InvalidDuration))
    );
    // The rejected attempt does not consume the one-time init slot.
    assert_eq!(client.try_get(), Err(Ok(Error::NotInitialized)));
}

#[test]
fn init_rejects_a_dispute_timeout_without_an_arbiter() {
    let env = TestEnv::at(START_TS).env().clone();
    env.mock_all_auths();
    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let token = Address::generate(&env);
    let client = EscrowContractClient::new(&env, &env.register(EscrowContract, ()));

    assert_eq!(
        client.try_init(
            &depositor,
            &beneficiary,
            &None,
            &token,
            &AMOUNT,
            &DEADLINE,
            &Some(TIMEOUT),
        ),
        Err(Ok(Error::EscrowNoArbiter))
    );
    assert_eq!(client.try_get(), Err(Ok(Error::NotInitialized)));
}

#[test]
fn dispute_records_when_the_dispute_started() {
    let f = Fixture::disputed();
    assert_eq!(f.client.get().disputed_at, Some(DISPUTED_AT));
}

#[test]
fn resolve_timeout_requires_a_disputed_escrow() {
    // Created: nothing has been funded or disputed.
    let created = Fixture::with_dispute_timeout(TIMEOUT);
    assert_eq!(
        created.client.try_resolve_timeout(&created.depositor),
        Err(Ok(Error::EscrowNotDisputed))
    );

    // Funded but not disputed, even well past any timeout.
    let funded = Fixture::with_dispute_timeout(TIMEOUT);
    funded.client.fund();
    funded
        .env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT);
    assert_eq!(
        funded.client.try_resolve_timeout(&funded.depositor),
        Err(Ok(Error::EscrowNotDisputed))
    );
}

#[test]
fn resolve_timeout_is_rejected_when_no_timeout_was_configured() {
    let f = Fixture::funded(true);
    f.client.dispute(&f.depositor);
    f.advance_past_deadline();
    assert_eq!(
        f.client.try_resolve_timeout(&f.depositor),
        Err(Ok(Error::EscrowNoDisputeTimeout))
    );
    assert_eq!(f.client.state(), State::Disputed);
    assert_eq!(f.escrow_balance(), AMOUNT);
}

#[test]
fn resolve_timeout_is_rejected_one_second_before_the_timeout() {
    let f = Fixture::disputed();
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT - 1);
    assert_eq!(
        f.client.try_resolve_timeout(&f.depositor),
        Err(Ok(Error::EscrowDisputeTimeoutNotReached))
    );
    assert_eq!(f.client.state(), State::Disputed);
    assert_eq!(f.escrow_balance(), AMOUNT);
}

#[test]
fn resolve_timeout_refunds_the_depositor_at_exactly_the_timeout() {
    // Boundary: the timeout is inclusive, so the call succeeds at
    // `disputed_at + dispute_timeout` and not one second earlier.
    let f = Fixture::disputed();
    let depositor_before = f.token.balance(&f.depositor);
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT);

    f.client.resolve_timeout(&f.beneficiary);

    assert_eq!(f.client.state(), State::Refunded);
    assert_eq!(f.token.balance(&f.depositor), depositor_before + AMOUNT);
    assert_eq!(f.escrow_balance(), 0);
}

#[test]
fn resolve_timeout_is_callable_by_either_party_but_not_by_others() {
    for caller_is_depositor in [true, false] {
        let f = Fixture::disputed();
        f.env
            .ledger()
            .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT);
        let caller = if caller_is_depositor {
            f.depositor.clone()
        } else {
            f.beneficiary.clone()
        };
        f.client.resolve_timeout(&caller);
        assert_eq!(f.client.state(), State::Refunded);
    }

    let f = Fixture::disputed();
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT);
    assert_eq!(
        f.client.try_resolve_timeout(&f.arbiter),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(
        f.client.try_resolve_timeout(&f.outsider),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(f.client.state(), State::Disputed);
}

#[test]
fn arbiter_resolving_just_before_the_timeout_wins() {
    let f = Fixture::disputed();
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT - 1);
    f.client.resolve(&5_000);
    assert_eq!(f.client.state(), State::Resolved);

    // Once the arbiter has decided, the timeout path is closed, even after
    // the timeout would have elapsed.
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT);
    assert_eq!(
        f.client.try_resolve_timeout(&f.depositor),
        Err(Ok(Error::EscrowNotDisputed))
    );
    assert_eq!(f.escrow_balance(), 0);
}

#[test]
fn resolve_timeout_emits_refunded_event() {
    let f = Fixture::disputed();
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = DISPUTED_AT + TIMEOUT);
    f.client.resolve_timeout(&f.beneficiary);

    let all = f.env.events().all();
    let events = all.events();
    let last = events.last().expect("no events emitted");
    let expected = Refunded {
        depositor: f.depositor.clone(),
        amount: AMOUNT,
        refunded_by: f.beneficiary.clone(),
    };
    assert_eq!(last, &expected.to_xdr(&f.env, &f.client.address));
}

// ------------------------------------- dispute timeout + grace period
//
// Two clocks can end a dispute in the depositor's favour:
//   * `resolve_timeout` (parties only) opens at `disputed_at + TIMEOUT`;
//   * `refund` (anyone) opens at `DEADLINE + GRACE`.
// Whichever opens first applies; the SECURITY.md timeline maps to these tests.

/// The grace period, pinned here independently of the contract constant.
const GRACE: u64 = 7 * 24 * 60 * 60;

fn disputed_at(timeout: u64, at: u64) -> Fixture<'static> {
    let f = Fixture::with_dispute_timeout(timeout);
    f.client.fund();
    f.env.ledger().with_mut(|l| l.timestamp = at);
    f.client.dispute(&f.depositor);
    f
}

fn set_time(f: &Fixture<'_>, ts: u64) {
    f.env.ledger().with_mut(|l| l.timestamp = ts);
}

#[test]
fn timeline_a_dispute_before_deadline_timeout_opens_before_the_deadline() {
    // disputed_at + TIMEOUT < DEADLINE: only `resolve_timeout` is open, and
    // `refund` stays closed to everyone.
    let f = disputed_at(TIMEOUT, DISPUTED_AT);
    set_time(&f, DISPUTED_AT + TIMEOUT);
    assert_eq!(
        f.client.try_refund(&f.outsider),
        Err(Ok(Error::Unauthorized))
    );
    f.client.resolve_timeout(&f.beneficiary);
    assert_eq!(f.client.state(), State::Refunded);
}

#[test]
fn timeline_b_dispute_before_deadline_grace_opens_first_when_timeout_is_longer() {
    // disputed_at + TIMEOUT > DEADLINE + GRACE: `resolve_timeout` is still
    // closed when the grace period ends, and anyone may then `refund`.
    let timeout = DEADLINE + GRACE - DISPUTED_AT + 1;
    let f = disputed_at(timeout, DISPUTED_AT);
    set_time(&f, DEADLINE + GRACE);
    assert_eq!(
        f.client.try_resolve_timeout(&f.depositor),
        Err(Ok(Error::EscrowDisputeTimeoutNotReached))
    );
    f.client.refund(&f.outsider);
    assert_eq!(f.client.state(), State::Refunded);
}

#[test]
fn timeline_c_grace_refund_is_closed_one_second_before_the_grace_ends() {
    let f = disputed_at(DEADLINE + GRACE, DISPUTED_AT);
    set_time(&f, DEADLINE + GRACE - 1);
    assert_eq!(
        f.client.try_refund(&f.depositor),
        Err(Ok(Error::DeadlineNotReached))
    );
    assert_eq!(f.client.state(), State::Disputed);
}

#[test]
fn timeline_d_dispute_after_deadline_timeout_opens_inside_the_grace_period() {
    // Disputed after the deadline: the timeout still counts from the dispute,
    // and opens before the grace period ends, while `refund` is closed.
    let late = DEADLINE + 100;
    let f = disputed_at(TIMEOUT, late);
    set_time(&f, late + TIMEOUT);
    assert_eq!(
        f.client.try_refund(&f.depositor),
        Err(Ok(Error::DeadlineNotReached))
    );
    f.client.resolve_timeout(&f.depositor);
    assert_eq!(f.client.state(), State::Refunded);
}

#[test]
fn timeline_e_dispute_after_the_grace_period_is_refundable_immediately() {
    // The grace period already elapsed when the dispute was raised, so
    // `refund` is open at once, without waiting for the timeout.
    let late = DEADLINE + GRACE + 1;
    let f = disputed_at(TIMEOUT, late);
    f.client.refund(&f.outsider);
    assert_eq!(f.client.state(), State::Refunded);
    assert_eq!(f.escrow_balance(), 0);
}
