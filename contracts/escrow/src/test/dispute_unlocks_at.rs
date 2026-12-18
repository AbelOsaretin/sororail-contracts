// dispute_unlocks_at and the dispute grace period

use super::*;

const TIMEOUT: u64 = 1_000;
const DISPUTED_AT: u64 = START_TS + 5_000;
const GRACE_ENDS_AT: u64 = DEADLINE + DISPUTE_GRACE_PERIOD_SECONDS;

fn disputed(timeout: Option<u64>) -> Fixture<'static> {
    let f = match timeout {
        Some(t) => Fixture::with_dispute_timeout(t),
        None => Fixture::new(true),
    };
    f.client.fund();
    f.env.ledger().with_mut(|l| l.timestamp = DISPUTED_AT);
    f.client.dispute(&f.depositor);
    f
}

#[test]
fn dispute_unlocks_at_is_none_unless_disputed() {
    let f = Fixture::with_dispute_timeout(TIMEOUT);
    assert_eq!(f.client.dispute_unlocks_at(), None);
    f.client.fund();
    assert_eq!(f.client.dispute_unlocks_at(), None);
    f.client.release(&f.depositor);
    assert_eq!(f.client.dispute_unlocks_at(), None);
}

#[test]
fn dispute_unlocks_at_without_timeout_is_the_grace_end() {
    let f = disputed(None);
    assert_eq!(f.client.dispute_unlocks_at(), Some(GRACE_ENDS_AT));
}

#[test]
fn dispute_unlocks_at_with_timeout_is_the_sooner_time() {
    let f = disputed(Some(TIMEOUT));
    assert_eq!(f.client.dispute_unlocks_at(), Some(DISPUTED_AT + TIMEOUT));
}

#[test]
fn dispute_unlocks_at_prefers_the_grace_end_when_it_is_sooner() {
    let timeout = DISPUTE_GRACE_PERIOD_SECONDS * 2;
    let f = disputed(Some(timeout));
    assert_eq!(f.client.dispute_unlocks_at(), Some(GRACE_ENDS_AT));
}

#[test]
fn grace_period_refund_opens_exactly_at_dispute_unlocks_at() {
    let f = disputed(None);
    let unlocks_at = f.client.dispute_unlocks_at().unwrap();

    f.env.ledger().with_mut(|l| l.timestamp = unlocks_at - 1);
    assert_eq!(
        f.client.try_refund(&f.outsider),
        Err(Ok(Error::DeadlineNotReached))
    );

    f.env.ledger().with_mut(|l| l.timestamp = unlocks_at);
    f.client.refund(&f.outsider);
    assert_eq!(f.client.state(), State::Refunded);
}
