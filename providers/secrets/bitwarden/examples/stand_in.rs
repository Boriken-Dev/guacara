//! The tests' stand-in server over HTTP on 127.0.0.1, for a client that is no Rust: `cargo run --example stand_in` prints
//! its address and what opens its one account, as JSON, and answers until its standard input ends. With the argument
//! `two-step` the account asks for a code too.
#![allow(
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::field_reassign_with_default,
    clippy::err_expect
)]

#[path = "../tests/support/mod.rs"]
mod support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use guacara_api::guatiao::Buffer;
use guacara_api::guatiao::FromValue;
use guacara_api::{Fetch, Fetched, Header, Host};
use support::{EMAIL, ITEM_PASSWORD, MASTER, SERVER, Server, TWO_STEP_CODE};

fn main() -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    println!(
        r#"{{"server":"http://{}","email":"{EMAIL}","master":"{MASTER}","password":"{ITEM_PASSWORD}","code":"{TWO_STEP_CODE}"}}"#,
        listener.local_addr()?
    );
    let server = Arc::new(Server::new());
    if std::env::args().any(|argument| argument == "two-step") {
        server.ask_two_step();
    }
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let server = Arc::clone(&server);
            std::thread::spawn(move || {
                let _ = answer(&server, stream);
            });
        }
    });
    std::io::copy(&mut std::io::stdin(), &mut std::io::sink())?;
    Ok(())
}

/// One request, one answer, and the connection ends.
fn answer(server: &Server, stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else {
        return Ok(());
    };
    let mut fetch = Fetch::new(method, format!("{SERVER}{path}"));
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().unwrap_or_default();
        }
        fetch.headers.push(Header::new(name, value));
    }
    if length > 0 {
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        fetch.body = Some(Buffer::new(&body).into());
    }
    let fetched = server
        .fetch(fetch)
        .ok()
        .and_then(|value| Fetched::from_value(&value).ok());
    let mut stream = reader.into_inner();
    let (status, body) = fetched.map_or((502, Vec::new()), |fetched| {
        (fetched.status, fetched.body.expose().as_ref().to_vec())
    });
    write!(
        stream,
        "HTTP/1.1 {status} -\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}
