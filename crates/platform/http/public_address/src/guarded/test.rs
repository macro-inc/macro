use super::*;

#[test]
fn ip_literal_hosts_are_checked_directly() {
    for refused in [
        "http://127.0.0.1:8080/mcp",
        "https://169.254.169.254/latest/meta-data",
        "https://[::ffff:10.0.0.1]/mcp",
        "https://[fd00:ec2::254]/",
    ] {
        assert!(
            check_url(AddressPolicy::PublicOnly, &Url::parse(refused).unwrap()).is_err(),
            "{refused}"
        );
    }
    for allowed in ["https://8.8.8.8/mcp", "https://mcp.example.com/mcp"] {
        assert!(check_url(AddressPolicy::PublicOnly, &Url::parse(allowed).unwrap()).is_ok());
    }
    assert!(
        check_url(
            AddressPolicy::AnyAddress,
            &Url::parse("http://127.0.0.1:8080/mcp").unwrap()
        )
        .is_ok()
    );
}

/// A name answering one public and one private address is refused whole, so
/// a second answer cannot slip an internal target in beside a public one.
#[test]
fn an_answer_with_any_refused_address_is_refused_whole() {
    let public: SocketAddr = "8.8.8.8:0".parse().unwrap();
    let private: SocketAddr = "10.0.0.1:0".parse().unwrap();
    let mapped: SocketAddr = "[::ffff:127.0.0.1]:0".parse().unwrap();
    let policy = AddressPolicy::PublicOnly;

    assert_eq!(
        screen(policy, "a.test", vec![public]).unwrap(),
        vec![public]
    );
    assert!(screen(policy, "a.test", vec![public, private]).is_err());
    assert!(screen(policy, "a.test", vec![mapped, public]).is_err());
    assert_eq!(
        screen(AddressPolicy::AnyAddress, "a.test", vec![public, private]).unwrap(),
        vec![public, private]
    );
}
