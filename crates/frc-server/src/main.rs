//! `frc-server --data <directory> [--bind 127.0.0.1:8320] [--proxy <address>] [--limit-gb 10]`
//! `frc-server --data <directory> --reset <login>`

use frc_server::{Options, Server};
use std::net::TcpListener;

const HELP: &str = "frc-server --data <directory> [--bind 127.0.0.1:8320] [--proxy <address>] [--limit-gb 10]
frc-server --data <directory> --reset <login>     makes a code for a new password; stop the server first";

fn run() -> Result<(), String> {
    let (mut data, mut bind, mut proxy, mut limit, mut reset) = (None, "127.0.0.1:8320".to_owned(), None, 10u64, None);
    let mut args = std::env::args().skip(1);
    while let Some(name) = args.next() {
        let value = args.next().ok_or(HELP)?;
        match &*name {
            "--data" => data = Some(value),
            "--bind" => bind = value,
            "--proxy" => proxy = Some(value.parse().map_err(|_| "--proxy needs an address like 192.168.1.5")?),
            "--limit-gb" => limit = value.parse().map_err(|_| "--limit-gb needs a number")?,
            "--reset" => reset = Some(value),
            _ => return Err(HELP.into()),
        }
    }
    let server = Server::open(Options { proxy, limit_bytes: limit << 30, ..Options::new(data.ok_or(HELP)?) })?;
    if let Some(login) = reset {
        println!("Code for a new password, valid for one day: {}", server.reset_code(&login)?);
        return Ok(());
    }
    let listener = TcpListener::bind(&bind).map_err(|e| format!("{bind}: {e}"))?;
    let at = listener.local_addr().map_err(|e| e.to_string())?;
    println!("http://{at}");
    if !at.ip().is_loopback() {
        eprintln!("warning: other computers can reach this address without encryption; use it only behind a proxy with HTTPS");
    }
    server.serve(listener);
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
