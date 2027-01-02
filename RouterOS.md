# WGRelay v0.4.0 on MikroTik RouterOS

For RouterOS 7.25 and later in the 7.x series, choose **one** installation method.

- **Automatic** — Check the prerequisites and routing below, then use the [terminal block in the README](README.md). The installer creates and starts the relay in standard WireGuard mode. Skip the manual setup. If needed, [configure AmneziaWG](#amneziawg) before [switching the peer](#switch-the-peer).
- **Manual** — Follow this page when uploading an archive yourself or adapting the subnet, firewall or WAN settings.

Use a local management session. These examples use one existing IPv4 peer that initiates connections. RouterOS keeps the private keys, tunnel addresses and allowed IPs. The container handles the UDP endpoints and packet settings.

## Prerequisites

~~~routeros
/system/resource/print
/system/package/print
/system/device-mode/print
/disk/print
/file/print
/ip/dns/print
~~~

| RouterOS hardware | Image to upload |
| --- | --- |
| arm64 | `wgrelay-arm64.tar` |
| arm, ARMv7 | `wgrelay-armv7.tar` |
| arm, EN7562CT including hEX Refresh | `wgrelay-armv5.tar` |
| x86-64 PC or x86-64 CHR | `wgrelay-amd64.tar` |

The installer selects an image with `wgrArch=auto`. To override it use `arm64`, `armv7`, `armv5` or `amd64`. On unsupported devices such as MIPSBE, MMIPS, SMIPS, TILE or PPC, run the relay on a separate supported host and restrict access to the router.

Install the matching `container` package for your RouterOS release and architecture if absent. If device mode has containers disabled, schedule downtime and run `/system/device-mode/update container=yes`. Follow the router prompt to confirm physically within five minutes, or power off and start the CHR VM. A normal software reboot cancels confirmation. Check device mode again after restart. Use trusted images and preferably external storage.

## Record the peer and check routing

~~~routeros
/interface/wireguard/print proplist=name,listen-port,public-key,mtu
/interface/wireguard/peers/print proplist=name,interface,responder,public-key,endpoint-address,endpoint-port,current-endpoint-address,last-handshake,rx,tx
/interface/list/member/print where list="WAN"
/ip/address/print
/ip/route/print
/routing/rule/print
/ip/firewall/mangle/print
/ip/firewall/nat/print
/ip/firewall/filter/print
~~~

Save the peer's **original endpoint address and port** for rollback. Check that the peer can initiate traffic (`responder=no`). Use the WireGuard **interface listen port** for `wgrClientPort`. Replace the examples throughout before running commands.

| Example | Meaning |
| --- | --- |
| `vpn-peer` | Existing, uniquely named WireGuard peer |
| `172.31.254.0/30` | Unused subnet that does not overlap LAN, VPN or other routes |
| `172.31.254.1:13231` | Router veth address and existing WireGuard listen port |
| `172.31.254.2:51820` | Container address and local relay port |
| `203.0.113.10:51820` | Documentation placeholder for the real server IPv4 address and port |
| `WAN` | Existing interface list containing the internet uplink |
| `usb1` | Writable storage with room to extract the image |

The installer reuses the upstream port for `LISTEN` so you can change only the peer address. For upstream ports below 1024 it uses local port 51820 to avoid privileged ports in the container. In this case, change both endpoint fields on the peer. Keep `SERVER` and the WAN rules on the real upstream port.

The current [terminal installer](README.md#install-from-the-mikrotik-terminal) also accepts `:global wgrServer "vpn.example.org"`. Use your real domain without a scheme or port, and set `wgrPort` separately. RouterOS must be able to resolve an IPv4 address for it through the WAN.

**Prevent a routing loop.** The packet from `172.31.254.2` to the real server is forwarded traffic. An existing WAN exception in the router's output chain alone cannot route it. For a full tunnel, ensure the server IP has an active WAN route in the routing table used for veth traffic. For example, if that table is `main` and no such exception exists, replace the gateway in this example with your actual WAN next hop before adding it.

~~~routeros
/ip/route/add dst-address=203.0.113.10/32 gateway=192.0.2.1 routing-table=main comment="wgrelay"
~~~

Exclude this flow from rules that mark it for VPN routing. Keep the router-to-container flow on the connected veth subnet, including when using a WireGuard VRF. Ensure the firewall permits these paths before any relevant drop rule.

| Chain | Allowed traffic |
| --- | --- |
| output | UDP from `172.31.254.1:13231` to `172.31.254.2:51820` |
| input | UDP from `172.31.254.2:51820` to `172.31.254.1:13231` |
| forward | UDP from `172.31.254.2` via WAN to `203.0.113.10:51820` and established replies |

Keep all other access from the container to the router and LAN blocked. Do not add any public port forwarding to the container. If the firewall allows forwarding by default, explicitly restrict new flows from the veth to the selected server and drop new forwarded traffic to the veth. Place these restrictions ahead of any general allow rules.

The installer adds a narrow masquerade rule and drops traffic forwarded from the veth outside the WAN list. It leaves your routes and allow rules unchanged. Include only actual uplinks in `WAN`. If the server IP or port changes later, update the corresponding NAT, routing and firewall settings too.

## Server domains and address changes

For a domain, the installer resolves one IPv4 address using RouterOS DNS before downloading or changing configuration. It applies the same address checks used for an IPv4 literal, then stores that numeric IP in both `SERVER` and the scoped NAT rule. A domain with several IPv4 answers uses one answer returned by RouterOS. The selected address appears in the installation output and container ready log. DNS failures stop installation before configuration changes.

There is no automatic DNS refresh. Restarting an installer-created container keeps the stored numeric IP. To change the domain or follow a changed DNS record on an existing installation, use a local management session and do the following. Re-running the installer over an existing instance is refused.

1. Resolve the new domain with `:put [:resolve domain-name="vpn.example.org" type=ipv4]`, or obtain the new server IPv4 address from your provider. Check that the selected IP belongs to your VPN server and is reachable through the WAN.
2. Stop the container with `/container/stop [find where name="wgrelay"]` and use `/container/print detail where name="wgrelay"` to wait until it shows stopped.
3. Update `SERVER` and the matching NAT rule to the same numeric IP, keeping the real upstream port. Replace `203.0.113.20` and `51820` in the example below. Inspect the matching entries first if you have adapted the installation.

~~~routeros
/container/envs/set [find where list="wgrelay" and key="SERVER"] value="203.0.113.20:51820"
/ip/firewall/nat/set [find where chain="srcnat" and comment="wgrelay" and src-address=172.31.254.2] dst-address=203.0.113.20 dst-port=51820
~~~

4. Update any WAN host route, routing exclusions and firewall rules that refer to the old server IP or port. Preserve their WAN gateway and routing table. Keep the DNS server reachable through the WAN too.
5. Start with `/container/start [find where name="wgrelay"]`, check the new IP in the ready log and verify a fresh tunnel handshake. The peer still points at `172.31.254.2`.

Docker and standalone executables can receive `SERVER=vpn.example.org:51820` directly. They resolve the hostname once per process start and select the first usable address. Restart them after DNS changes and adjust WAN exceptions to match the chosen IP. For this RouterOS setup, retaining a numeric `SERVER` keeps it synchronized with the installer’s destination-specific NAT rule.

## Manual installation

Download the matching archive and `SHA256SUMS.txt` from the [v0.4.0 release](https://github.com/lowercase78/wgrelay/releases/tag/v0.4.0). Compare the SHA-256 digest on your computer, then upload the tar to `usb1/` using WinBox Files. Confirm the names and root directory below are unused. Ensure RouterOS has DNS configured under `/ip/dns` or set DNS on the container, even with a numeric upstream.

Use a dedicated veth off the LAN bridge. If you have no WAN list, replace `out-interface-list=!WAN` and `out-interface-list=WAN` with `out-interface=!ether1` and `out-interface=ether1` respectively, substituting your uplink. Move the drop rule above static forward accepts and FastTrack before starting the container. Skip the NAT command if an existing rule already covers this flow.

~~~routeros
/interface/veth/add name=veth-wgrelay address=172.31.254.2/30 gateway=172.31.254.1
/ip/address/add address=172.31.254.1/30 interface=veth-wgrelay comment="wgrelay"
/ip/firewall/filter/add chain=forward in-interface=veth-wgrelay out-interface-list=!WAN action=drop comment="wgrelay"
/ip/firewall/nat/add chain=srcnat action=masquerade src-address=172.31.254.2 dst-address=203.0.113.10 protocol=udp dst-port=51820 out-interface-list=WAN comment="wgrelay"
~~~

Add these variables once. For an initial test without extra packets select `PROFILE=none` and `JC=0`.

~~~routeros
/container/envs/add list=wgrelay key=LISTEN value="172.31.254.2:51820"
/container/envs/add list=wgrelay key=CLIENT value="172.31.254.1:13231"
/container/envs/add list=wgrelay key=SERVER value="203.0.113.10:51820"
/container/envs/add list=wgrelay key=MODE value="wg"
/container/envs/add list=wgrelay key=PROFILE value="stun"
/container/envs/add list=wgrelay key=JC value="3"
/container/envs/add list=wgrelay key=JMIN value="50"
/container/envs/add list=wgrelay key=JMAX value="400"
~~~

Use your actual image path. Wait for extraction to finish and the container to show stopped.

~~~routeros
/container/add file=usb1/wgrelay-arm64.tar name=wgrelay interface=veth-wgrelay envlists=wgrelay root-dir=usb1/wgrelay logging=yes start-on-boot=no
/container/print detail where name="wgrelay"
~~~

## AmneziaWG

For standard WireGuard, skip to [Switch the peer](#switch-the-peer). For a compatible AmneziaWG server, stop the relay first if the installer started it. Wait until it shows stopped.

~~~routeros
/container/stop [find where name="wgrelay"]
~~~

Replace every placeholder with the values from your server configuration. Copy the client public key from the **router's WireGuard interface** and the server public key from the **peer**. Never enter a private key or preshared key in the relay. Add each key once. Use `set` to edit existing entries.

~~~routeros
/container/envs/set [find where list="wgrelay" and key="MODE"] value="awg"
/container/envs/add list=wgrelay key=CLIENT_PUBLIC_KEY value="ROUTER_PUBLIC_KEY"
/container/envs/add list=wgrelay key=SERVER_PUBLIC_KEY value="SERVER_PUBLIC_KEY"
/container/envs/add list=wgrelay key=S1 value="SERVER_S1"
/container/envs/add list=wgrelay key=S2 value="SERVER_S2"
/container/envs/add list=wgrelay key=S3 value="SERVER_S3"
/container/envs/add list=wgrelay key=S4 value="SERVER_S4"
/container/envs/add list=wgrelay key=H1 value="SERVER_H1"
/container/envs/add list=wgrelay key=H2 value="SERVER_H2"
/container/envs/add list=wgrelay key=H3 value="SERVER_H3"
/container/envs/add list=wgrelay key=H4 value="SERVER_H4"
~~~

Omit absent S values for zero padding when header protection is disabled. Match the server's H values or disjoint ranges.

For AmneziaWG 3 header protection, also add the server’s shared `HeaderProtectionKey`. Use exactly 64 hexadecimal digits or standard base64 encoding of its 32 bytes. Set all four S values to the server’s values, each at least 12. When the server enables `RandomTrailers`, add `RANDOM_TRAILERS=true`. Replace the key placeholder before running.

~~~routeros
/container/envs/add list=wgrelay key=HEADER_PROTECTION_KEY value="SERVER_HEADER_PROTECTION_KEY"
/container/envs/add list=wgrelay key=RANDOM_TRAILERS value="true"
~~~

The trailer setting accepts and strips incoming handshake/cookie trailers. WGRelay sends a zero-length trailer on these outgoing messages. Server-added padding inside encrypted transport payloads passes unchanged. Optional `RelayPath` metadata and custom per-peer timer controls are outside the supported settings. The router retains its private key and any preshared key.

The interoperability suite passed 12 mode/profile combinations using official `amneziawg-go/v3` version `v3.1.20261221`, including protected cookie challenges and server-initiated rekeying. Check [compatibility in the README](README.md#compatibility-and-operational-limits) for the tested scope. To return to standard mode, remove S/H entries, both public key entries, `HEADER_PROTECTION_KEY` and `RANDOM_TRAILERS` from this environment list, set `MODE` to `wg` and restart.

## Switch the peer

Start the container if stopped. The automatic installer already starts it in standard mode.

~~~routeros
/container/start [find where name="wgrelay"]
~~~

Check for a running container and a log line containing `wgrelay 0.4.0 ready` with the expected endpoints and profile. The ping checks local IP reachability only and requires ICMP to be allowed.

~~~routeros
/container/print detail where name="wgrelay"
/log/print where topics~"container"
/interface/veth/print detail where name="veth-wgrelay"
/ping 172.31.254.2 src-address=172.31.254.1 count=3
~~~

Use a local session and enable Safe Mode with Ctrl+X before changing the peer. Replace `vpn-peer` with the existing name and verify that exactly one peer matches.

~~~routeros
/interface/wireguard/peers/print count-only where name="vpn-peer"
~~~

If the original port matches the relay port, change only the address. If it differs, append `endpoint-port=51820` using the actual `LISTEN` port.

~~~routeros
/interface/wireguard/peers/set [find where name="vpn-peer"] endpoint-address=172.31.254.2
~~~

Generate traffic to a known reachable host **inside** the tunnel. Look for a fresh handshake, current endpoint `172.31.254.2` and increasing RX and TX. If a session was already active, wait for its next handshake to test the profile.

~~~routeros
/interface/wireguard/peers/print proplist=name,current-endpoint-address,current-endpoint-port,last-handshake,rx,tx where name="vpn-peer"
~~~

After a successful test press Ctrl+X again to commit. Enable automatic startup and recheck the tunnel. Changing container settings may briefly interrupt traffic.

~~~routeros
/container/set [find where name="wgrelay"] start-on-boot=yes
~~~

## Change the profile and check resource use

Choose `stun` (Binding request), `sip` (OPTIONS), `quic` (Initial-style packet), `dns` (query) or `none`. A profile adds a preliminary datagram to the configured VPN server before a local handshake. The tunnel still uses WireGuard. `JC` independently controls the number of random packets. To disable all extras, select `none` and set `JC` to `0`. For custom packets see `I1` through `I5` in the [README](README.md).

For example, switch to SIP with no additional random packets. The restart briefly interrupts traffic.

~~~routeros
/container/envs/set [find where list="wgrelay" and key="PROFILE"] value="sip"
/container/envs/set [find where list="wgrelay" and key="JC"] value="0"
/container/restart [find where name="wgrelay"]
~~~

Run this while moving data through the tunnel to see the container's actual memory and CPU usage on your device.

~~~routeros
/container/print proplist=name,cpu-usage,memory-current,container-size where name="wgrelay"
~~~

The [hosted VM results](docs/performance-results.md) include CPU, memory, latency and loss measurements plus raw data. The [performance test method](docs/performance-method.md) describes reproduction on Linux. These synthetic loopback measurements do not establish MikroTik forwarding capacity.

## Troubleshooting

* **Download fails** — check DNS, router clock, trusted root certificates, disk space and HTTPS access to `raw.githubusercontent.com`. Keep certificate validation enabled. The installer checks the pinned archive's byte count. For SHA-256 verification before import, use the manual upload.
* **Container exits** — check the CPU image, veth address, disk space, DNS configuration, environment values and container log. After editing environment variables, stop and start the container.
* **TX only** — verify the WireGuard listen port matches `CLIENT`, local source address is `172.31.254.1`, and the container routes through the WAN with source NAT. Check server and router public keys and all server-side parameters for AWG.
* **Small packets work but downloads stall** — check the path MTU. Transport padding `S4` consumes extra bytes on each packet. Server-added encrypted content padding can consume additional space. Lower the WireGuard interface MTU to leave room for both configured maxima and the UDP/IP headers. This affects all peers on that interface.
* **Idle connections go stale** — if inbound reachability across NAT is needed, consider a 25-second persistent keepalive on this peer.

## Rollback and removal

Restore the saved endpoint and port first. Replace the example and verify a direct handshake if the original server supports ordinary WireGuard. For an AWG-only server, restore the previous working setup instead.

~~~routeros
/interface/wireguard/peers/set [find where name="vpn-peer"] endpoint-address=203.0.113.10 endpoint-port=51820
~~~

After moving the peer back, disable automatic startup, stop the relay and wait until it shows stopped.

~~~routeros
/container/set [find where name="wgrelay"] start-on-boot=no
/container/stop [find where name="wgrelay"]
/container/print detail where name="wgrelay"
~~~

For a partial install or permanent removal, verify that every matching object belongs exclusively to this installation. Skip missing items. Removing the container can delete its root directory. Save any files you need first.

~~~routeros
/container/remove [find where name="wgrelay"]
/container/envs/remove [find where list="wgrelay"]
/ip/firewall/nat/remove [find where chain="srcnat" and comment="wgrelay" and src-address=172.31.254.2]
/ip/firewall/filter/remove [find where chain="forward" and comment="wgrelay" and in-interface="veth-wgrelay"]
/ip/address/remove [find where interface="veth-wgrelay" and comment="wgrelay"]
/interface/veth/remove [find where name="veth-wgrelay"]
~~~

Review any extra firewall or route changes separately. Preserve WAN exceptions needed by the direct tunnel. In Files, inspect the chosen storage path and remove only this installation's leftover archive and root directory before reinstalling. The installer refuses to overwrite existing objects.

## MikroTik references

[Container setup and hardware requirements](https://manual.mikrotik.com/docs/containers/) · [VETH networking](https://manual.mikrotik.com/docs/containers/veth/) · [Container CLI](https://manual.mikrotik.com/docs/cli-reference/container/) · [Environment variables](https://manual.mikrotik.com/docs/cli-reference/container/envs/) · [WireGuard peers](https://manual.mikrotik.com/docs/cli-reference/interface/wireguard/peers/)
