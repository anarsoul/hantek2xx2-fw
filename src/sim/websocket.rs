//! WebSocket (RFC 6455) on the port of `src/sim/usb.rs`, for a program that
//! runs in a web browser: it cannot open a TCP port. Only what that takes:
//! the bytes of the messages are those of the serial port, however they are
//! divided into messages.
//!
//! A browser may let any page of the web connect to this computer, and
//! tells in `Origin` where the page is from. Only those of this computer,
//! of OpenOSC Panel and of `--origin` are taken, so that no other one can
//! operate the virtual device. A page can also send other requests than that
//! of a WebSocket, with commands in them: all of those are refused.

use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// A browser sends its request as soon as it is connected. A program that
/// has sent nothing by then is one for the plain port, and may be waiting
/// for the console output.
const FIRST_BYTES: Duration = Duration::from_millis(200);
/// For the whole request.
const REQUEST: Duration = Duration::from_secs(2);
const REQUEST_SIZE: usize = 8192;
/// What a request of a browser can begin with. At most 8 bytes each.
const METHODS: [&[u8]; 7] = [
    b"GET ",
    b"POST ",
    b"HEAD ",
    b"OPTIONS ",
    b"PUT ",
    b"PATCH ",
    b"DELETE ",
];
/// Where OpenOSC Panel is (https://fyfar.github.io/openosc-panel/). An
/// origin has no path: the other pages of its author are taken too.
const PANEL: &str = "https://fyfar.github.io";
/// The longest message part that is taken. A line of SCPI has 128 bytes.
const PAYLOAD: u64 = 1 << 20;

const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// Finds out whether a web browser has connected, and answers its request.
/// `false` is a program for the plain port: nothing was read from it. An
/// error is a request that was refused. `origins` are those of `--origin`.
pub fn accept(stream: &mut TcpStream, origins: &[String]) -> io::Result<bool> {
    let taken = is_request(stream, Some(FIRST_BYTES))?;
    if taken {
        let request = read_request(stream)?;
        match answer(&request, origins) {
            Ok(reply) => stream.write_all(reply.as_bytes())?,
            Err((status, why)) => {
                let length = why.len() + 1;
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\n\
                     Content-Length: {length}\r\nConnection: close\r\n\r\n{why}\n"
                )?;
                return Err(io::Error::other(why));
            }
        }
    }
    stream.set_read_timeout(None)?;
    Ok(taken)
}

fn is_timeout(e: &io::Error) -> bool {
    // Which of the two it is depends on the system.
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// The first bytes are those of a request. No SCPI command begins so. Waits
/// `patience` for them, or until they come or the connection ends.
pub fn is_request(stream: &TcpStream, patience: Option<Duration>) -> io::Result<bool> {
    let mut first = [0; 8];
    stream.set_read_timeout(patience)?;
    let mut n = match stream.peek(&mut first) {
        Err(e) if is_timeout(&e) => return Ok(false),
        n => n?,
    };
    let end = Instant::now() + FIRST_BYTES;
    loop {
        let first_bytes = &first[..n];
        if METHODS.iter().any(|m| first_bytes.starts_with(m)) {
            return Ok(true);
        }
        let begun = n > 0 && METHODS.iter().any(|m| m.starts_with(first_bytes));
        if !begun || Instant::now() >= end {
            return Ok(false);
        }
        // The rest of it is on its way.
        std::thread::sleep(Duration::from_millis(1));
        n = stream.peek(&mut first)?;
    }
}

/// The request up to the empty line. For a WebSocket, the browser sends
/// nothing after it before it has the answer. What another request has there
/// is dropped.
fn read_request(stream: &mut TcpStream) -> io::Result<String> {
    let end = Instant::now() + REQUEST;
    let mut request = Vec::new();
    let mut bytes = [0; 1024];
    let length = loop {
        if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || request.len() > REQUEST_SIZE {
            return Err(io::Error::other("a request that does not end"));
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(&mut bytes) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(n) => request.extend_from_slice(&bytes[..n]),
            Err(e) if is_timeout(&e) => {}
            Err(e) => return Err(e),
        }
    };
    request.truncate(length);
    String::from_utf8(request).map_err(io::Error::other)
}

/// The answer to a request, or the status and the reason to refuse it.
fn answer(request: &str, origins: &[String]) -> Result<String, (&'static str, &'static str)> {
    let header = |name: &str| {
        request.lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    };
    let upgrade = header("Upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if !request.starts_with("GET ") || !upgrade {
        return Err((
            "426 Upgrade Required\r\nUpgrade: websocket",
            "This port takes SCPI commands, also as a WebSocket. It has no web page.",
        ));
    }
    // A program that is not a browser sends no origin. It could use the
    // plain port as well.
    if header("Origin").is_some_and(|origin| !is_allowed(origin, origins)) {
        return Err((
            "403 Forbidden",
            "Web pages from there may not connect. See --origin in --help.",
        ));
    }
    if header("Sec-WebSocket-Version") != Some("13") {
        return Err((
            "426 Upgrade Required\r\nSec-WebSocket-Version: 13",
            "Only version 13 of WebSocket is supported.",
        ));
    }
    let key = header("Sec-WebSocket-Key").ok_or(("400 Bad Request", "The request has no key."))?;
    Ok(format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept_key(key)
    ))
}

