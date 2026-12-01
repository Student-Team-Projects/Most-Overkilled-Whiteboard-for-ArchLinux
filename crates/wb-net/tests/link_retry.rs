//! Private timing policy: deterministic clock inputs, independent expected deadlines.
use super::retry::Retry;
use wb_core::Time;

const DOWN: Time = Time(0);
const FIRST: Time = Time(1_000);
const BEFORE_FIRST: Time = Time(999);
const RETRIES: [u64; 7] = [1_000, 3_000, 7_000, 15_000, 31_000, 61_000, 91_000];
const BEFORE_EXPIRY: Time = Time(119_999);
const EXPIRY: Time = Time(120_000);
const LATER_DOWN: Time = Time(4_000);
const BEFORE_RESET: Time = Time(4_999);
const RESET_FIRST: Time = Time(5_000);

#[test]
fn reconnect_starts_at_one_second_and_backoff_caps_at_thirty_seconds() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    assert!(!retry.due(BEFORE_FIRST));
    for due in RETRIES {
        assert!(!retry.due(Time(due - 1)), "retry too early before {due}");
        assert!(retry.due(Time(due)), "retry missing at {due}");
    }
}

#[test]
fn repeated_failure_does_not_restart_backoff_or_expiry() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    retry.down(BEFORE_FIRST);
    assert!(retry.due(FIRST));
    retry.down(BEFORE_EXPIRY);
    assert!(!retry.expired(BEFORE_EXPIRY));
    assert!(retry.expired(EXPIRY));
}

#[test]
fn peer_is_forgotten_after_two_minutes_without_contact() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    assert!(!retry.expired(BEFORE_EXPIRY));
    assert!(retry.expired(EXPIRY));
}

#[test]
fn reconnect_resets_backoff_and_live_peer_never_expires() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    assert!(retry.due(FIRST));
    retry.up();
    assert!(!retry.expired(EXPIRY));
    assert!(!retry.due(EXPIRY));
    retry.down(LATER_DOWN);
    assert!(!retry.due(BEFORE_RESET));
    assert!(retry.due(RESET_FIRST));
    assert!(!retry.expired(DOWN));
}

// R2 private-item exception: verifies the adapter submits the public provider-key bytes unchanged.
#[test]
fn kademlia_record_key_is_the_rendezvous_provider_hash() {
    let code = crate::rendezvous::SessionCode::new("abc").unwrap();
    let provider = crate::rendezvous::ProviderKey::derive(&code);
    let record_key = super::dht_key(&provider);
    assert_eq!(record_key.as_ref(), provider.as_bytes());
}
