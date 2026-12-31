//! Shows the phone app in the PC browser, only on this machine, without any Android:
//!
//!     cargo run --bin preview -- <test data folder> [port] [language]
//!
//! The screens are the same as in the APK and are read from `ui/` every time, so just
//! reload the page after changing something.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("tell the folder of the test data");
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(5178);
    let system = args.next().unwrap_or_else(|| "en-US".into());
    std::fs::create_dir_all(&folder)?;
    let app = buckme::App::open(Path::new(&folder), None, &system);
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("http://127.0.0.1:{port}");
    for c in listener.incoming().flatten() {
        let app = app.clone();
        std::thread::spawn(move || serve(c, &app));
    }
    Ok(())
}

fn serve(mut c: TcpStream, app: &buckme::App) -> std::io::Result<()> {
    let mut reader = BufReader::new(c.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let (mut size, mut from_our_page) = (0, false);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        let header = header.to_ascii_lowercase();
        if let Some(n) = header.strip_prefix("content-length:") {
            size = n.trim().parse().unwrap_or(0);
        }
        // another site open in the browser cannot send this header
        from_our_page |= header.starts_with("x-buckme:");
    }
    let mut parts = request_line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (code, kind, body) = if method == "POST" && from_our_page {
        let mut b = vec![0; size.min(64 << 20)];
        reader.read_exact(&mut b)?;
        let r = app.handle(&String::from_utf8_lossy(&b));
        let _ = app.vault_changed(); // in the preview the connection only lasts until it closes
        ("200 OK", "application/json", r.into_bytes())
    } else {
        let name = path.split('?').next().unwrap_or("/").trim_start_matches('/');
        let name = if name.is_empty() { "index.html" } else { name };
        let kind = match name.rsplit('.').next() {
            Some("html") => "text/html; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            Some("js") => "text/javascript; charset=utf-8",
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            Some("ttf") => "font/ttf",
            _ => "application/octet-stream",
        };
        match std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui").join(name)).ok().filter(|_| !name.contains("..")) {
            Some(b) => ("200 OK", kind, b),
            None => ("404 Not Found", "text/plain", vec![]),
        }
    };
    write!(c, "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    c.write_all(&body)
}
