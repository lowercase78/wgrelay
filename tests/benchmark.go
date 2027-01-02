//go:build ignore

// Run with go run benchmark.go -relay baseline=/path/old -relay candidate=/path/new -out results.json.
// Uses synthetic transport datagrams over loopback and never contacts a VPN server.
package main

import (
	"bufio"
	"bytes"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"math/rand"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

type relays []string

func (r *relays) String() string         { return strings.Join(*r, ",") }
func (r *relays) Set(value string) error { *r = append(*r, value); return nil }

type variant struct{ label, binary string }
type trial struct {
	variant                variant
	scenario               string
	size, rate, repetition int
}
type sample struct {
	Variant         string   `json:"variant"`
	Scenario        string   `json:"scenario"`
	PacketBytes     int      `json:"packet_bytes"`
	OfferedPPS      int      `json:"offered_pps"`
	Repetition      int      `json:"repetition"`
	Sent            uint64   `json:"sent"`
	Received        uint64   `json:"received"`
	Duplicates      uint64   `json:"duplicates"`
	SendErrors      uint64   `json:"send_errors"`
	Invalid         uint64   `json:"invalid"`
	DurationSeconds float64  `json:"duration_seconds"`
	DeliveredPPS    float64  `json:"delivered_pps"`
	ActualSentPPS   float64  `json:"actual_sent_pps"`
	DeliveredMbps   float64  `json:"delivered_mbps_one_direction"`
	LossPercent     float64  `json:"loss_percent"`
	RTTMedianUS     float64  `json:"rtt_median_us"`
	RTTP95US        float64  `json:"rtt_p95_us"`
	RTTSamples      int      `json:"rtt_samples"`
	RelayCPUPercent *float64 `json:"relay_cpu_percent_of_one_core,omitempty"`
	RelayCPUMS      *float64 `json:"relay_cpu_ms,omitempty"`
	RelayRSSKiB     *uint64  `json:"relay_rss_kib,omitempty"`
	RelayPeakRSSKiB *uint64  `json:"relay_peak_rss_kib,omitempty"`
}
type report struct {
	CreatedUTC string         `json:"created_utc"`
	Metadata   map[string]any `json:"metadata"`
	Samples    []sample       `json:"samples"`
}

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func socket() *net.UDPConn {
	conn, err := net.ListenUDP("udp4", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1)})
	check(err)
	check(conn.SetReadBuffer(4 << 20))
	check(conn.SetWriteBuffer(4 << 20))
	return conn
}
func ints(text string) []int {
	var result []int
	for _, part := range strings.Split(text, ",") {
		n, err := strconv.Atoi(part)
		check(err)
		result = append(result, n)
	}
	return result
}
func processCPU(pid int, ticks float64) (float64, bool) {
	data, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err != nil {
		return 0, false
	}
	end := strings.LastIndexByte(string(data), ')')
	if end < 0 {
		return 0, false
	}
	fields := strings.Fields(string(data)[end+1:])
	if len(fields) < 13 {
		return 0, false
	}
	user, e1 := strconv.ParseFloat(fields[11], 64)
	system, e2 := strconv.ParseFloat(fields[12], 64)
	return (user + system) / ticks, e1 == nil && e2 == nil
}
func processMemory(pid int) (rss, peak uint64, ok bool) {
	data, err := os.ReadFile(fmt.Sprintf("/proc/%d/status", pid))
	if err != nil {
		return
	}
	for _, line := range strings.Split(string(data), "\n") {
		fields := strings.Fields(line)
		if len(fields) < 2 {
			continue
		}
		if fields[0] == "VmRSS:" {
			rss, _ = strconv.ParseUint(fields[1], 10, 64)
			ok = true
		}
		if fields[0] == "VmHWM:" {
			peak, _ = strconv.ParseUint(fields[1], 10, 64)
		}
	}
	return
}
func config(settings map[string]string) []string {
	names := map[string]bool{}
	for _, name := range []string{"LISTEN", "CLIENT", "SERVER", "MODE", "PROFILE", "JC", "JMIN", "JMAX", "CLIENT_PUBLIC_KEY", "SERVER_PUBLIC_KEY", "PRIVATE_KEY", "PRESHARED_KEY", "HEADER_PROTECTION_KEY", "RANDOM_TRAILERS"} {
		names[name] = true
	}
	for _, prefix := range []string{"H", "S", "I"} {
		for i := 1; i <= 5; i++ {
			names[fmt.Sprintf("%s%d", prefix, i)] = true
		}
	}
	var result []string
	for _, value := range os.Environ() {
		name, _, _ := strings.Cut(value, "=")
		if !names[name] {
			result = append(result, value)
		}
	}
	for name, value := range settings {
		result = append(result, name+"="+value)
	}
	return result
}

