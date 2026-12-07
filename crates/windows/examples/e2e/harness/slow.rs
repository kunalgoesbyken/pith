use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

const CHUNK: usize = 16 * 1024;
const HEADER_END: &[u8] = b"\r\n\r\n";
const ALLOWED: &[u8] = b"HTTP/1.1 200 Connection Established\r\n\r\n";
const PROXY_VARIABLES: [&str; 2] = ["HTTPS_PROXY", "ALL_PROXY"];

fn target_of(request: &[u8]) -> Option<String> {
    let line = request.split(|byte| *byte == b'\r').next()?;
    let line = std::str::from_utf8(line).ok()?;
    let mut words = line.split_whitespace();
    (words.next()? == "CONNECT").then(|| words.next().map(str::to_string))?
}

fn read_request(client: &mut TcpStream) -> Option<Vec<u8>> {
    let mut request = Vec::new();
    let mut byte = [0u8; 1];
    while !request.ends_with(HEADER_END) {
        client.read_exact(&mut byte).ok()?;
        request.push(byte[0]);
    }
    Some(request)
}

fn throttled(mut from: TcpStream, mut to: TcpStream, pause: Duration) {
    let mut buffer = vec![0u8; CHUNK];
    while let Ok(read) = from.read(&mut buffer) {
        if read == 0 || to.write_all(&buffer[..read]).is_err() {
            return;
        }
        std::thread::sleep(pause);
    }
}

fn tunnel(mut client: TcpStream, bytes_per_second: usize) {
    let Some(request) = read_request(&mut client) else {
        return;
    };
    let Some(server) = target_of(&request).and_then(|target| TcpStream::connect(target).ok())
    else {
        return;
    };
    if client.write_all(ALLOWED).is_err() {
        return;
    }
    let (Ok(upstream), Ok(downstream)) = (client.try_clone(), server.try_clone()) else {
        return;
    };
    let pause = Duration::from_secs_f64(CHUNK as f64 / bytes_per_second as f64);
    std::thread::spawn(move || throttled(server, upstream, pause));
    throttled(client, downstream, Duration::ZERO);
}

pub(crate) fn slow_network(bytes_per_second: usize) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("slow proxy");
    let url = format!("http://{}", listener.local_addr().expect("proxy address"));
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            std::thread::spawn(move || tunnel(client, bytes_per_second));
        }
    });
    for name in PROXY_VARIABLES {
        unsafe { std::env::set_var(name, &url) };
    }
}

pub(crate) fn normal_network() {
    for name in PROXY_VARIABLES {
        unsafe { std::env::remove_var(name) };
    }
}
