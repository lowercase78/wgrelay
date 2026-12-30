// Run from tests with go run -mod=readonly . /path/to/wgrelay
// Uses real UDP and in-memory TUNs. No network administration privileges needed.
package main

import (
	"bytes"
	"crypto/ecdh"
	"crypto/rand"
	"encoding/base64"
	"fmt"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"strings"
	"time"

	aconn "github.com/amnezia-vpn/amneziawg-go/v3/conn"
	awg "github.com/amnezia-vpn/amneziawg-go/v3/device"
	atun "github.com/amnezia-vpn/amneziawg-go/v3/tun/tuntest"
	"golang.zx2c4.com/wireguard/conn"
	wg "golang.zx2c4.com/wireguard/device"
	"golang.zx2c4.com/wireguard/tun/tuntest"
)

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

func newPeer(address string, amnezia bool) peer {
	key, err := ecdh.X25519().GenerateKey(rand.Reader)
	check(err)
	ip := netip.MustParseAddr(address)
	if amnezia {
		t := atun.NewChannelTUN()
		d := awg.NewDevice(t.TUN(), aconn.NewStdNetBind(), awg.NewLogger(awg.LogLevelError, "awg: "))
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

func transfer(from, to peer, exit <-chan error) {
	msg := tuntest.Ping(to.ip, from.ip)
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
	client := newPeer("10.0.0.1", false)
	defer client.Close()
	server := newPeer("10.0.0.2", mode == "awg")
	defer server.Close()
	cmd := exec.Command(binary)
	cmd.Stderr, cmd.Stdout = os.Stderr, os.Stdout
	cmd.Env = []string{"MODE=" + mode, "PROFILE=" + profile, "JMIN=50", "JMAX=400"}
	options := ""
	if mode == "awg" {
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
	for i := 0; i < 10; i++ {
		transfer(client, server, exit)
		transfer(server, client, exit)
	}
	fmt.Printf("PASS %s/%s: handshake and 10 packets each way\n", mode, profile)
}

func main() {
	if len(os.Args) != 2 {
		panic("usage: go run . /path/to/wgrelay")
	}
	for _, mode := range []string{"wg", "awg"} {
		for _, profile := range []string{"quic", "dns", "stun", "sip"} {
			exercise(os.Args[1], mode, profile)
		}
	}
}
