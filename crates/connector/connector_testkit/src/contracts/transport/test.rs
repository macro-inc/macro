use std::sync::Arc;

use super::*;
use crate::vendor::{FakeVendor, Profile};
use crate::{Canaries, ManualClock};

#[tokio::test]
async fn fake_vendor_passes_the_transport_contract() {
    let ok = Url::parse("https://site.example.com/ok").unwrap();
    let redirecting = Url::parse("https://site.example.com/moved").unwrap();
    let ok_body = Bytes::from_static(b"hello from the vendor");
    let site = Profile::site("site")
        .serve(&ok, 200, &[("content-type", "text/plain")], ok_body.clone())
        .serve(&redirecting, 302, &[("location", ok.as_str())], "");
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), Canaries::new(1));
    vendor.install(
        site,
        &Url::parse("https://connect.macro.com/v1/oauth/callback").unwrap(),
    );
    let env = TransportEnv {
        ok,
        ok_body,
        redirecting,
        private: TransportEnv::private_addresses(),
    };
    transport(&vendor, &env).await;
    assert_eq!(
        vendor.strays().len(),
        2 * env.private.len(),
        "every private address was refused as a stray, nothing else"
    );
}

#[test]
fn private_addresses_cover_every_family_named() {
    let hosts: Vec<String> = TransportEnv::private_addresses()
        .iter()
        .map(|u| u.host_str().unwrap().to_owned())
        .collect();
    for want in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "0.0.0.0",
        "[::1]",
        "[fd00::1]",
    ] {
        assert!(hosts.iter().any(|h| h == want), "{want} missing");
    }
}
