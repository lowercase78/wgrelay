# WGRelay v0.2.0

A small Rust container for one native MikroTik WireGuard peer. Keep the tunnel and its private keys on RouterOS. The relay takes the real server address and your packet settings. For server ports 1024 and above, the only peer setting you change is the endpoint address.

[Download v0.2.0](https://github.com/lowercase78/wgrelay/releases/tag/v0.2.0) · [Manual installation and rollback](RouterOS.md) · [AmneziaWG settings](RouterOS.md#amneziawg)

## Install from the MikroTik terminal

Use a local management session. This example assumes RouterOS 7.25 or later in the 7.x series, the matching **container** package, containers enabled in device mode, a writable disk, working DNS and HTTPS, a WAN interface list containing the uplink, and a free `172.31.254.0/30` subnet. [Check routing first](RouterOS.md#record-the-peer-and-check-routing). The real server IP must go through the WAN even when the tunnel is active.

1. Save the peer's original endpoint address and port. Find the **interface listen port** with `/interface/wireguard/print proplist=name,listen-port` and your storage path with `/file/print`.
2. Replace `203.0.113.10` with the real **server IPv4 address**. Set the server port, router listen port and storage path to match your setup. Choose `stun`, `sip`, `quic`, `dns` or `none`. The installer rejects the example IP.
3. Review [install.rsc](install.rsc), then paste this whole block. It starts the relay in standard WireGuard mode and leaves all peers unchanged.

~~~routeros
{
    :global wgrServer "203.0.113.10"
    :global wgrPort 51820
    :global wgrClientPort 13231
    :global wgrStorage "usb1"
    :global wgrProfile "stun"
    :global wgrArch "auto"
    :global wgrJc 3
    /tool/fetch url="https://raw.githubusercontent.com/lowercase78/wgrelay/v0.2.0/install.rsc" check-certificate=yes http-max-redirect-count=0 dst-path="wgrelay-0.2.0.rsc" output=file
    /import file-name="wgrelay-0.2.0.rsc"
}
~~~

The installer selects ARM64, ARMv7, ARMv5 or AMD64 and downloads one image over HTTPS from a pinned Git commit. It checks the byte count before extraction. For a manual SHA-256 check, use the [release archives and checksums](https://github.com/lowercase78/wgrelay/releases/tag/v0.2.0). The script adds a dedicated veth, a source NAT rule for your server and a rule that prevents forwarding from the veth to non-WAN interfaces. [Check firewall rules and routing](RouterOS.md#record-the-peer-and-check-routing) before switching.

### Connect your peer

For an AmneziaWG server, [apply the server's H/S settings and public keys](RouterOS.md#amneziawg) first. Check `/log/print where topics~"container"` for `wgrelay 0.2.0 ready`. In Safe Mode, replace `vpn-peer` with the unique peer name and change its address. **If the real port is below 1024**, also append `endpoint-port=51820` to the command.

~~~routeros
/interface/wireguard/peers/set [find where name="vpn-peer"] endpoint-address=172.31.254.2
~~~

Generate traffic through the tunnel. Check that the last handshake is recent and RX and TX increase. Only after a successful test, commit Safe Mode and run `/container/set [find where name="wgrelay"] start-on-boot=yes`. If testing fails, [restore the original endpoint](RouterOS.md#rollback-and-removal).

~~~text
RouterOS WireGuard      UDP         wgrelay container       UDP       VPN server
172.31.254.1:13231  <-------->  172.31.254.2:51820    <-------->  real host:port
   CLIENT                            LISTEN                         SERVER
~~~

The relay binds a separate outbound socket, so its source port on the WAN can differ from the WireGuard interface port. The server must permit ordinary endpoint roaming. The router initiates the first handshake.

## Pick a server mode

| Server | Settings | Effect |
| --- | --- | --- |
| Existing ordinary WireGuard | `MODE=wg`, `PROFILE=quic`, `JC=3` | Sends one QUIC-shaped datagram and three random datagrams before the local initiation. The actual WireGuard messages remain unchanged. No server installation. |
| Ordinary WireGuard with STUN | `MODE=wg`, `PROFILE=stun`, `JC=3` | Sends a 20-byte STUN Binding request and three random datagrams before the handshake. This is the terminal example. |
| Ordinary WireGuard with SIP | `MODE=wg`, `PROFILE=sip`, `JC=0` | Sends one SIP OPTIONS request with randomized identifiers and reserved .invalid names. |
| Ordinary WireGuard with DNS-shaped traffic | `MODE=wg`, `PROFILE=dns`, `JC=0` | Sends a single DNS query for a random label under .invalid to the same VPN endpoint, then the initiation. |
| AmneziaWG using S/H settings | `MODE=awg`, both public keys and matching S/H values | Adds and strips per-message padding, translates 32-bit message types and handles the affected handshake authentication fields. Any of the profiles can be added. |
| Initial connectivity test with ordinary WireGuard | `MODE=wg`, `PROFILE=none`, `JC=0` | Forwards recognized WireGuard messages with no extra datagrams. |

**What a profile does.** Each built-in profile sends one preliminary datagram to the configured VPN endpoint. No third-party DNS, STUN or SIP service is contacted. The QUIC packet has an Initial-style header and random content. The profiles do not establish sessions or carry the tunnel inside those protocols. WireGuard traffic may still be recognizable. Set both `PROFILE=none` and `JC=0` to disable extra packets.

## Container environment

Settings are case sensitive. Restart the container after editing them. Do not put private keys, a preshared key or an entire WireGuard configuration into the container.

| Variable | Default | Details |
| --- | --- | --- |
| `LISTEN` | Required | Exact container IP and UDP port, e.g. `172.31.254.2:51820`. Use a port above 1023 for the non-root image. |
| `CLIENT` | Required | Fixed router source IP and interface **listen port**, e.g. `172.31.254.1:13231`. Must use the same address family as LISTEN. |
| `SERVER` | Required | Remote IP or hostname and port. IPv6 uses brackets. Resolves once at startup and selects the first usable address. Prefer a fixed IP for WAN route exceptions. |
| `MODE` | `wg` | `wg` or `awg`. Standard mode rejects H/S settings. |
| `PROFILE` | `none` | `none`, `quic` (1200 bytes), `dns` (34 bytes), `stun` (20 bytes), `sip` or `custom`. Independent of JC. |
| `JC` | 3 | Number of random datagrams per local initiation, 0–32. |
| `JMIN`, `JMAX` | 50, 400 | Inclusive sizes in bytes, 1–1400 with JMIN ≤ JMAX. |
| `I1` through `I5` | Empty | One template per UDP packet, only for `PROFILE=custom`. At least one required for that profile. |
| `CLIENT_PUBLIC_KEY` | Required for awg | Base64 public key from the MikroTik WireGuard interface. |
| `SERVER_PUBLIC_KEY` | Required for awg | Base64 public key from the MikroTik peer. |
| `S1` through `S4` | 0 | Random prefix lengths for initiation, response, cookie and data respectively. Range 0–1400. Copy from the AWG server. |
| `H1` through `H4` | 1, 2, 3, 4 | Message types in the same order. Each accepts a single unsigned 32-bit decimal value or an inclusive range such as `123456-123500`. Copy from the AWG server. |

Templates are sent in I1 through I5 order, skipping blanks. The random JC packets follow, then the real handshake. Extra bursts are limited to one per second. Responses, transport packets and keepalives never trigger bursts. Each template expands to 1–1400 bytes. For example, set `PROFILE=custom` and `I1=<b 0x1234><r 16><t>`. Available tags are literal hex `<b 0x...>`, random bytes `<r N>`, ASCII digits `<rd N>`, ASCII letters `<rc N>` and a 4-byte big-endian Unix timestamp `<t>`.

## Compatibility and operational limits

- One instance per router peer. Each instance needs a distinct local endpoint. Both UDP legs are connected to specific peers. Keep the container network isolated and the real upstream outside the tunnel. A change to dynamic DNS, the router listen port or upstream endpoint requires a restart or configuration update.
- Supports the S1–S4/H1–H4 framing used by AmneziaWG with compatible server settings. H ranges must be disjoint. Padded sizes `148+S1`, `92+S2` and `64+S3` must differ. Old profiles may omit S3 and S4. AWG 3 header protection, random trailers, relay tails and custom encrypted content padding are outside this implementation. Check the server configuration before using it.
- The relay verifies and updates handshake MAC1 in AWG mode. It handles the most recent outstanding cookie challenge per direction using the public-key-derived cookie key. A restart loses transient cookie state. Neither mode decrypts tunnel payloads. Only the endpoints hold the WireGuard session keys.
- S4 adds bytes to every data packet. Reserve that space in the tunnel MTU. Leave room for the UDP/IP headers when selecting JMAX and padding. QUIC-style preambles need at least 1200 bytes of UDP payload capacity. Keep JC and S4 small on constrained devices.
- The process uses a single poll loop and one reusable data buffer. The image contains a static Linux binary running as UID/GID 65532, without a shell, TUN device, kernel module or network administration rights. It needs the standard Linux random device at `/dev/urandom`. Startup logs include the configured endpoints. No packet dumps or key logs are produced.

## Build or test locally

The v0.2.0 release archives were made with Python 3, Rust 1.101.0, musl targets and the bundled rust-lld linker. For a fresh build, install rustup with a stable toolchain and Python 3, then run these commands from this directory. Python uses only the standard library.

~~~sh
python3 build.py all
# Or build just one archive
python3 build.py arm64 --out dist
~~~

An alternative build with Docker Buildx is included. Select linux/arm64, linux/arm/v7, linux/arm/v5 or linux/amd64 as appropriate.

~~~sh
docker buildx build --platform linux/arm64 --output type=docker,dest=wgrelay-arm64.tar .
~~~

Run the following tests on x86-64 Linux. The last test needs Go 1.25 or compatible, uses fresh ephemeral test keys and in-memory TUN interfaces, and runs unprivileged over loopback.

~~~sh
cargo test --locked
python3 build.py all
python3 tests/archives.py dist --extract dist/bin
python3 tests/datagrams.py ./dist/bin/wgrelay-amd64
(cd tests && go run -mod=readonly . ../dist/bin/wgrelay-amd64)
~~~

## Verification of this build

- Nine Rust unit tests passed, including framing, template validation, message lengths and cookie authentication.
- UDP tests passed on x86-64 for preamble order, junk lengths, burst limiting, bidirectional forwarding, source filtering and invalid configurations. Short process snapshots under WSL Linux reported one thread and 352–448 KiB resident memory. These snapshots exclude RouterOS, kernel socket memory and container overhead.
- Extracted the binary from each shipped archive. QUIC, DNS, STUN and SIP each passed on both standard WireGuard and AmneziaWG with custom H/S settings. All 32 combinations completed a handshake and carried ten verified packets each way. The server libraries were WireGuard Go revision b3bc704ef0ee and AmneziaWG Go v3.1.20261221. ARMv5, ARMv7 and ARM64 ran under QEMU user emulation. AMD64 ran natively under WSL Linux.
- RouterOS CHR 7.25.3 downloaded and started the AMD64 container. A native WireGuard peer received five of five pings over a test tunnel. One idle container snapshot showed 448 KiB. Resource use varies by hardware, traffic and configuration.
- Physical RouterOS hardware, real WAN behavior, sustained throughput, server overload cookie exchanges and the alternative Buildx path have not been verified. Test on a spare peer before relying on the relay for remote management.

[AmneziaWG parameter definitions](https://github.com/amnezia-vpn/amneziawg-go/tree/v3.1.20261221) · [WireGuard protocol](https://www.wireguard.com/protocol/) · [Third-party notices](THIRD-PARTY.txt) · [Rust library notices](Rust-library-licenses.html)
