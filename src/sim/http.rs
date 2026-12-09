//! `async.httpGet` backend: plain HTTP GET to 127.0.0.1 only, like the game.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Response body Stormworks passes to `httpReply` when nothing is listening on the port
/// (stormworks.fandom.com "Exploring the Stormworks Lua API").
pub const CONNECTION_REFUSED: &str = "connect(): Connection refused";

#[derive(Clone, Debug, PartialEq)]
pub struct HttpRequest {
    /// The port exactly as the script passed it (handed back to `httpReply`).
    pub port: f64,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub port: f64,
    pub request: String,
    pub body: String,
}

pub struct HttpClient {
    tx: Sender<HttpResponse>,
    rx: Receiver<HttpResponse>,
    pub timeout: Duration,
}

impl Default for HttpClient {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            timeout: Duration::from_secs(5),
        }
    }
}

impl HttpClient {
    /// Start a request in the background. With `allowed == false` no connection is made and the
    /// script gets the same reply it would get if no server was running.
    pub fn send(&self, req: HttpRequest, allowed: bool) {
        let tx = self.tx.clone();
        if !allowed {
            let _ = tx.send(HttpResponse {
                port: req.port,
                request: req.path,
                body: CONNECTION_REFUSED.into(),
            });
            return;
        }
        let timeout = self.timeout;
        std::thread::spawn(move || {
            let body = get(req.port, &req.path, timeout);
            let _ = tx.send(HttpResponse {
                port: req.port,
                request: req.path,
                body,
            });
        });
    }

    pub fn poll(&self) -> Vec<HttpResponse> {
        self.rx.try_iter().collect()
    }
}

fn get(port: f64, path: &str, timeout: Duration) -> String {
    if !(1.0..=65535.0).contains(&port) {
        return CONNECTION_REFUSED.into();
    }
    let addr = SocketAddr::from(([127, 0, 0, 1], port as u16));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, timeout) else {
        return CONNECTION_REFUSED.into();
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    // HTTP/1.0 so servers answer without chunked encoding and close the connection.
    let request = format!(
        "GET {path} HTTP/1.0\r\nHost: localhost:{}\r\nConnection: close\r\n\r\n",
        port as u16
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return CONNECTION_REFUSED.into();
    }
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let body_start = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
        .unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[body_start..]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn refused_when_nothing_listens() {
        // Bind then drop to find a port that is (very likely) closed.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert_eq!(
            get(port as f64, "/x", Duration::from_secs(1)),
            CONNECTION_REFUSED
        );
        assert_eq!(get(0.0, "/x", Duration::from_secs(1)), CONNECTION_REFUSED);
    }

    #[test]
    fn reads_body_from_local_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            s.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nhello")
                .unwrap();
            req
        });
        assert_eq!(
            get(port as f64, "/ping?a=1", Duration::from_secs(2)),
            "hello"
        );
        assert!(server.join().unwrap().starts_with("GET /ping?a=1 HTTP/1.0"));
    }

    #[test]
    fn disabled_replies_refused() {
        let c = HttpClient::default();
        c.send(
            HttpRequest {
                port: 80.0,
                path: "/a".into(),
            },
            false,
        );
        let r = c.poll();
        assert_eq!(
            r,
            vec![HttpResponse {
                port: 80.0,
                request: "/a".into(),
                body: CONNECTION_REFUSED.into()
            }]
        );
    }
}