/// Not `null` unless it was asked for, which a page from a file has: any
/// page of the web can have it too, in a frame.
fn is_allowed(origin: &str, origins: &[String]) -> bool {
    is_local(origin) || origin == PANEL || origins.iter().any(|o| o.trim_end_matches('/') == origin)
}

/// A page that a server on this computer sent.
fn is_local(origin: &str) -> bool {
    let Some((_, host)) = origin.split_once("://") else {
        return false;
    };
    // The port, after the `]` of an IPv6 address.
    let host = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    ["localhost", "127.0.0.1", "[::1]"].contains(&host)
}

/// What shows that the request was understood (RFC 6455, 4.2.2).
fn accept_key(key: &str) -> String {
    base64(&sha1(
        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
    ))
}

/// SHA-1 (RFC 3174). The handshake asks for it; it protects nothing here.
fn sha1(message: &[u8]) -> [u8; 20] {
    let mut state = [
        0x67452301u32,
        0xefcdab89,
        0x98badcfe,
        0x10325476,
        0xc3d2e1f0,
    ];
    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend((message.len() as u64 * 8).to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (word, bytes) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for t in 16..80 {
            w[t] = (w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (t, word) in w.into_iter().enumerate() {
            let (f, k) = match t / 20 {
                0 => ((b & c) | (!b & d), 0x5a827999),
                1 => (b ^ c ^ d, 0x6ed9eba1),
                2 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(word)
                .wrapping_add(k);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (sum, word) in state.iter_mut().zip([a, b, c, d, e]) {
            *sum = sum.wrapping_add(word);
        }
    }
    let mut digest = [0; 20];
    for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    digest
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let bits = group
            .iter()
            .chain(&[0, 0])
            .take(3)
            .fold(0, |bits, &b| bits << 8 | usize::from(b));
        for i in 0..4 {
            text.push(if i <= group.len() {
                DIGITS[bits >> (18 - 6 * i) & 63].into()
            } else {
                '='
            });
        }
    }
    text
}

/// A frame to the browser.
fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    // The only or the last part of its message.
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        n @ 0..126 => frame.push(n as u8),
        n @ 126..0x10000 => {
            frame.push(126);
            frame.extend((n as u16).to_be_bytes());
        }
        n => {
            frame.push(127);
            frame.extend((n as u64).to_be_bytes());
        }
    }
    frame.extend(payload);
    frame
}

/// Bytes of the port as a message.
pub fn message(bytes: &[u8]) -> Vec<u8> {
    frame(BINARY, bytes)
}

/// What came from the browser.
#[derive(Debug, PartialEq)]
pub enum Received {
    Bytes(Vec<u8>),
    /// A frame to send back.
    Answer(Vec<u8>),
    /// The browser closes the connection. The frame is the answer to it.
    Close(Vec<u8>),
    Nothing,
}

/// Waits for the next frame.
pub fn receive(from: &mut impl Read) -> io::Result<Received> {
    let mut head = [0; 2];
    from.read_exact(&mut head)?;
    let length = match head[1] & 0x7f {
        126 => {
            let mut length = [0; 2];
            from.read_exact(&mut length)?;
            u16::from_be_bytes(length).into()
        }
        127 => {
            let mut length = [0; 8];
            from.read_exact(&mut length)?;
            u64::from_be_bytes(length)
        }
        n => n.into(),
    };
    // A browser masks everything it sends.
    if head[1] & 0x80 == 0 || length > PAYLOAD {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut mask = [0; 4];
    from.read_exact(&mut mask)?;
    let mut payload = vec![0; length as usize];
    from.read_exact(&mut payload)?;
    for (byte, mask) in payload.iter_mut().zip(mask.iter().cycle()) {
        *byte ^= mask;
    }
    Ok(match head[0] & 0x0f {
        // 0 is the next part of a message.
        0..=BINARY => Received::Bytes(payload),
        // With the reason that came.
        CLOSE => Received::Close(frame(CLOSE, &payload)),
        PING => Received::Answer(frame(PONG, &payload)),
        _ => Received::Nothing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUEST: &str = "GET /scpi HTTP/1.1\r\nHost: 127.0.0.1:5025\r\n\
        Connection: keep-alive, Upgrade\r\nupgrade: WebSocket\r\nOrigin: ORIGIN\r\n\
        Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n";

    #[test]
    fn digests() {
        let hex = |d: [u8; 20]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        // Two blocks.
        assert_eq!(
            hex(sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        assert_eq!(
            ["", "f", "fo", "foo", "foob"].map(|s| base64(s.as_bytes())),
            ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]
        );
    }

    #[test]
    fn handshake() {
        // The example of RFC 6455, 1.3.
        let reply = answer(&REQUEST.replace("ORIGIN", "http://localhost:5173"), &[]).unwrap();
        assert!(reply.starts_with("HTTP/1.1 101 "));
        assert!(reply.contains("\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"));
        assert!(answer(&REQUEST.replace("Origin: ORIGIN\r\n", ""), &[]).is_ok());

        let status = |request: String| answer(&request, &[]).unwrap_err().0;
        assert!(status(REQUEST.replace("ORIGIN", "https://example.com")).starts_with("403"));
        assert!(status("GET / HTTP/1.1\r\nHost: localhost\r\n\r\n".into()).starts_with("426"));
        let local = REQUEST.replace("ORIGIN", "http://localhost");
        assert!(status(local.replace("GET ", "POST ")).starts_with("426"));
        assert!(status(local.replace(": 13", ": 8")).starts_with("426"));
        assert!(status(local.replace("Sec-WebSocket-Key", "X")).starts_with("400"));
    }

    #[test]
    fn origins() {
        for origin in [
            "http://localhost",
            "http://localhost:5173",
            "https://127.0.0.1:8443",
            "http://[::1]",
            "http://[::1]:80",
        ] {
            assert!(is_local(origin), "{origin}");
        }
        for origin in [
            "null",
            "",
            "https://example.com",
            "http://localhost.example.com",
            "http://example.com:5173",
            "http://localhost:80.example.com",
            "http://127.0.0.1.example.com",
            "http://192.168.1.2",
            "http://user@localhost",
        ] {
            assert!(!is_allowed(origin, &[]), "{origin}");
        }
        assert!(is_allowed("https://fyfar.github.io", &[]));
        let given = ["https://example.com/".to_string(), "null".to_string()];
        assert!(is_allowed("https://example.com", &given) && is_allowed("null", &given));
        assert!(!is_allowed("https://example.org", &given));
    }

    /// As a browser sends it.
    fn masked(opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = frame(opcode, payload);
        let mask = [1, 2, 3, 250];
        let at = bytes.len() - payload.len();
        bytes[1] |= 0x80;
        for (byte, mask) in bytes[at..].iter_mut().zip(mask.iter().cycle()) {
            *byte ^= mask;
        }
        bytes.splice(at..at, mask);
        bytes
    }

    #[test]
    fn frames() {
        for length in [0, 5, 125, 126, 0xffff, 0x10000] {
            let payload: Vec<u8> = (0..length).map(|i| i as u8).collect();
            assert_eq!(
                receive(&mut &masked(BINARY, &payload)[..]).unwrap(),
                Received::Bytes(payload)
            );
        }
        assert_eq!(frame(BINARY, &[7; 300])[..5], [0x82, 126, 1, 44, 7]);
        assert_eq!(
            receive(&mut &masked(1, b"*IDN?\n")[..]).unwrap(),
            Received::Bytes(b"*IDN?\n".into())
        );
        assert_eq!(
            receive(&mut &masked(PING, b"x")[..]).unwrap(),
            Received::Answer(vec![0x8a, 1, b'x'])
        );
        assert_eq!(
            receive(&mut &masked(PONG, b"x")[..]).unwrap(),
            Received::Nothing
        );
        assert_eq!(
            receive(&mut &masked(CLOSE, &[3, 232])[..]).unwrap(),
            Received::Close(vec![0x88, 2, 3, 232])
        );
        // Not masked, too long, and cut off.
        for bytes in [
            &frame(BINARY, b"x")[..],
            &[0x82, 0xff, 1, 0, 0, 0, 0, 0, 0, 0],
            &masked(BINARY, b"xyz")[..7],
        ] {
            assert!(receive(&mut &bytes[..]).is_err());
        }
    }
}