func exercise(t trial, duration time.Duration, latencySamples int, ticks float64) sample {
	client, server := socket(), socket()
	defer client.Close()
	defer server.Close()
	target := server.LocalAddr().(*net.UDPAddr)
	var echo sync.WaitGroup
	echo.Add(1)
	go func() {
		defer echo.Done()
		packet := make([]byte, 65536)
		for {
			n, source, err := server.ReadFromUDP(packet)
			if err != nil {
				return
			}
			_, _ = server.WriteToUDP(packet[:n], source)
		}
	}()
	defer func() { server.Close(); echo.Wait() }()
	var process *exec.Cmd
	if t.variant.binary != "" {
		reserved := socket()
		target = reserved.LocalAddr().(*net.UDPAddr)
		reserved.Close()
		settings := map[string]string{"LISTEN": target.String(), "CLIENT": client.LocalAddr().String(), "SERVER": server.LocalAddr().String(), "PROFILE": "none", "JC": "0", "MODE": "wg"}
		if t.scenario == "awg" || t.scenario == "awg3" {
			settings["MODE"] = "awg"
			key := base64.StdEncoding.EncodeToString(bytes.Repeat([]byte{42}, 32))
			settings["CLIENT_PUBLIC_KEY"], settings["SERVER_PUBLIC_KEY"] = key, key
			settings["H4"], settings["S4"] = "1000-2000", "32"
		}
		if t.scenario == "awg3" {
			for i := 1; i <= 4; i++ {
				settings[fmt.Sprintf("S%d", i)] = "32"
			}
			settings["HEADER_PROTECTION_KEY"] = base64.StdEncoding.EncodeToString(bytes.Repeat([]byte{17}, 32))
			settings["RANDOM_TRAILERS"] = "true"
		}
		process = exec.Command(t.variant.binary)
		process.Env = config(settings)
		stderr, err := process.StderrPipe()
		check(err)
		check(process.Start())
		defer func() { _ = process.Process.Kill(); _ = process.Wait() }()
		ready := make(chan error, 1)
		go func() {
			reader := bufio.NewReader(stderr)
			line, err := reader.ReadString('\n')
			if err == nil && !strings.Contains(line, " ready |") {
				err = fmt.Errorf("relay startup: %s", line)
			}
			ready <- err
			_, _ = io.Copy(io.Discard, reader)
		}()
		select {
		case err := <-ready:
			check(err)
		case <-time.After(10 * time.Second):
			panic("relay readiness timed out")
		}
	}
	packet := make([]byte, t.size)
	packet[0] = 4
	check(client.SetWriteDeadline(time.Now().Add(10 * time.Second)))
	receivedPacket := make([]byte, 65536)
	latency := make([]float64, 0, latencySamples)
	for i := 0; i < latencySamples+30; i++ {
		binary.LittleEndian.PutUint64(packet[8:16], uint64(i))
		check(client.SetReadDeadline(time.Now().Add(time.Second)))
		started := time.Now()
		_, err := client.WriteToUDP(packet, target)
		check(err)
		n, _, err := client.ReadFromUDP(receivedPacket)
		check(err)
		if !bytes.Equal(packet, receivedPacket[:n]) {
			panic("invalid echo during latency test")
		}
		if i >= 30 {
			latency = append(latency, float64(time.Since(started).Nanoseconds())/1000)
		}
	}
	sort.Float64s(latency)
	result := sample{Variant: t.variant.label, Scenario: t.scenario, PacketBytes: t.size, OfferedPPS: t.rate, Repetition: t.repetition, RTTMedianUS: latency[len(latency)/2], RTTP95US: latency[(len(latency)-1)*95/100], RTTSamples: len(latency)}
	count := int(float64(t.rate) * duration.Seconds())
	seen := make([]bool, count)
	var receive sync.WaitGroup
	receive.Add(1)
	check(client.SetReadDeadline(time.Now().Add(duration + 400*time.Millisecond)))
	check(client.SetWriteDeadline(time.Now().Add(duration + 2*time.Second)))
	go func() {
		defer receive.Done()
		for {
			n, _, err := client.ReadFromUDP(receivedPacket)
			if err != nil {
				if e, ok := err.(net.Error); ok && e.Timeout() {
					return
				}
				panic(err)
			}
			if n != t.size || receivedPacket[0] != 4 {
				result.Invalid++
				continue
			}
			sequence := binary.LittleEndian.Uint64(receivedPacket[8:16])
			if sequence >= uint64(count) {
				result.Invalid++
				continue
			}
			if seen[sequence] {
				result.Duplicates++
			} else {
				seen[sequence] = true
				result.Received++
			}
		}
	}()
	cpuBefore, cpuOK := 0.0, false
	if process != nil {
		cpuBefore, cpuOK = processCPU(process.Process.Pid, ticks)
	}
	start := time.Now()
	// Millisecond pacing amortizes timer overhead. All variants see the same bursts.
	sequence := 0
	ticker := time.NewTicker(time.Millisecond)
	for elapsed := time.Duration(0); elapsed < duration; elapsed = time.Since(start) {
		due := int(float64(t.rate) * elapsed.Seconds())
		if due > count {
			due = count
		}
		for sequence < due {
			binary.LittleEndian.PutUint64(packet[8:16], uint64(sequence))
			_, err := client.WriteToUDP(packet, target)
			if err != nil {
				result.SendErrors++
			} else {
				result.Sent++
			}
			sequence++
		}
		<-ticker.C
	}
	ticker.Stop()
	result.DurationSeconds = time.Since(start).Seconds()
	// CPU is sampled at the end of offered traffic. Drain time is excluded.
	if process != nil {
		if after, ok := processCPU(process.Process.Pid, ticks); ok && cpuOK {
			cpu := (after - cpuBefore) * 100 / result.DurationSeconds
			ms := (after - cpuBefore) * 1000
			result.RelayCPUPercent, result.RelayCPUMS = &cpu, &ms
		}
		if rss, peak, ok := processMemory(process.Process.Pid); ok {
			result.RelayRSSKiB, result.RelayPeakRSSKiB = &rss, &peak
		}
	}
	receive.Wait()
	if result.Received > result.Sent {
		panic("more unique replies than transmitted packets")
	}
	result.DeliveredPPS = float64(result.Received) / result.DurationSeconds
	result.ActualSentPPS = float64(result.Sent) / result.DurationSeconds
	result.DeliveredMbps = result.DeliveredPPS * float64(t.size) * 8 / 1e6
	if result.Sent > 0 {
		result.LossPercent = 100 * float64(result.Sent-result.Received) / float64(result.Sent)
	}
	fmt.Printf("%s %s bytes=%d target=%d rep=%d received=%d/%d loss=%.2f%% mbps=%.2f rtt-p50=%.1fus p95=%.1fus\n", result.Variant, result.Scenario, t.size, t.rate, t.repetition, result.Received, result.Sent, result.LossPercent, result.DeliveredMbps, result.RTTMedianUS, result.RTTP95US)
	return result
}

