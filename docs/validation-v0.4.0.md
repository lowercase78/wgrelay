# v0.4.0 validation

Validation completed on January 2, 2027 using hosted CI and a disposable local RouterOS CHR virtual machine.

## Hosted builds and protocol tests

The [completed platform run](https://github.com/lowercase78/wgrelay/actions/runs/53287120329) passed every build and test job. It used commit `ed9ab69cf1a7ea2055f6afdacb6dbcee900a4d19`. Its Rust source, dependencies, tests, Dockerfiles and build workflow are identical to implementation commit `ea4de7616eba05145150f6ef261cfd1a14dfbd1c`. The intervening change updated the installer.

- Linux AMD64 ran natively. Linux ARM64, ARMv7 and ARMv5 ran under QEMU user emulation.
- Windows x64 and ARM64 and macOS Intel and Apple Silicon ran on corresponding hosted runners.
- All 14 Rust unit tests passed. CLI, hostname resolution, invalid configuration and packet-profile regression tests passed.
- Each packaged executable passed 12 mode/profile combinations against ordinary WireGuard and official `amneziawg-go/v3 v3.1.20261221` peers.
- AWG 3 checks exercised protected handshakes and transport headers, incoming handshake trailers, varied payload sizes, server encrypted content padding, protected cookie challenges, accepted MAC2 retries and server-initiated rekeying.
- Source-built Docker images and a loaded Docker archive passed the host-networking example tests.

The [registry publication run](https://github.com/lowercase78/wgrelay/actions/runs/53286301214) passed Linux and Docker tests before publishing `ghcr.io/lowercase78/wgrelay:0.4.0` for four Linux architectures. Its anonymous public manifest was verified after publication.

| Platform | Manifest |
| --- | --- |
| Multi-platform index | `sha256:fc836026ea0a2abb638abb80d0bdf86fba2e055905118e8ec86004e3a0a90031` |
| Linux AMD64 | `sha256:ccd6db488670bab179304980213a21831d4212fbdd857ed3899ed509a47794e0` |
| Linux ARM64 | `sha256:cc13f7fbacb2b4e32ccb0032ea1961e1479c4f915dbdf7f4e7ac67185f64d2b9` |
| Linux ARMv7 | `sha256:c94e52982bcc0a6cc0ffb16be4c8cb2a64fd52919cd9a9c37e02c83403873047` |
| Linux ARMv5 | `sha256:6905fc2c002f54eb4746acab678f98c70e75b42fbe458e635970443c7bf76d2a` |

## RouterOS CHR

RouterOS 7.25.3 CHR under QEMU software emulation ran the unchanged [published installer](https://github.com/lowercase78/wgrelay/blob/01f001d8a7183388c53a22d7db8f9cb96a056bb5/install.rsc). It resolved a configured hostname using a lab DNS record, fetched the final AMD64 container archive from image commit `20c174478f817bbbcf8aec8932062ad19047ef67` over public HTTPS with certificate validation enabled and redirects disabled, checked its 512,000-byte size and started the container. The archive's independently verified SHA-256 is `34cc2dfc786d0824e8a00164666760c29e71fea431bf7262466e4d1f9a9b9a41`.

After applying the documented AWG settings, native RouterOS WireGuard connected through WGRelay to an official AWG 3 server with header protection, random trailers and encrypted content padding enabled. The relay used `MODE=awg`, `PROFILE=stun` and `JC=3`. The upstream server ran locally in the disposable lab.

Five pings with 56-byte payloads and five with 1400-byte payloads succeeded, with zero measured loss. The final container memory observation was 448 KiB. An earlier local build passed the same ping sizes with observations of 476–720 KiB. The large-packet test omitted the DF option, so it does not establish an unfragmented path MTU.

The local VM and temporary server processes were stopped after testing. Logs remain in the local test workspace.

## Performance and limits

The [hosted performance report](performance-results.md) includes the full comparison and raw reports from 144 short trials. The candidate reduced CPU use for the tested AWG framing configuration by approximately 11–12% at 25,000 offered packets per second, with zero measured loss at that rate. The final VM saturated one relay CPU core at 100,000 offered packets per second and dropped packets.

These tests establish interoperability for the recorded configurations. They do not establish physical MikroTik or BPi throughput, internet-path latency, DPI resistance, unfragmented WAN MTU, long-running stability or behavior under every possible server configuration. Optional AWG 3 `RelayPath` metadata and locally generated padding inside encrypted tunnel contents remain unsupported.
