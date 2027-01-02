# WGRelay v0.4.0

[فارسی](README.fa.md) · [Full ZIP](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-0.4.0.zip) · [Downloads and checksums](https://github.com/lowercase78/wgrelay/releases/tag/v0.4.0) · [RouterOS guide](RouterOS.md) · [Configuration](#container-environment)

Run a small Rust UDP relay for one native MikroTik WireGuard peer. Keep the tunnel and its private keys on the router. Set the real server address and the packet profile on the relay. With the same listening port as your VPN server, you only need to change the peer's endpoint address.

| Where you want to run it | Start here |
| --- | --- |
| Linux PC, NAS, Raspberry Pi or VM with Docker Engine | [Docker on a separate device](#docker-on-a-separate-device) |
| Linux, Windows or macOS without Docker | [Standalone executables](#standalone-executables) |
| Directly on a supported MikroTik router | [RouterOS terminal installer](#install-from-the-mikrotik-terminal) |

## Docker on a separate device

The MikroTik does not need container support for this setup. Give the other device a stable LAN address. On the router, check `/interface/wireguard/print proplist=name,listen-port`. Save the original peer endpoint and port for rollback.

| Setting | Example | Replace with |
| --- | --- | --- |
| `LISTEN` | `192.168.88.10:51820` | LAN IP assigned to the device running WGRelay and a free UDP port, preferably the original server port if it is at least 1024 |
| `CLIENT` | `192.168.88.1:13231` | MikroTik source IP toward that device and the WireGuard **interface listen port** |
| `SERVER` | `vpn.example.org:51820` | Original VPN server hostname or IP and UDP port. Replace this example domain with your server. |

**Replace the three endpoints before running.** Keep traffic from the relay device to the real server routed through the WAN, including when the tunnel supplies the router's default route. Restrict incoming UDP on the host's relay port to your router. Do not forward it from the internet.

Run this on a Linux host with Docker Engine. The [public image](https://github.com/users/lowercase78/packages/container/package/wgrelay) selects AMD64, ARM64, ARMv7 or ARMv5 automatically. To inspect the settings without starting the relay, run `docker run --rm ghcr.io/lowercase78/wgrelay:0.4.0 --help`. Host networking lets WGRelay bind that LAN address and see the original router source port. Do not add `-p`. For Docker Desktop on Windows or macOS use the native downloads below for this LAN setup.

~~~sh
docker run -d --name wgrelay --network host \
  --restart unless-stopped --cap-drop=ALL --read-only \
  --security-opt=no-new-privileges:true \
  -e LISTEN=192.168.88.10:51820 \
  -e CLIENT=192.168.88.1:13231 \
  -e SERVER=vpn.example.org:51820 \
  -e MODE=wg -e PROFILE=stun -e JC=3 \
  ghcr.io/lowercase78/wgrelay:0.4.0

docker logs --tail 20 wgrelay
~~~

Look for `wgrelay 0.4.0 ready`. [Switch your router peer](#connect-to-a-separate-device) only after checking that line. To change settings, stop and remove this container with `docker stop wgrelay` and `docker rm wgrelay`, then run the command again with updated values. For an unchanged configuration use `docker restart wgrelay`.

`SERVER` accepts a hostname such as `vpn.example.org:51820` in Docker and standalone executables. DNS resolves once each time the program starts, selecting the first usable address returned by the host resolver. Check the selected IP in the ready log. After a DNS change, update any WAN route or firewall exceptions for that IP and restart the relay. DNS and the VPN server must remain reachable through the WAN.

### Load an archive or build locally

- **Offline** — Download the matching `wgrelay-ARCH.tar` and `SHA256SUMS.txt` from [Releases](https://github.com/lowercase78/wgrelay/releases/tag/v0.4.0). For x86-64, run `docker load -i wgrelay-amd64.tar` and replace the last line of the Docker command with `wgrelay:amd64`. The other archive/tag suffixes are `arm64`, `armv7` and `armv5`.
- **Build from source** — Run `docker build -t wgrelay:local .` in the directory containing `Dockerfile`, then use `wgrelay:local` in the command above. Run `docker run --rm wgrelay:local --help` for a settings reference.

## Standalone executables

These run directly on the host. Choose the correct CPU, then compare the download with [SHA256SUMS.txt](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/SHA256SUMS.txt). Use `sha256sum` on Linux, `shasum -a 256` on macOS or `Get-FileHash` in PowerShell. The Windows and macOS builds have no publisher signature or notarization. Follow your system's software trust policy.

| Platform | Download |
| --- | --- |
| Linux | [x86-64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-amd64) · [ARM64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-arm64) · [ARMv7](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-armv7) · [ARMv5](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-linux-armv5) |
| Windows | [x64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-windows-amd64.exe) · [ARM64](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-windows-arm64.exe) |
| macOS | [Apple Silicon](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-macos-arm64) · [Intel](https://github.com/lowercase78/wgrelay/releases/download/v0.4.0/wgrelay-macos-amd64) |

Open a terminal in your downloads directory. Replace the filename and the three [endpoint settings](#docker-on-a-separate-device). The program reads environment variables. Keep it running and use Ctrl+C to stop it.

### Linux and macOS

~~~sh
bin=./wgrelay-linux-amd64
chmod +x "$bin"
"$bin" --help
"$bin" --version
LISTEN=192.168.88.10:51820 CLIENT=192.168.88.1:13231 \
SERVER=vpn.example.org:51820 MODE=wg PROFILE=stun JC=3 "$bin"
~~~

### Windows PowerShell

~~~powershell
$bin = '.\wgrelay-windows-amd64.exe'
& $bin --help
& $bin --version
$env:LISTEN = '192.168.88.10:51820'
$env:CLIENT = '192.168.88.1:13231'
$env:SERVER = 'vpn.example.org:51820'
$env:MODE = 'wg'
$env:PROFILE = 'stun'
$env:JC = '3'
& $bin
~~~

### Connect to a separate device

For AmneziaWG, apply the matching [public keys and H/S settings](#container-environment) before switching. In Docker, supply each variable with `-e` before the image name. Never give the relay private keys or preshared keys.

Use a local management session and enable Safe Mode with Ctrl+X. Replace `vpn-peer` with the unique name of your existing peer and `192.168.88.10` with the **relay device's LAN IP**. If you chose a different listening port, append `endpoint-port=51820` with the actual port.

~~~routeros
/interface/wireguard/peers/set [find where name="vpn-peer"] endpoint-address=192.168.88.10
/interface/wireguard/peers/print proplist=name,current-endpoint-address,current-endpoint-port,last-handshake,rx,tx where name="vpn-peer"
~~~

Send traffic through the tunnel and repeat the second command. Check for a recent handshake and increasing RX and TX, then press Ctrl+X to commit. If it fails, restore the saved endpoint and port. Check for a wrong `CLIENT` source port, firewall drops, an IP that is not assigned to the relay host, or a route back into the VPN. The router installer below is a separate option. **Skip it if you are using another device.**

## Install from the MikroTik terminal

Use a local management session. This example assumes RouterOS 7.25 or later in the 7.x series, the matching **container** package, containers enabled in device mode, a writable disk, working DNS and HTTPS, a WAN interface list containing the uplink, and a free `172.31.254.0/30` subnet. [Check routing first](RouterOS.md#record-the-peer-and-check-routing). The real server IP must go through the WAN even when the tunnel is active.

1. Save the peer's original endpoint address and port. Find the **interface listen port** with `/interface/wireguard/print proplist=name,listen-port` and your storage path with `/file/print`.
2. Replace `vpn.example.org` with the real **server domain or IPv4 address**. Enter only the hostname in `wgrServer`, without `https://` or a port. Set the server port separately in `wgrPort`, plus the router listen port and storage path. Choose `stun`, `sip`, `quic`, `dns` or `none`.
3. Review [install.rsc](install.rsc), then paste this whole block. It starts the relay in standard WireGuard mode and leaves all peers unchanged.

~~~routeros
{
    :global wgrServer "vpn.example.org"
    :global wgrPort 51820
    :global wgrClientPort 13231
    :global wgrStorage "usb1"
    :global wgrProfile "stun"
    :global wgrArch "auto"
    :global wgrJc 3
    /tool/fetch url="https://raw.githubusercontent.com/lowercase78/wgrelay/01f001d8a7183388c53a22d7db8f9cb96a056bb5/install.rsc" check-certificate=yes http-max-redirect-count=0 dst-path="wgrelay-install.rsc" output=file
    /import file-name="wgrelay-install.rsc"
}
~~~

The installer selects ARM64, ARMv7, ARMv5 or AMD64 and downloads one image over HTTPS from a pinned Git commit. It checks the byte count before extraction. For a manual SHA-256 check, use the [release archives and checksums](https://github.com/lowercase78/wgrelay/releases/tag/v0.4.0). The script adds a dedicated veth, a source NAT rule for your server and a rule that prevents forwarding from the veth to non-WAN interfaces. [Check firewall rules and routing](RouterOS.md#record-the-peer-and-check-routing) before switching.

For a domain, the installer asks RouterOS DNS for one IPv4 answer before making changes. It validates the result and stores that same numeric IP in `SERVER` and the NAT rule. Multiple DNS answers produce one selected IP, with no automatic refresh. Restarting this installed container keeps the stored IP. If DNS changes, [update the installed server IP, NAT and WAN exceptions](RouterOS.md#server-domains-and-address-changes).

### Connect your peer

For an AmneziaWG server, [apply the server's H/S settings and public keys](RouterOS.md#amneziawg) first. Check `/log/print where topics~"container"` for `wgrelay 0.4.0 ready`. In Safe Mode, replace `vpn-peer` with the unique peer name and change its address. **If the real port is below 1024**, also append `endpoint-port=51820` to the command.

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
| AmneziaWG 3 with header protection | AWG settings above, matching `HEADER_PROTECTION_KEY`, all S values at least 12, and `RANDOM_TRAILERS=true` when enabled on the server | Applies outer header protection and accepts server handshake/cookie trailers. |
| Initial connectivity test with ordinary WireGuard | `MODE=wg`, `PROFILE=none`, `JC=0` | Forwards recognized WireGuard messages with no extra datagrams. |

**What a profile does.** Each built-in profile sends one preliminary datagram to the configured VPN endpoint. No third-party DNS, STUN or SIP service is contacted. The QUIC packet has an Initial-style header and random content. The profiles do not establish sessions or carry the tunnel inside those protocols. WireGuard traffic may still be recognizable. Set both `PROFILE=none` and `JC=0` to disable extra packets.

### AmneziaWG 3

Copy `S1`–`S4`, `H1`–`H4` and `HeaderProtectionKey` from your server configuration. Set WGRelay’s `HEADER_PROTECTION_KEY` to that shared 32-byte header key, encoded as 64 hexadecimal digits or standard base64. Header protection requires every S value to be at least 12. The router keeps its WireGuard private key and any preshared key.

For Docker, use the following with your actual endpoints, public keys and server settings. The S/H numbers illustrate valid values and must match your server. Enable `RANDOM_TRAILERS=true` when the server uses `RandomTrailers`.

~~~sh
docker run -d --name wgrelay --network host \
  --restart unless-stopped --cap-drop=ALL --read-only \
  --security-opt=no-new-privileges:true \
  -e LISTEN=192.168.88.10:51820 -e CLIENT=192.168.88.1:13231 \
  -e SERVER=vpn.example.org:51820 -e MODE=awg -e PROFILE=stun -e JC=3 \
  -e CLIENT_PUBLIC_KEY=ROUTER_PUBLIC_KEY -e SERVER_PUBLIC_KEY=SERVER_PUBLIC_KEY \
  -e S1=15 -e S2=18 -e S3=20 -e S4=25 \
  -e H1=123456-123500 -e H2=67543 -e H3=123123 -e H4=32345-32350 \
  -e HEADER_PROTECTION_KEY=SERVER_HEADER_PROTECTION_KEY \
  -e RANDOM_TRAILERS=true \
  ghcr.io/lowercase78/wgrelay:0.4.0
~~~

`RANDOM_TRAILERS` accepts and strips incoming trailers on handshake and cookie messages. WGRelay sends those messages with a zero-length trailer, which the tested upstream accepts. Server-added padding inside encrypted transport payloads passes through unchanged. WGRelay adds no padding inside those encrypted payloads. Optional `RelayPath` metadata and custom per-peer timer controls are outside the supported settings. [RouterOS configuration](RouterOS.md#amneziawg) uses the same environment variables.

## Container environment

These variables work in Docker, RouterOS and standalone processes. Use uppercase names and restart the relay after editing them. Do not put private keys, a preshared key or an entire WireGuard configuration into the container.

| Variable | Default | Details |
| --- | --- | --- |
| `LISTEN` | Required | Exact container IP and UDP port, e.g. `172.31.254.2:51820`. Use a port above 1023 for the non-root image. |
| `CLIENT` | Required | Fixed router source IP and interface **listen port**, e.g. `172.31.254.1:13231`. Must use the same address family as LISTEN. |
| `SERVER` | Required | Remote IP or hostname and port, e.g. `vpn.example.org:51820`. IPv6 uses brackets. Resolves once at startup and selects the first usable address. The RouterOS installer resolves an IPv4 address during installation and stores that IP here. |
| `MODE` | `wg` | `wg` or `awg`. AWG S/H, header protection and trailer settings require `awg`. |
| `PROFILE` | `none` | `none`, `quic` (1200 bytes), `dns` (34 bytes), `stun` (20 bytes), `sip` or `custom`. Independent of JC. |
| `JC` | 3 | Number of random datagrams per local initiation, 0–32. |
| `JMIN`, `JMAX` | 50, 400 | Inclusive sizes in bytes, 1–1400 with JMIN ≤ JMAX. |
| `I1` through `I5` | Empty | One template per UDP packet, only for `PROFILE=custom`. At least one required for that profile. |
| `CLIENT_PUBLIC_KEY` | Required for awg | Base64 public key from the MikroTik WireGuard interface. |
| `SERVER_PUBLIC_KEY` | Required for awg | Base64 public key from the MikroTik peer. |
| `S1` through `S4` | 0 | Random prefix lengths for initiation, response, cookie and data respectively. Range 0–1400. Copy from the AWG server. |
| `H1` through `H4` | 1, 2, 3, 4 | Message types in the same order. Each accepts a single unsigned 32-bit decimal value or an inclusive range such as `123456-123500`. Copy from the AWG server. |
| `HEADER_PROTECTION_KEY` | Empty | Shared AWG 3 `HeaderProtectionKey`, as 64 hexadecimal digits or standard base64 for 32 bytes. Requires `MODE=awg` and every S1–S4 ≥ 12. An empty or all-zero key disables protection. |
| `RANDOM_TRAILERS` | `false` | `true` accepts incoming handshake/cookie trailers and strips them before forwarding to the router. Requires `MODE=awg`. Match the server’s `RandomTrailers` setting. |

Templates are sent in I1 through I5 order, skipping blanks. The random JC packets follow, then the real handshake. Extra bursts are limited to one per second. Responses, transport packets and keepalives never trigger bursts. Each template expands to 1–1400 bytes. For example, set `PROFILE=custom` and `I1=<b 0x1234><r 16><t>`. Available tags are literal hex `<b 0x...>`, random bytes `<r N>`, ASCII digits `<rd N>`, ASCII letters `<rc N>` and a 4-byte big-endian Unix timestamp `<t>`.

## Compatibility and operational limits

- One instance per router peer. Each instance needs a distinct local endpoint. Both UDP legs are connected to specific peers. Keep the container network isolated and the real upstream outside the tunnel. DNS changes need a restart when `SERVER` contains a hostname, or a configuration update when it contains a numeric IP, including installer-created RouterOS containers. Update matching WAN rules too.
- Supports AmneziaWG S1–S4/H1–H4 framing and AWG 3 outer header protection with compatible server settings. H ranges must be disjoint. Padded sizes `148+S1`, `92+S2` and `64+S3` must differ. Old profiles without header protection may omit S3 and S4. All four S values must be at least 12 when header protection is enabled.
- The relay verifies and updates handshake MAC1 in AWG mode. It handles the most recent outstanding cookie challenge per direction using the public-key-derived cookie key. A restart loses transient cookie state. Neither mode decrypts tunnel payloads. Only the endpoints hold the WireGuard session keys.
- S4 adds bytes to every data packet. Reserve that space in the tunnel MTU. Server-added encrypted content padding can consume more space, so also account for its configured maximum and the UDP/IP headers. QUIC-style preambles need at least 1200 bytes of UDP payload capacity. Keep JC and S4 small on constrained devices.
- The process uses a single poll loop and one reusable data buffer. The image contains a static Linux binary running as UID/GID 65532, without a shell, TUN device, kernel module or network administration rights. It needs the standard Linux random device at `/dev/urandom`. Startup logs include the configured endpoints. No packet dumps or key logs are produced.

## Build or test locally

For a native build on Linux, macOS or Windows, install stable Rust with rustup and run `cargo build --release --locked`. The executable is `target/release/wgrelay` or `target\release\wgrelay.exe`. To produce the four static Linux images, use rustup and Python 3 from this directory. Python uses only the standard library.

~~~sh
python3 build.py all
# Or build just one archive
python3 build.py arm64 --out dist
~~~

To export a single-platform archive with Docker Buildx, use the source Dockerfile. Select linux/arm64, linux/arm/v7, linux/arm/v5 or linux/amd64 as appropriate.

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

## Verification

[GitHub Actions](https://github.com/lowercase78/wgrelay/actions/workflows/ci.yml) builds the downloads, checks the command line and UDP behavior, and tests each executable with ordinary WireGuard and compatible AmneziaWG peers over loopback. The handshake matrix uses STUN, SIP, DNS and QUIC, with ten packets in each direction. Linux ARM tests run under QEMU. Docker tests exercise a source build and a loaded archive using Linux host networking. The publish workflow uses the tested Linux archives as input to `Dockerfile.release`.

The interoperability suite uses the official `amneziawg-go/v3` version `v3.1.20261221`. It passed 12 mode/profile combinations covering WireGuard, AWG S/H framing and AWG 3 header protection. The AWG 3 tests also exercise incoming handshake trailers, protected cookie challenges with accepted MAC2 retries, server-added encrypted content padding and server-initiated rekeying. These results apply to the tested settings.

The [hosted VM results](docs/performance-results.md) record approximately 11–12% lower CPU usage for the tested AWG framing configuration at 25,000 packets per second, with zero measured loss in those trials. At 100,000 packets per second the final VM saturated one CPU core and lost packets. The report includes raw data, memory, latency and the [test method](docs/performance-method.md). These are synthetic loopback measurements. Physical router and WAN performance require measurements on the intended device and network.

On RouterOS CHR 7.25.3, the unchanged v0.4.0 installer fetched the final AMD64 image over public HTTPS with certificate validation and started it successfully. A native WireGuard peer connected through the relay to an official AWG 3 server with protected headers, random trailers and encrypted content padding. Five 56-byte pings and five 1400-byte pings passed. See the [validation report](docs/validation-v0.4.0.md) for source versions and limits. Physical router throughput and live WAN behavior require separate validation on your network. Test with a spare peer before relying on WGRelay for remote management.

[AmneziaWG parameter definitions](https://github.com/amnezia-vpn/amneziawg-go/tree/v3.1.20261221) · [WireGuard protocol](https://www.wireguard.com/protocol/) · [Third-party notices](THIRD-PARTY.txt) · [Rust library notices](Rust-library-licenses.html)
