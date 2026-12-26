//! The providers linked in behind a feature are offered by the registry as loaded ones are. Nothing here builds an
//! instance of a provider over a person's own store.

use guacara::{Guacara, Settings};

#[test]
fn the_providers_linked_in_are_offered_and_available() {
    let guacara = Guacara::builder()
        .settings(Settings::default())
        .build()
        .expect("builds");
    let offered: Vec<_> = guacara
        .providers()
        .into_iter()
        .filter(|entry| entry.available)
        .map(|entry| entry.id)
        .collect();
    #[cfg(feature = "system")]
    assert!(offered.iter().any(|id| id == "system"), "{offered:?}");
    #[cfg(feature = "bitwarden")]
    assert!(offered.iter().any(|id| id == "bitwarden"), "{offered:?}");
    #[cfg(feature = "file")]
    assert!(offered.iter().any(|id| id == "file"), "{offered:?}");
    assert!(guacara.report().is_clean(), "{:?}", guacara.report());
}
