# Hosted VM performance results

The candidate reduced CPU use for the tested AWG framing configuration by approximately 11–12% at 25,000 offered packets per second. Every trial at that rate completed without measured packet loss. Ordinary WireGuard changes were small.

At 100,000 offered packets per second, the relay saturated one logical CPU and dropped packets. These results describe loopback forwarding on the recorded VM. They do not establish lossless capacity on a MikroTik or BPi device.

## Reproduction and source

The [final hosted run](https://github.com/lowercase78/wgrelay/actions/runs/53286049222) completed successfully on January 2, 2027.

| Item | Value |
| --- | --- |
| Baseline source | `235d3829cf1834e7e90a9215c688e99481cb8337` |
| Candidate source | `ea4de7616eba05145150f6ef261cfd1a14dfbd1c` |
| CPU presented to VM | AMD EPYC 9V74 |
| Logical CPUs | 4 |
| Kernel | Linux `7.0.0-1024-azure` |
| Rust compiler | `1.100.1` |
| Build target | `x86_64-unknown-linux-musl` |
| Go runtime | `1.25.0` |

Both executables used the same compiler, target and release profile. The candidate buffers operating-system random bytes, reducing operating-system reads for random padding and ranged packet headers. It also adds AmneziaWG 3 header protection and trailer support.

The matrix used three repetitions per configuration, shuffled trial order, 64-, 1200- and 1400-byte UDP payloads, and two seconds of offered traffic per trial. An additional direct UDP echo path measured the host without a relay.

Read the [measurement method](performance-method.md) for commands and metric definitions. The reports preserve individual trials, environment information and executable checksums.

- [WireGuard and AWG raw results](performance/results.json)
- [AmneziaWG 3 raw results](performance/awg3-results.json)

## CPU use without measured loss

At 25,000 offered packets per second, all individual trials across all modes and variants had zero measured loss. Table values are medians of three trials. CPU percentage uses one logical CPU as 100%.

| Mode | UDP payload bytes | Baseline CPU | Candidate CPU |
| --- | ---: | ---: | ---: |
| WireGuard | 64 | 30.49% | 30.49% |
| WireGuard | 1200 | 32.50% | 31.98% |
| WireGuard | 1400 | 33.00% | 31.99% |
| AWG | 64 | 34.98% | 31.00% |
| AWG | 1200 | 36.50% | 32.50% |
| AWG | 1400 | 36.99% | 32.48% |
| AmneziaWG 3 | 64 | Unsupported | 34.00% |
| AmneziaWG 3 | 1200 | Unsupported | 35.00% |
| AmneziaWG 3 | 1400 | Unsupported | 34.99% |

The AWG scenario uses ranged `H4` values and `S4=32`. Its approximately 11–12% CPU reduction supports retaining the random-byte buffering optimization. The smaller ordinary WireGuard differences do not support a substantial performance claim.

AmneziaWG 3 at 1400 bytes delivered approximately 279.8 Mbps of UDP payload at this offered rate, with zero measured loss and 34.99% CPU. This is a synthetic loopback measurement.

## Saturation and packet loss

At 100,000 offered packets per second, both relay versions approached 100% of one logical CPU. The candidate's actual sending rates across individual trials ranged from 99,851 to 99,962 packets per second.

Loss covers the complete echo round trip. Delivered packet rates count unique echo replies. Table values are medians of three trials.

| Mode | Bytes | Baseline delivered pps | Candidate delivered pps | Baseline loss | Candidate loss |
| --- | ---: | ---: | ---: | ---: | ---: |
| WireGuard | 64 | 89,570 | 90,021 | 10.38% | 9.94% |
| WireGuard | 1200 | 86,682 | 87,160 | 13.28% | 12.79% |
| WireGuard | 1400 | 85,554 | 87,109 | 14.41% | 12.85% |
| AWG | 64 | 78,314 | 87,276 | 21.64% | 12.68% |
| AWG | 1200 | 72,294 | 86,173 | 27.67% | 13.78% |
| AWG | 1400 | 73,276 | 86,181 | 26.68% | 13.77% |
| AmneziaWG 3 | 64 | — | 82,365 | — | 17.59% |
| AmneziaWG 3 | 1200 | — | 79,323 | — | 20.63% |
| AmneziaWG 3 | 1400 | — | 79,191 | — | 20.76% |

At this load, median CPU use was approximately 99.5–100% for the candidate and baseline across all payload sizes. CPU percentage alone therefore hides the AWG forwarding improvement.

AWG CPU time per delivered echo round trip decreased from approximately 12.70–13.76 microseconds to 11.40–11.55 microseconds. Each echo includes both relay directions. CPU is sampled during offered traffic, while reply counting includes the short drain period, so this normalization is approximate.

The direct UDP baseline had zero median loss in every group. Its worst individual trial lost 0.071%. The larger relay losses therefore occurred while the relay process was saturated.

## Memory and latency

Candidate resident memory across all individual trials ranged from 452 to 544 KiB. These short tests do not establish long-term memory stability.

Sequential RTT samples were collected before each load stage. Candidate median RTT values across groups were approximately 47–58 microseconds. Direct UDP was approximately 15 microseconds. These figures do not measure latency under saturation.

## Limits

The benchmark sends synthetic transport datagrams. It excludes tunnel payload encryption and decryption, TUN processing, physical NICs and internet paths. Throughput counts delivered UDP payload bits in one direction and excludes UDP/IP headers.

The AmneziaWG 3 scenario exercises protected transport headers in both directions. It enables trailer acceptance, but transport packets do not exercise handshake trailers. The interoperability tests provide that coverage separately.

The load generator and echo server consume CPU outside the relay process. Timer pacing creates millisecond bursts, and the operating system caps socket buffers. Hosted VM scheduling and CPU differences affect absolute results.

The 100,000-packet results include substantial loss and must not be presented as lossless throughput. Hardware measurements remain necessary for BPi and MikroTik capacity planning.

## Separate corroborating run

An [earlier successful run](https://github.com/lowercase78/wgrelay/actions/runs/53285613828) used an Intel Xeon Platinum 8573C VM and candidate commit `a5ca4f3dba641373b49b1794db4d332199f43555`.

That VM was faster. At 100,000 offered packets per second, the AWG configuration used approximately 9–11% less CPU with the candidate. Ordinary WireGuard CPU use remained similar. This separately supports the AWG optimization, while the different CPU prevents combining its absolute measurements with the final run.
