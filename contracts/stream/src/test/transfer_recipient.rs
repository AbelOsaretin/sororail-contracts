use super::*;

#[test]
fn transfer_recipient_rejects_the_stream_sender() {
    let f = Fixture::new(true);

    assert_eq!(
        f.client.try_transfer_recipient(&f.sender),
        Err(Ok(Error::IdenticalParties))
    );
    assert_eq!(
        f.client.parties(),
        (f.sender.clone(), f.recipient.clone()),
        "a rejected transfer must leave the parties unchanged"
    );
}

#[test]
fn transfer_recipient_rejects_the_stream_contract() {
    let f = Fixture::new(true);
    let contract = f.client.address.clone();

    assert_eq!(
        f.client.try_transfer_recipient(&contract),
        Err(Ok(Error::IdenticalParties))
    );
    assert_eq!(
        f.client.parties(),
        (f.sender.clone(), f.recipient.clone()),
        "a rejected transfer must leave the parties unchanged"
    );
}
