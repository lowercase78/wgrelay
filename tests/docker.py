#!/usr/bin/env python3
"""Exercise the documented Linux host-network Docker command on loopback."""
import socket
import subprocess
import sys
import time
from contextlib import ExitStack
from uuid import uuid4


def docker(*args):
    return subprocess.check_output(['docker', *args], text=True, stderr=subprocess.STDOUT).strip()


def address(sock):
    return '%s:%d' % sock.getsockname()


def exercise(image):
    with ExitStack() as stack:
        def udp():
            s = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            s.bind(('127.0.0.1', 0))
            s.settimeout(4)
            return s

        client, server, reserve = udp(), udp(), udp()
        endpoint = reserve.getsockname()
        listen = address(reserve)
        reserve.close()
        name = 'wgrelay-test-' + uuid4().hex
        docker('run', '-d', '--name', name, '--network', 'host', '--read-only',
               '--cap-drop=ALL', '--security-opt=no-new-privileges:true',
               '-e', 'CLIENT=' + address(client), '-e', 'LISTEN=' + listen,
               '-e', 'SERVER=' + address(server), '-e', 'PROFILE=stun',
               '-e', 'MODE=wg', '-e', 'JC=3', image)
        stack.callback(docker, 'rm', '-f', name)
        for _ in range(30):
            logs = docker('logs', name)
            if ' ready ' in logs:
                break
            time.sleep(0.2)
        else:
            raise AssertionError(logs)
        request = bytes([1]) + bytes(147)
        client.sendto(request, endpoint)
        stun, source = server.recvfrom(2048)
        assert len(stun) == 20 and stun[:8] == bytes.fromhex('000100002112a442')
        for _ in range(3):
            junk, other = server.recvfrom(2048)
            assert source == other and 50 <= len(junk) <= 400
        assert server.recvfrom(2048) == (request, source)
        reply = bytes([2]) + bytes(91)
        server.sendto(reply, source)
        assert client.recvfrom(2048) == (reply, endpoint)
        print('PASS Docker host networking, STUN and UDP round trip:', image)


if __name__ == '__main__':
    exercise(sys.argv[1])
