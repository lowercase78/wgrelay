# Relay performance measurements

Run the benchmark on a Linux host or hosted Ubuntu virtual machine. It uses only loopback UDP sockets, synthetic transport datagrams and temporary relay processes. It requires no administrator privileges and sends no traffic to external servers.

Build the baseline and candidate with the same Rust version, release profile, target and linker. Keep both executable paths available, then run this from the repository root.

```sh
go run tests/benchmark.go \
  -relay baseline=/absolute/path/to/baseline \
  -relay candidate=/absolute/path/to/candidate \
  -out performance.json
```

The defaults use three repetitions, 64-, 1200- and 1400-byte UDP payloads, offered rates of 25,000 and 100,000 packets per second, and two seconds of offered traffic per trial. A fixed random order spreads time-dependent host contention across variants. An additional direct UDP echo baseline measures the test host and load generator without a relay.

Each trial first measures 300 sequential round trips after 30 warm-up packets. It reports median and 95th percentile latency. The load stage sends paced bursts every millisecond and counts unique echo replies after allowing a short drain period. Loss covers both legs of the echo path. Throughput counts delivered UDP payload bits in one direction and excludes UDP/IP headers. It does not count a round trip twice.

The `wg` scenario forwards ordinary transport datagrams. The `awg` scenario sets `MODE=awg`, `H4=1000-2000` and `S4=32`. This exercises transport header translation and random padding. Synthetic public keys configure the relay. The benchmark performs no tunnel handshake and does not measure payload encryption or decryption.

For a relay with AmneziaWG 3 support, run a separate candidate-only matrix with `-scenarios awg3`. This scenario adds a fixed synthetic 32-byte header-protection key, sets all `S1` through `S4` to `32`, and enables `RANDOM_TRAILERS`. The echo server returns the protected transport packet unchanged, which exercises header protection in both relay directions. Transport payloads remain synthetic. Handshake trailers require the separate interoperability tests. The default matrix stays `wg,awg` so older baseline binaries remain usable.

```sh
go run tests/benchmark.go -relay candidate=/absolute/path/to/candidate \
  -scenarios awg3 -out performance-awg3.json
```

On Linux, the JSON report includes relay CPU time and resident memory from `/proc`. CPU percentage uses one logical CPU as 100 percent, even when the VM has multiple CPUs. The CPU sample covers offered traffic and excludes the final drain period. Memory is sampled at the end of the load stage, with the kernel high-water mark reported separately. The report also records CPU, kernel, Go version and socket buffer limits. The load generator and echo server consume additional CPU outside the relay process.

Use the direct baseline and actual sent rate when interpreting results. A requested rate can exceed the load generator or host capacity. Timer pacing creates small bursts, and the operating system may cap the requested socket buffers. Hosted VM measurements vary with host scheduling and shared resources. They establish repeatable software comparisons on that runner. They do not predict MikroTik or BPi forwarding speed, physical NIC limits, WAN behavior or complete encrypted tunnel performance.

For a shorter smoke test, reduce the matrix.

```sh
go run tests/benchmark.go -relay candidate=/absolute/path/to/wgrelay \
  -sizes 64 -rates 1000 -scenarios wg,awg -repetitions 1 \
  -duration 100ms -latency-samples 10 -out smoke.json
```

All traffic tests have read deadlines, and startup has a ten-second limit. The report is saved after every completed trial. A partial report therefore remains available if a later trial fails.
