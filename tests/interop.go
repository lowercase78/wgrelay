// Run from tests with go run -mod=readonly . /path/to/wgrelay
// Uses real UDP and in-memory TUNs. No network administration privileges needed.
package main

import (
	"bytes"
	"crypto/ecdh"
	"crypto/rand"
	"encoding/base64"
	"encoding/binary"
	"fmt"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"strings"
	"sync/atomic"
	"time"

	aconn "github.com/amnezia-vpn/amneziawg-go/v3/conn"
	awg "github.com/amnezia-vpn/amneziawg-go/v3/device"
	atun "github.com/amnezia-vpn/amneziawg-go/v3/tun/tuntest"
	"golang.org/x/crypto/chacha20"
	"golang.zx2c4.com/wireguard/conn"
	wg "golang.zx2c4.com/wireguard/device"
	"golang.zx2c4.com/wireguard/tun/tuntest"
)

var testPadding = [4]int{15, 18, 20, 25}
var testHeaders = [4][2]uint32{{123456, 123500}, {67543, 67543}, {123123, 123123}, {32345, 32350}}

// protectedBind wraps the official AWG bind to count genuine protected messages
// and issue a deterministic cookie challenge using its public CookieChecker API.
// This exercises the challenge path without overloading a peer or changing it.
type protectedBind struct {
	aconn.Bind
	key                 [32]byte
	checker             awg.CookieChecker
	challenge           bool
	cookies, retries    atomic.Uint32
	trailers, initiated atomic.Uint32
}

func (b *protectedBind) kind(packet []byte) int {
	if len(packet) < 12 {
		return -1
	}
	cipher, err := chacha20.NewUnauthenticatedCipher(b.key[:], packet[:12])
	check(err)
	var mask [4]byte
	cipher.XORKeyStream(mask[:], mask[:])
	for kind, pad := range testPadding {
		if len(packet) < pad+4 {
			continue
		}
		header := binary.LittleEndian.Uint32(packet[pad:]) ^ binary.LittleEndian.Uint32(mask[:])
		if header >= testHeaders[kind][0] && header <= testHeaders[kind][1] {
			return kind
		}
	}
	return -1
}

func (b *protectedBind) Open(port uint16) ([]aconn.ReceiveFunc, uint16, error) {
	fns, actual, err := b.Bind.Open(port)
	if err != nil || !b.challenge {
		return fns, actual, err
	}
	for i, receive := range fns {
		fns[i] = func(packets [][]byte, sizes []int, endpoints []aconn.Endpoint) (int, error) {
			count, err := receive(packets, sizes, endpoints)
			if err != nil {
				return count, err
			}
			for j, size := range sizes[:count] {
				packet := packets[j][:size]
				if size < testPadding[0]+awg.MessageInitiationSize || b.kind(packet) != 0 {
					continue
				}
				message := append([]byte(nil), packet[testPadding[0]:testPadding[0]+awg.MessageInitiationSize]...)
				cipher, err := chacha20.NewUnauthenticatedCipher(b.key[:], packet[:12])
				check(err)
				cipher.XORKeyStream(message, message)
				if !b.checker.CheckMAC1(message) {
					panic("protected client initiation has invalid MAC1")
				}
				source := endpoints[j].DstToBytes()
				if b.checker.CheckMAC2(message, source) {
					b.retries.Add(1)
					continue
				}
				reply, err := b.checker.CreateReply(message, binary.LittleEndian.Uint32(message[4:8]), source, testHeaders[2][0])
				check(err)
				// A seven-byte trailer ensures this cookie always tests stripping,
				// independent of the official peer's randomized trailer length.
				var encoded bytes.Buffer
				check(binary.Write(&encoded, binary.LittleEndian, reply))
				wire := make([]byte, testPadding[2]+awg.MessageCookieReplySize+7)
				_, err = rand.Read(wire)
				check(err)
				copy(wire[testPadding[2]:], encoded.Bytes())
				cipher, err = chacha20.NewUnauthenticatedCipher(b.key[:], wire[:12])
				check(err)
				cookie := wire[testPadding[2] : testPadding[2]+awg.MessageCookieReplySize]
				cipher.XORKeyStream(cookie, cookie)
				check(b.Bind.Send([][]byte{wire}, endpoints[j]))
				b.cookies.Add(1)
				sizes[j] = 0
			}
			return count, nil
		}
	}
	return fns, actual, nil
}

