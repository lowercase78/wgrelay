#!/usr/bin/env python3
"""Check CLI, UDP framing and source filtering independently of the tunnel tests."""
import os
import queue
import re
import select
import socket
import subprocess
import sys
import threading
from contextlib import ExitStack
from pathlib import Path


def environment(**settings):
    # Start with only the requested configuration and Windows' system directory.
    if os.name == 'nt':
        settings['SystemRoot'] = os.environ['SystemRoot']
    return settings


def exercise_cli(binary):
    manifest = Path(__file__).resolve().parents[1] / 'Cargo.toml'
    version = re.search(rb'^version = "([^"]+)"', manifest.read_bytes(), re.M)[1]
    for arg in ('--version', '-V', '--help', '-h'):
        result = subprocess.run([binary, arg], env=environment(), capture_output=True,
                                timeout=10, check=True)
        if arg in ('--version', '-V'):
            assert result.stdout.strip() == b'wgrelay ' + version, result
        else:
            for key in (b'LISTEN', b'CLIENT', b'SERVER'):
                assert key in result.stdout, result
    result = subprocess.run([binary, '--unknown'], env=environment(), capture_output=True, timeout=10)
    assert result.returncode == 2 and b'--help' in result.stderr, result
    print('PASS command-line help, version and invalid argument')


def endpoint(sock):
    return '%s:%d' % sock.getsockname()


def no_data(sock):
    sock.settimeout(0.10)
    try:
        raise AssertionError(f'unexpected packet from {sock.recvfrom(2048)[1]}')
    except socket.timeout:
        pass
    finally:
        sock.settimeout(2)


def ready(proc):
    lines = queue.Queue()
    threading.Thread(target=lambda: lines.put(proc.stderr.readline()), daemon=True).start()
    try:
        line = lines.get(timeout=10)
    except queue.Empty:
        proc.kill()
        raise AssertionError('relay did not report readiness within 10 seconds')
    assert b'ready' in line, line


def exercise_hostname(binary):
    with ExitStack() as stack:
        def port(family=socket.AF_INET, address='127.0.0.1', number=0):
            sock = stack.enter_context(socket.socket(family, socket.SOCK_DGRAM))
            if family == socket.AF_INET6:
                sock.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
            sock.bind((address, number))
            sock.settimeout(2)
            return sock

        client, temp = port(), port()
        local = temp.getsockname()
        # Listen on each localhost address so the test accepts the resolver's
        # IPv4/IPv6 ordering on Windows, macOS and Linux.
        servers = []
        addresses = set()
        server_port = 0
        for family, _, _, _, address in socket.getaddrinfo(
                'localhost', 0, type=socket.SOCK_DGRAM):
            if (family, address[0]) in addresses:
                continue
            addresses.add((family, address[0]))
            server = port(family, address[0], server_port)
            servers.append(server)
            server_port = server.getsockname()[1]
        assert servers, 'localhost has no usable addresses'
        settings = environment(CLIENT=endpoint(client), LISTEN=endpoint(temp),
                               SERVER=f'localhost:{server_port}', PROFILE='none', JC='0')
        temp.close()
        proc = stack.enter_context(subprocess.Popen([binary], env=settings, stderr=subprocess.PIPE))
        stack.callback(proc.kill)
        ready(proc)
        initiation = bytes([1]) + bytes(147)
        client.sendto(initiation, local)
        received, _, _ = select.select(servers, [], [], 2)
        assert len(received) == 1, 'hostname endpoint did not receive the initiation'
        server = received[0]
        data, remote = server.recvfrom(2048)
        assert data == initiation, data
        response = bytes([2]) + bytes(91)
        server.sendto(response, remote)
        assert client.recvfrom(2048) == (response, local)
        print('PASS hostname endpoint and bidirectional UDP')

    # An overlong DNS label fails locally without requiring public DNS access.
    settings['SERVER'] = 'x' * 256 + '.invalid:51820'
    result = subprocess.run([binary], env=settings, capture_output=True, timeout=10)
    assert result.returncode == 1 and b'SERVER requires a resolvable host:port' in result.stderr, result
    assert b'ready' not in result.stderr, result
    print('PASS hostname resolution failure')


