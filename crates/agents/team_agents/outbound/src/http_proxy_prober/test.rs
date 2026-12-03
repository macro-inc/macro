use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use team_agents_core::browser_network::ProxySecret;

/// A stand-in proxy (or gateway) on a local port that answers every
/// request with `status_line` itself, as a proxy that can't reach the
/// target does.
async fn stand_in_proxy(status_line: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0_u8; 4096];
            let _ = socket.read(&mut request).await.unwrap();
            let response =
                format!("HTTP/1.1 {status_line}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    port
}

fn upstream(port: u16) -> ProxyUpstream {
    ProxyUpstream {
        scheme: ProxyScheme::Http,
        host: "127.0.0.1".parse().unwrap(),
        port: std::num::NonZeroU16::new(port).unwrap(),
        username: ProxySecret::new("pool-user".to_owned()),
        password: ProxySecret::new("pw".to_owned()),
    }
}

fn prober(gateway: &str) -> HttpProxyProber {
    HttpProxyProber {
        gateway: Url::parse(gateway).unwrap(),
        direct: reqwest::Client::new(),
    }
}

#[tokio::test]
async fn a_proxy_answering_with_its_own_failure_fails_and_any_gateway_answer_passes() {
    // A gateway that answers directly: a failure through the proxy is the
    // proxy's.
    let gateway = stand_in_proxy("200 OK").await;
    let prober = prober(&format!("http://127.0.0.1:{gateway}/"));

    for status_line in [
        "502 Bad Gateway",
        "503 Service Unavailable",
        "504 Gateway Timeout",
        "407 Proxy Authentication Required",
    ] {
        let port = stand_in_proxy(status_line).await;
        assert_eq!(
            prober.probe(&upstream(port)).await,
            ProbeVerdict::Failed,
            "{status_line}"
        );
    }

    for status_line in ["200 OK", "404 Not Found"] {
        let port = stand_in_proxy(status_line).await;
        assert_eq!(
            prober.probe(&upstream(port)).await,
            ProbeVerdict::Passed,
            "{status_line}"
        );
    }
}

#[tokio::test]
async fn a_failure_while_the_gateway_is_down_for_everyone_is_inconclusive() {
    let prober = prober("http://gateway.invalid/");
    let port = stand_in_proxy("502 Bad Gateway").await;
    assert_eq!(
        prober.probe(&upstream(port)).await,
        ProbeVerdict::Inconclusive
    );
}
