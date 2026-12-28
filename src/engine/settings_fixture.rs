//! Loopback-only test server for the opt-in WebView2 scenario.
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

pub fn start() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            thread::spawn(move || {
                let _ = respond(socket);
            });
        }
    });
    origin
}

fn respond(mut socket: TcpStream) -> std::io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(8)))?;
    let mut buffer = BufReader::new(&socket);
    let mut line = String::new();
    buffer.read_line(&mut line)?;
    for header in buffer.lines() {
        if header?.is_empty() {
            break;
        }
    }
    let body:&[u8]=match line.split_whitespace().nth(1) {
        Some("/redirect")=>return socket.write_all(b"HTTP/1.1 302 Found\r\nLocation: /site\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        Some("/site")=>br#"<link rel="icon" href="/icon.png"><title>QA site</title><script>setTimeout(()=>location.href='https://settings.veyra.invalid/bookmarks',1800)</script>"#,
        Some("/icon.png")=>include_bytes!("../../assets/icons/veyra-32.png"),
        Some(path @ ("/slow"|"/file"))=>{
            let slow=path=="/slow";
            let size=if slow{100_000}else{4};
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=sample.txt\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n")?;
            if slow {
                for _ in 0..100 {socket.write_all(&[0;1000])?;thread::sleep(Duration::from_millis(100));}
                return Ok(());
            }
            return socket.write_all(b"test");
        }
        _=>return socket.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
    };
    let kind = if body.starts_with(b"<") {
        "text/html"
    } else {
        "image/png"
    };
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    socket.write_all(body)
}