func (b *protectedBind) Send(packets [][]byte, endpoint aconn.Endpoint) error {
	for i, packet := range packets {
		kind := b.kind(packet)
		if kind == 0 {
			b.initiated.Add(1)
		}
		if kind >= 0 && kind < 3 {
			size := [3]int{awg.MessageInitiationSize, awg.MessageResponseSize, awg.MessageCookieReplySize}[kind]
			if len(packet) == testPadding[kind]+size {
				// RandomTrailers allows this. Avoid a one-in-N zero-length
				// random trailer making the coverage probabilistic.
				packets[i] = append(append([]byte(nil), packet...), 0x63)
			}
			b.trailers.Add(1)
		}
	}
	return b.Bind.Send(packets, endpoint)
}

type device interface {
	IpcSet(string) error
	IpcGet() (string, error)
	Up() error
	Close()
}

type peer struct {
	device
	key               *ecdh.PrivateKey
	ip                netip.Addr
	inbound, outbound chan []byte
}

func newPeer(address string, amnezia bool, protected *protectedBind) peer {
	key, err := ecdh.X25519().GenerateKey(rand.Reader)
	check(err)
	ip := netip.MustParseAddr(address)
	if amnezia {
		t := atun.NewChannelTUN()
		var bind aconn.Bind = aconn.NewStdNetBind()
		if protected != nil {
			protected.Bind = bind
			var public awg.NoisePublicKey
			copy(public[:], key.PublicKey().Bytes())
			protected.checker.Init(public)
			bind = protected
		}
		d := awg.NewDevice(t.TUN(), bind, awg.NewLogger(awg.LogLevelError, "awg: "))
		return peer{d, key, ip, t.Inbound, t.Outbound}
	}
	t := tuntest.NewChannelTUN()
	d := wg.NewDevice(t.TUN(), conn.NewStdNetBind(), wg.NewLogger(wg.LogLevelError, "wg: "))
	return peer{d, key, ip, t.Inbound, t.Outbound}
}

func (p peer) start(other peer, options string) string {
	check(p.IpcSet(fmt.Sprintf("private_key=%x\nlisten_port=0\n%spublic_key=%x\nallowed_ip=%s/32\n",
		p.key.Bytes(), options, other.key.PublicKey().Bytes(), other.ip)))
	check(p.Up())
	status, err := p.IpcGet()
	check(err)
	for _, line := range strings.Split(status, "\n") {
		if port, ok := strings.CutPrefix(line, "listen_port="); ok && port != "0" {
			return "127.0.0.1:" + port
		}
	}
	panic("no UDP port assigned")
}

func check(err error) {
	if err != nil {
		panic(err)
	}
}

func transfer(from, to peer, exit <-chan error, size int) {
	// A valid IPv4 UDP packet with deterministic content and a zero UDP
	// checksum exercises real tunnel encryption across different lengths.
	msg := make([]byte, size)
	msg[0], msg[8], msg[9] = 0x45, 64, 17
	binary.BigEndian.PutUint16(msg[2:4], uint16(size))
	copy(msg[12:16], from.ip.AsSlice())
	copy(msg[16:20], to.ip.AsSlice())
	binary.BigEndian.PutUint16(msg[20:22], 1337)
	binary.BigEndian.PutUint16(msg[22:24], 7331)
	binary.BigEndian.PutUint16(msg[24:26], uint16(size-20))
	for i := 28; i < size; i++ {
		msg[i] = byte(i*17 + size)
	}
	var sum uint32
	for i := 0; i < 20; i += 2 {
		sum += uint32(binary.BigEndian.Uint16(msg[i:]))
	}
	for sum > 0xffff {
		sum = sum>>16 + sum&0xffff
	}
	binary.BigEndian.PutUint16(msg[10:12], ^uint16(sum))
	timeout := time.After(12 * time.Second)
	select {
	case from.outbound <- msg:
	case err := <-exit:
		panic(fmt.Sprintf("relay exited: %v", err))
	case <-timeout:
		panic("TUN injection timed out")
	}
	select {
	case received := <-to.inbound:
		if !bytes.Equal(msg, received) {
			panic("packet changed in transit")
		}
	case err := <-exit:
		panic(fmt.Sprintf("relay exited: %v", err))
	case <-timeout:
		panic(fmt.Sprintf("no delivery from %s to %s", from.ip, to.ip))
	}
}