def exercise(binary, profile):
    with ExitStack() as stack:
        def port():
            s = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            s.bind(('127.0.0.1', 0))
            s.settimeout(2)
            return s
        client, server, other, temp = port(), port(), port(), port()
        local = temp.getsockname()
        settings = environment(CLIENT=endpoint(client), LISTEN=endpoint(temp), SERVER=endpoint(server),
                               PROFILE=profile, JC='2', JMIN='63', JMAX='63')
        temp.close()
        if profile == 'custom':
            settings.update(I1='<b 0x1234>', I5='<b 0xabcd>')
        proc = stack.enter_context(subprocess.Popen([binary], env=settings, stderr=subprocess.PIPE))
        stack.callback(proc.kill)
        ready(proc)
        hs = bytes([1]) + bytes(147)
        other.sendto(hs, local)
        client.sendto(hs[:-1], local)
        no_data(server)
        client.sendto(hs, local)
        first, remote = server.recvfrom(2048)
        if profile == 'custom':
            assert first == bytes.fromhex('1234')
            assert server.recvfrom(2048) == (bytes.fromhex('abcd'), remote)
        elif profile == 'quic':
            assert len(first) == 1200 and first[0] >> 4 == 12
        elif profile == 'stun':
            assert len(first) == 20 and first[:8] == bytes.fromhex('000100002112a442')
        elif profile == 'sip':
            assert re.fullmatch(
                rb'OPTIONS sip:server\.invalid SIP/2\.0\r\n'
                rb'Via: SIP/2\.0/UDP client\.invalid;branch=z9hG4bK[\w.-]{16}\r\n'
                rb'Max-Forwards: 0\r\nTo: <sip:server\.invalid>\r\n'
                rb'From: <sip:user@client\.invalid>;tag=[\w.-]{16}\r\n'
                rb'Call-ID: [\w.-]{16}@client\.invalid\r\nCSeq: 1 OPTIONS\r\n'
                rb'Accept: application/sdp\r\nContent-Length: 0\r\n\r\n', first)
        elif profile == 'dns':
            assert len(first) == 34 and b'invalid' in first
        else:
            raise AssertionError(profile)
        for _ in range(2):
            data, src = server.recvfrom(2048)
            assert len(data) == 63 and src == remote
        assert server.recvfrom(2048) == (hs, remote)
        client.sendto(hs, local)  # no second burst within one second
        assert server.recvfrom(2048) == (hs, remote)
        response = bytes([2]) + bytes(91)
        other.sendto(response, remote)
        server.sendto(response[:-1], remote)
        no_data(client)
        server.sendto(response, remote)
        assert client.recvfrom(2048) == (response, local)
        for n in (32, 64, 148, 1440, 8192):
            data = bytes([4]) + bytes(n-1)
            client.sendto(data, local)
            assert server.recvfrom(9000) == (data, remote)
            server.sendto(data, remote)
            assert client.recvfrom(9000) == (data, local)
        no_data(server)
        proc_status = Path(f'/proc/{proc.pid}/status')
        status = proc_status.read_text().splitlines() if proc_status.is_file() else []
        print('PASS', profile, *(line for line in status if line.startswith(('VmRSS:', 'Threads:'))))


if __name__ == '__main__':
    path = Path(sys.argv[1]).resolve()
    exercise_cli(path)
    exercise_hostname(path)
    for name in ('quic', 'dns', 'stun', 'sip', 'custom'):
        exercise(path, name)
    for values in (dict(MODE='wg', H1='1'), dict(PROFILE='custom'), dict(MODE='awg'),
                   dict(JMIN='100', JMAX='2'), dict(JC='33'), dict(PRIVATE_KEY='dummy'),
                   dict(HEADER_PROTECTION_KEY='bad'), dict(RANDOM_TRAILERS='true'),
                   dict(MODE='awg', RANDOM_TRAILERS='invalid'),
                   dict(MODE='awg', HEADER_PROTECTION_KEY='bad')):
        r = subprocess.run([path], env=environment(**values), capture_output=True, timeout=10)
        assert r.returncode == 1 and b'LISTEN' not in r.stderr, r
    print('PASS invalid configurations')
