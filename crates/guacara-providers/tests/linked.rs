//! The providers built in are offered by the registry as loaded ones are, in the order they are listed. Nothing here
//! builds an instance of a provider over a person's own store.

use guacara::Guacara;

#[test]
fn the_providers_built_in_are_offered_in_order_and_available() {
    let guacara = Guacara::builder()
        .libraries(guacara_providers::all())
        .build()
        .expect("builds");
    let offered: Vec<_> = guacara
        .providers()
        .into_iter()
        .filter(|entry| entry.available)
        .map(|entry| entry.id)
        .collect();
    let built: Vec<&str> = [
        (cfg!(feature = "file"), "file"),
        (cfg!(feature = "system"), "system"),
        (cfg!(feature = "bitwarden"), "bitwarden"),
        (cfg!(feature = "remote"), "remote"),
        (cfg!(feature = "temporary"), "temporary"),
        (cfg!(feature = "memory"), "guacara_secrets_memory"),
    ]
    .into_iter()
    .filter_map(|(there, id)| there.then_some(id))
    .collect();
    assert_eq!(offered, built);
    assert!(guacara.report().is_clean(), "{:?}", guacara.report());
}
