mod auth;
mod awg3;
mod platform;
mod profile;
mod wire;
use auth::Auth;
use profile::Profile;
use std::{
    env,
    io::{self, ErrorKind, Read},
    net::{SocketAddr, ToSocketAddrs, UdpSocket},
    time::{Duration, Instant},
};
use wire::{Range, Wire, HEADROOM};

const HELP: &str = "Usage: wgrelay [--help | --version]
Run without arguments to relay one WireGuard peer. Set these environment variables first.

  LISTEN   Local relay IP:port, e.g. 192.168.88.10:51820
  CLIENT   Router source IP and WireGuard listen port, e.g. 192.168.88.1:13231
  SERVER   Original VPN server host:port, e.g. vpn.example.org:51820

Optional settings
  PROFILE  none (default), stun, sip, dns, quic or custom (I1 through I5)
  JC       Random packets per handshake, 0 to 32 (default 3)
  JMIN     Minimum random packet size in bytes (default 50)
  JMAX     Maximum random packet size in bytes (default 400)
  MODE     wg (default) or awg. For awg supply CLIENT_PUBLIC_KEY and
           SERVER_PUBLIC_KEY and match the server's S1-S4 and H1-H4.
  HEADER_PROTECTION_KEY  AmneziaWG 3 shared header key, hex or base64.
                         Requires MODE=awg and all S1-S4 >= 12.
  RANDOM_TRAILERS        true to accept AWG handshake trailers (default false).

Point the router peer at LISTEN. Keep the real server reachable via WAN.
Never supply private keys or preshared keys to the relay.";