func main() {
	var binaries relays
	flag.Var(&binaries, "relay", "label=/absolute/path/to/binary, repeat for comparisons")
	out := flag.String("out", "benchmark.json", "JSON output file")
	sizes := flag.String("sizes", "64,1200,1400", "comma separated transport UDP payload sizes")
	rates := flag.String("rates", "25000,100000", "comma separated offered packets per second")
	scenarios := flag.String("scenarios", "wg,awg", "comma separated wg,awg,awg3; awg3 needs a compatible relay")
	repetitions := flag.Int("repetitions", 3, "repeated trials per configuration")
	duration := flag.Duration("duration", 2*time.Second, "offered traffic duration per trial")
	latency := flag.Int("latency-samples", 300, "sequential RTT samples per trial")
	flag.Parse()
	if *duration <= 0 || *duration > time.Minute || *repetitions < 1 || *latency < 1 {
		panic("invalid benchmark duration or sample count")
	}
	variants := []variant{{label: "direct"}}
	for _, value := range binaries {
		label, path, ok := strings.Cut(value, "=")
		if !ok || label == "" || label == "direct" {
			panic("relay must be unique-label=/path/to/binary")
		}
		absolute, err := filepath.Abs(path)
		check(err)
		variants = append(variants, variant{label, absolute})
	}
	if len(variants) == 1 {
		panic("supply at least one -relay label=binary")
	}
	metadata := map[string]any{"os": runtime.GOOS, "architecture": runtime.GOARCH, "go": runtime.Version(), "logical_cpus": runtime.NumCPU(), "gomaxprocs": runtime.GOMAXPROCS(0), "duration_seconds": duration.Seconds(), "repetitions": *repetitions, "latency_samples": *latency, "pacing": "1ms bursts; loss covers complete echo round trip", "throughput": "UDP payload bits delivered in one direction; excludes IP/UDP headers", "scope": "synthetic WireGuard transport datagrams; no encryption, TUN, physical NIC or internet traffic"}
	for _, name := range []string{"/proc/cpuinfo", "/proc/meminfo", "/proc/sys/net/core/rmem_max", "/proc/sys/net/core/wmem_max", "/proc/version"} {
		if b, err := os.ReadFile(name); err == nil {
			metadata[name] = string(b)
		}
	}
	ticks := 100.0
	if b, err := exec.Command("getconf", "CLK_TCK").Output(); err == nil {
		n, e := strconv.ParseFloat(strings.TrimSpace(string(b)), 64)
		if e == nil && n > 0 {
			ticks = n
		}
	}
	metadata["linux_clock_ticks_per_second"] = ticks
	metadata["relay_versions"] = map[string]string{}
	metadata["relay_sha256"] = map[string]string{}
	for _, v := range variants[1:] {
		b, err := exec.Command(v.binary, "--version").CombinedOutput()
		check(err)
		metadata["relay_versions"].(map[string]string)[v.label] = strings.TrimSpace(string(b))
		b, err = os.ReadFile(v.binary)
		check(err)
		metadata["relay_sha256"].(map[string]string)[v.label] = fmt.Sprintf("%x", sha256.Sum256(b))
	}
	var trials []trial
	for _, scenario := range strings.Split(*scenarios, ",") {
		if scenario != "wg" && scenario != "awg" && scenario != "awg3" {
			panic("unknown scenario")
		}
		for _, size := range ints(*sizes) {
			if size < 32 || size > 60000 {
				panic("packet size must be 32..60000")
			}
			for _, rate := range ints(*rates) {
				if rate < 1 || rate > 1000000 {
					panic("rate must be 1..1000000")
				}
				for repetition := 1; repetition <= *repetitions; repetition++ {
					for _, v := range variants {
						trials = append(trials, trial{v, scenario, size, rate, repetition})
					}
				}
			}
		}
	}
	rand.New(rand.NewSource(34719)).Shuffle(len(trials), func(i, j int) { trials[i], trials[j] = trials[j], trials[i] })
	result := report{CreatedUTC: time.Now().UTC().Format(time.RFC3339), Metadata: metadata}
	for _, t := range trials {
		result.Samples = append(result.Samples, exercise(t, *duration, *latency, ticks))
		data, err := json.MarshalIndent(result, "", "  ")
		check(err)
		check(os.WriteFile(*out, append(data, '\n'), 0644))
	}
}
