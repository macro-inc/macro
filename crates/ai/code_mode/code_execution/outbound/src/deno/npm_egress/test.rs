use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A proxy tunnelling to a local echo server, and its address.
async fn proxy() -> (NpmEgress, String) {
    let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let destination = upstream.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        let (mut stream, _) = upstream.accept().await.unwrap();
        let mut buffer = [0; 5];
        stream.read_exact(&mut buffer).await.unwrap();
        stream.write_all(&buffer).await.unwrap();
    });
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    (
        NpmEgress::start_to(EgressListener::Tcp(listener), destination),
        address,
    )
}

async fn connect_to(address: &str, target: &str) -> (TcpStream, String) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0; 1];
        if stream.read(&mut byte).await.unwrap() == 0 {
            break;
        }
        head.push(byte[0]);
    }
    (stream, String::from_utf8_lossy(&head).into_owned())
}

#[tokio::test]
async fn tunnels_only_to_the_npm_registry() {
    let (egress, address) = proxy().await;
    let (_, refused) = connect_to(&address, "example.com:443").await;
    assert!(refused.starts_with("HTTP/1.1 403"), "{refused}");
    let (_, refused) = connect_to(&address, "registry.npmjs.org:80").await;
    assert!(refused.starts_with("HTTP/1.1 403"), "{refused}");

    let (mut stream, head) = connect_to(&address, NPM_REGISTRY).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    stream.write_all(b"hello").await.unwrap();
    let mut echoed = [0; 5];
    stream.read_exact(&mut echoed).await.unwrap();
    assert_eq!(&echoed, b"hello");
    egress.stop().await;
}