fn get(name: &str, default: &str) -> String {
    env::var(name)
        .unwrap_or_else(|_| default.to_owned())
        .trim()
        .to_owned()
}
fn number(name: &str, default: &str, limit: usize) -> Result<usize, String> {
    get(name, default)
        .parse::<usize>()
        .ok()
        .filter(|x| *x <= limit)
        .ok_or_else(|| format!("{name} must be 0..{limit}"))
}
fn boolean(name: &str) -> Result<bool, String> {
    match get(name, "false").to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("{name} must be true or false")),
    }
}
fn addr(name: &str) -> Result<SocketAddr, String> {
    get(name, "")
        .parse::<SocketAddr>()
        .ok()
        .filter(|a| !a.ip().is_unspecified() && !a.ip().is_multicast() && a.port() != 0)
        .ok_or_else(|| format!("{name} requires an explicit unicast IP:port"))
}
struct Relay {
    wire: Wire,
    profile: Profile,
    count: usize,
    sizes: Range,
    rng: platform::Random,
    last_burst: Option<Instant>,
}
impl Relay {
    fn load(mode: &str, profile: &str) -> Result<Self, String> {
        for name in [
            "PRIVATE_KEY",
            "PRESHARED_KEY",
            "PrivateKey",
            "PresharedKey",
            "HeaderProtectionKey",
            "RandomTrailers",
        ] {
            if env::var_os(name).is_some() {
                return Err(format!("unsupported setting {name}, remove it"));
            }
        }
        if mode != "awg"
            && ["HEADER_PROTECTION_KEY", "RANDOM_TRAILERS"]
                .iter()
                .any(|name| env::var_os(name).is_some())
        {
            return Err("HEADER_PROTECTION_KEY and RANDOM_TRAILERS require MODE=awg".into());
        }
        let protection = awg3::Protection::parse(&get("HEADER_PROTECTION_KEY", ""))?;
        let random_trailers = boolean("RANDOM_TRAILERS")?;
        let auth = match mode {
            "wg" => None,
            "awg" => Some([
                Auth::new(&get("SERVER_PUBLIC_KEY", ""), "SERVER_PUBLIC_KEY")?,
                Auth::new(&get("CLIENT_PUBLIC_KEY", ""), "CLIENT_PUBLIC_KEY")?,
            ]),
            _ => return Err("MODE must be wg or awg".into()),
        };
        let mut pad = [0; 4];
        let mut headers = [Range(0, 0); 4];
        for i in 0..4 {
            let h = format!("H{}", i + 1);
            let s = format!("S{}", i + 1);
            if mode == "wg" && (env::var_os(&h).is_some() || env::var_os(&s).is_some()) {
                return Err("H1..H4 and S1..S4 require MODE=awg".into());
            }
            pad[i] = number(&s, "0", HEADROOM)?;
            headers[i] =
                Range::parse(&get(&h, &(i + 1).to_string())).map_err(|e| format!("{h}: {e}"))?;
        }
        let count = number("JC", "3", 32)?;
        let min = number("JMIN", "50", 1400)?;
        let max = number("JMAX", "400", 1400)?;
        if min > max || min == 0 {
            return Err("require 1 <= JMIN <= JMAX <= 1400".into());
        }
        let specs: [String; 5] = std::array::from_fn(|i| get(&format!("I{}", i + 1), ""));
        Ok(Self {
            wire: Wire::new(pad, headers, auth)?.configure(protection, random_trailers)?,
            profile: Profile::parse(profile, specs.each_ref().map(String::as_str))?,
            count,
            sizes: Range(min as u32, max as u32),
            rng: platform::random_source().map_err(|e| format!("random source: {e}"))?,
            last_burst: None,
        })
    }
    fn forward(&mut self, outbound: bool, buf: &mut [u8], dest: &UdpSocket) -> io::Result<()> {
        let Some((kind, data)) = self.wire.translate(outbound, buf, &mut self.rng)? else {
            return Ok(());
        };
        if outbound
            && kind == 1
            && self
                .last_burst
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.last_burst = Some(Instant::now());
            // A failed optional datagram should not suppress the actual handshake.
            let burst = (|| -> io::Result<()> {
                self.profile.send(dest, &mut self.rng)?;
                let mut junk = [0u8; 1400];
                for _ in 0..self.count {
                    let n = self.sizes.pick(&mut self.rng)? as usize;
                    self.rng.read_exact(&mut junk[..n])?;
                    dest.send(&junk[..n])?;
                }
                Ok(())
            })();
            dest.send(data)?;
            return burst;
        }
        dest.send(data)?;
        Ok(())
    }
    fn run(&mut self, sockets: [UdpSocket; 2]) -> io::Result<()> {
        let mut buf = vec![0u8; 65536 + HEADROOM];
        let mut last_error: Option<Instant> = None;
        loop {
            let ready = platform::wait(&sockets)?;
            for i in 0..2 {
                if !ready[i] {
                    continue;
                }
                let offset = if i == 0 { HEADROOM } else { 0 };
                for _ in 0..32 {
                    let result = match sockets[i].recv(&mut buf[offset..]) {
                        Ok(n) => self.forward(i == 0, &mut buf[..offset + n], &sockets[1 - i]),
                        Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                        Err(e) => Err(e),
                    };
                    if let Err(e) = result {
                        if last_error.is_none_or(|t| t.elapsed() >= Duration::from_secs(15)) {
                            eprintln!(
                                "UDP error on {} path: {e}",
                                if i == 0 { "outbound" } else { "inbound" }
                            );
                            last_error = Some(Instant::now());
                        }
                        break;
                    }
                }
            }
        }
    }
}
fn start() -> Result<(), Box<dyn std::error::Error>> {
    let mode = get("MODE", "wg");
    let profile = get("PROFILE", "none");
    let mut relay = Relay::load(&mode, &profile)?;
    let listen = addr("LISTEN")?;
    let client = addr("CLIENT")?;
    if listen.is_ipv4() != client.is_ipv4() || listen == client {
        return Err("LISTEN and CLIENT must be distinct and use the same IP family".into());
    }
    let server = get("SERVER", "")
        .to_socket_addrs()
        .map_err(|e| format!("SERVER requires a resolvable host:port ({e})"))?
        .find(|a| {
            a.port() != 0
                && !a.ip().is_unspecified()
                && !a.ip().is_multicast()
                && *a != listen
                && *a != client
        })
        .ok_or("invalid or looped SERVER endpoint")?;
    let local = UdpSocket::bind(listen)?;
    local.connect(client)?;
    let upstream = UdpSocket::bind(if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })?;
    upstream.connect(server)?;
    local.set_nonblocking(true)?;
    upstream.set_nonblocking(true)?;
    eprintln!(
        "wgrelay {} ready | {client} -> {listen} -> {server} | mode={mode} profile={profile} jc={}",
        env!("CARGO_PKG_VERSION"),
        relay.count
    );
    relay.run([local, upstream])?;
    Ok(())
}
fn main() {
    let mut args = env::args_os().skip(1);
    if let Some(arg) = args.next() {
        match (arg.to_str(), args.next()) {
            (Some("-h" | "--help"), None) => println!("{HELP}"),
            (Some("-V" | "--version"), None) => println!("wgrelay {}", env!("CARGO_PKG_VERSION")),
            _ => {
                eprintln!("wgrelay: invalid arguments. Use --help for usage.");
                std::process::exit(2);
            }
        }
        return;
    }
    if let Err(e) = start() {
        eprintln!("wgrelay: {e}. Use --help for settings.");
        std::process::exit(1)
    }
}
