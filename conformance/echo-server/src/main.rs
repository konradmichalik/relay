use relay_echo_server::{State, serve};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use tokio::net::TcpListener;

const DEFAULT_PORT: u16 = 8787;
const USAGE: &str =
    "usage: relay-echo-server [--port <port>] [--bind <address>] [--record-all <run-id>]";
const EXIT_USAGE: u8 = 64;

#[tokio::main]
async fn main() -> ExitCode {
    let Options { addr, record_all } = match parse_args(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("cannot bind {addr}: {error}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!("relay-echo-server listening on http://{addr}");
    let state = record_all.map_or_else(State::default, State::recording_all);
    match serve(listener, state).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("server stopped: {error}");
            ExitCode::FAILURE
        }
    }
}

struct Options {
    addr: SocketAddr,
    record_all: Option<String>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut port = default_port()?;
    let mut bind = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let mut record_all = None;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--port" => {
                port = value
                    .parse()
                    .map_err(|_| format!("invalid port: {value}"))?;
            }
            "--bind" => {
                bind = value
                    .parse()
                    .map_err(|_| format!("invalid bind address: {value}"))?;
            }
            "--record-all" => record_all = Some(value),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    Ok(Options {
        addr: SocketAddr::new(bind, port),
        record_all,
    })
}

fn default_port() -> Result<u16, String> {
    match std::env::var("ECHO_PORT") {
        Ok(value) => value
            .parse()
            .map_err(|_| format!("invalid ECHO_PORT: {value}")),
        Err(_) => Ok(DEFAULT_PORT),
    }
}
