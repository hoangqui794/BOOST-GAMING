//! Changes DNS for real, next to a real VPN. That needs administrator rights and alters the PC, so
//! `.github/scripts/test-vpn-dns.ps1` connects a VPN on GitHub Actions and runs this there.
#![cfg(windows)]

use std::path::Path;
use std::process::Command;

use zapboost_lib::adapters::Adapters;
use zapboost_lib::dns::AutoDns;
use zapboost_lib::models::DnsPreset;
use zapboost_lib::rollback::RollbackStore;
use zapboost_lib::{network, undo};

/// The DNS servers of an adapter according to Windows itself.
fn dns_of(adapter: &str) -> String {
    let query = format!(
        "(Get-DnsClientServerAddress -InterfaceAlias '{adapter}' -AddressFamily IPv4).ServerAddresses -join ','"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()
        .expect("PowerShell starts");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
#[ignore = "changes the DNS servers of the PC it runs on"]
fn a_dns_choice_leaves_the_vpn_alone() {
    let vpn = std::env::var("ZAPBOOST_TEST_VPN").expect("the name of the VPN adapter");
    let vpn_dns = dns_of(&vpn);
    assert!(!vpn_dns.is_empty(), "the VPN brings its own DNS");

    let adapters = Adapters::read();
    assert!(adapters.vpn_in_use());
    assert!(adapters.is_virtual(&vpn));
    let before: Vec<(String, String)> = adapters
        .own()
        .iter()
        .map(|card| (card.name.clone(), dns_of(&card.name)))
        .collect();
    println!("cards: {before:?}, VPN: {vpn_dns}");
    assert!(!before.is_empty());

    let store = RollbackStore::open(Path::new(":memory:")).expect("store");
    let automatic = AutoDns::new(&store).check(&store).expect("check");
    assert!(automatic.message.contains("VPN"), "{}", automatic.message);
    assert!(store.list_active().expect("entries").is_empty());

    let result = network::apply_dns_preset(DnsPreset::Google, &store).expect("DNS changes");
    let changed: Vec<String> = before.iter().map(|(name, _)| dns_of(name)).collect();
    let vpn_during = dns_of(&vpn);
    for entry in store.list_active().expect("entries") {
        undo::restore_entry(&entry).expect("undo");
        store.mark_restored(entry.id).expect("close the entry");
    }
    println!("{} -> {changed:?}, VPN: {vpn_during}", result.message);
    assert!(changed.iter().all(|dns| dns == "8.8.8.8,8.8.4.4"));
    assert_eq!(vpn_during, vpn_dns);
    for (name, dns) in &before {
        assert_eq!(&dns_of(name), dns, "{name} is back to its own DNS");
    }

    // What v0.8.0 left on a VPN adapter.
    let choice = DnsPreset::Cloudflare;
    store
        .record_snapshot("network_dns", &vpn, &vpn_dns, choice.label())
        .expect("entry");
    network::restore_adapter_dns(&vpn, "1.1.1.1,1.0.0.1").expect("DNS changes");
    assert_eq!(dns_of(&vpn), "1.1.1.1,1.0.0.1");
    network::release_virtual_adapters(&store);
    assert_eq!(dns_of(&vpn), vpn_dns);
    assert!(store.list_active().expect("entries").is_empty());
}