func exercise(binary, mode, profile string) {
	client := newPeer("10.0.0.1", false, nil)
	defer client.Close()
	var protected *protectedBind
	if mode == "awg3" {
		protected = &protectedBind{challenge: profile == "stun"}
		_, err := rand.Read(protected.key[:])
		check(err)
	}
	server := newPeer("10.0.0.2", mode != "wg", protected)
	defer server.Close()
	cmd := exec.Command(binary)
	cmd.Stderr, cmd.Stdout = os.Stderr, os.Stdout
	relayMode := mode
	if relayMode == "awg3" {
		relayMode = "awg"
	}
	cmd.Env = []string{"MODE=" + relayMode, "PROFILE=" + profile, "JMIN=50", "JMAX=400"}
	if root := os.Getenv("SystemRoot"); root != "" {
		cmd.Env = append(cmd.Env, "SystemRoot="+root)
	}
	options := ""
	if mode != "wg" {
		cmd.Env = append(cmd.Env, "JC=2",
			"CLIENT_PUBLIC_KEY="+base64.StdEncoding.EncodeToString(client.key.PublicKey().Bytes()),
			"SERVER_PUBLIC_KEY="+base64.StdEncoding.EncodeToString(server.key.PublicKey().Bytes()))
		for _, value := range []string{"S1=15", "S2=18", "S3=20", "S4=25", "H1=123456-123500", "H2=67543", "H3=123123", "H4=32345-32350"} {
			cmd.Env = append(cmd.Env, value)
			options += strings.ToLower(value) + "\n"
		}
	} else {
		cmd.Env = append(cmd.Env, "JC=3")
	}
	if protected != nil {
		cmd.Env = append(cmd.Env, "HEADER_PROTECTION_KEY="+base64.StdEncoding.EncodeToString(protected.key[:]), "RANDOM_TRAILERS=true")
		options += fmt.Sprintf("header_protection_key=%x\nrandom_trailers=true\ncontent_padding_addition=17-37\n", protected.key)
	}
	local := client.start(server, "")
	remote := server.start(client, options)
	sock, err := net.ListenPacket("udp4", "127.0.0.1:0")
	check(err)
	listen := sock.LocalAddr().String()
	check(client.IpcSet(fmt.Sprintf("public_key=%x\nendpoint=%s\n", server.key.PublicKey().Bytes(), listen)))
	cmd.Env = append(cmd.Env, "LISTEN="+listen, "CLIENT="+local, "SERVER="+remote)
	check(sock.Close())
	check(cmd.Start())
	exit := make(chan error, 1)
	go func() { exit <- cmd.Wait(); close(exit) }()
	defer func() { _ = cmd.Process.Kill(); <-exit }()
	time.Sleep(200 * time.Millisecond)
	for _, size := range []int{32, 64, 256, 512, 1000, 1200, 1300, 1380, 28, 64} {
		transfer(client, server, exit, size)
		transfer(server, client, exit, size)
	}
	fmt.Printf("PASS %s/%s: handshake and 10 packets each way\n", mode, profile)
	if protected != nil {
		if protected.trailers.Load() == 0 {
			panic("protected handshake trailer was not exercised")
		}
		if protected.challenge {
			if protected.cookies.Load() == 0 || protected.retries.Load() == 0 {
				panic("protected cookie challenge and accepted MAC2 retry were not exercised")
			}
			fmt.Println("PASS AWG3 protected cookie challenge, trailer and MAC2 retry")
			// The official peer rate-limits new initiations for five seconds.
			time.Sleep(5500 * time.Millisecond)
			var public awg.NoisePublicKey
			copy(public[:], client.key.PublicKey().Bytes())
			before, err := server.IpcGet()
			check(err)
			check(server.device.(*awg.Device).LookupPeer(public).SendHandshakeInitiation(false))
			deadline := time.Now().Add(12 * time.Second)
			for {
				after, err := server.IpcGet()
				check(err)
				if handshakeTime(after) != handshakeTime(before) {
					break
				}
				if time.Now().After(deadline) {
					panic("server-initiated protected rekey timed out")
				}
				time.Sleep(20 * time.Millisecond)
			}
			transfer(server, client, exit, 1200)
			transfer(client, server, exit, 1200)
			if protected.initiated.Load() == 0 {
				panic("server did not send a protected initiation")
			}
			fmt.Println("PASS AWG3 server-initiated protected rekey and bidirectional data")
		}
	}
}

func handshakeTime(status string) string {
	var value string
	for _, line := range strings.Split(status, "\n") {
		if strings.HasPrefix(line, "last_handshake_time_") {
			value += line
		}
	}
	return value
}

func main() {
	if len(os.Args) != 2 {
		panic("usage: go run . /path/to/wgrelay")
	}
	for _, mode := range []string{"wg", "awg", "awg3"} {
		for _, profile := range []string{"quic", "dns", "stun", "sip"} {
			exercise(os.Args[1], mode, profile)
		}
	}
}
