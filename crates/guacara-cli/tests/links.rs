//! The two links share no protocol name, so a key granted one link's streams opens nothing on the other.
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use guacara_browser::message::{LOGINS, PAIR};
use guacara_link::Protocol;

#[test]
fn no_protocol_name_is_spoken_on_both_links() {
    let browser = [LOGINS, PAIR];
    for protocol in Protocol::ALL {
        let name = protocol.name();
        assert!(!browser.contains(&name), "{name} is on both links");
    }
}
