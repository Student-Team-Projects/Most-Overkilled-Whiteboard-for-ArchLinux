//! Random session codes offered to headless and window clients.

use wb_backend::config::{SESSION_CODE_ALPHABET, SESSION_CODE_GROUP_LEN, SESSION_CODE_GROUPS};
use wb_backend::session::StartChoice;

#[test]
fn random_code_offers_dash_separated_groups() {
    let code = StartChoice::random_code().expect("random code");
    let groups: Vec<&str> = code.split('-').collect();
    assert_eq!(groups.len(), SESSION_CODE_GROUPS);
    for group in groups {
        assert_eq!(group.len(), SESSION_CODE_GROUP_LEN);
        assert!(
            group
                .bytes()
                .all(|byte| SESSION_CODE_ALPHABET.contains(&byte))
        );
    }
}

#[test]
fn two_offered_codes_differ() {
    assert_ne!(
        StartChoice::random_code().expect("first"),
        StartChoice::random_code().expect("second")
    );
}
