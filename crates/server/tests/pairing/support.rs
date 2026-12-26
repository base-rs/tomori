// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the pairing suite's tests share: a server that pairs, and its status page read with a cookie.
use std::sync::mpsc::channel;

use tomori_server::test_support::TestServer;

use crate::shared::pairing::fingerprint;

/// A server that admits by tokens, with visitors if `visitors`, and pairs, with its pairing handle.
pub fn pairing_server(
    visitors: bool,
    configure: impl FnOnce(tomori_server::Server) -> tomori_server::Server + Send + 'static,
) -> (TestServer, tomori_server::Pairing) {
    let (sender, receiver) = channel();
    let server = TestServer::with_tokens(visitors, move |server| {
        let server = configure(
            server
                .with_pairing(fingerprint())
                .with_tokens_over_plain_http_for_tests(),
        );
        sender.send(server.pairing()).unwrap();
        server
    });
    (server, receiver.recv().unwrap())
}

/// Get `path` with `cookie`, returning the whole response.
pub fn get(server: &TestServer, path: &str, cookie: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(server.address).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: tomori\r\nConnection: close\r\nCookie: {cookie}\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}
