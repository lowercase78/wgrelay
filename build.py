#!/usr/bin/env python3
"""Build each supported Linux container from a Rust host with rustup and Python 3."""
import argparse
import os
from pathlib import Path
import subprocess
import sys

TARGETS = {
    'arm64': 'aarch64-unknown-linux-musl',
    'armv7': 'armv7-unknown-linux-musleabihf',
    'armv5': 'armv5te-unknown-linux-musleabi',
    'amd64': 'x86_64-unknown-linux-musl',
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('arch', choices=['all', *TARGETS], default='all', nargs='?')
    parser.add_argument('--out', type=Path, default=Path('dist'))
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(exist_ok=True, parents=True)
    os.chdir(Path(__file__).resolve().parent)
    build_dir = Path(os.environ.get('CARGO_TARGET_DIR', 'target'))
    for name, triple in TARGETS.items():
        if args.arch not in ('all', name):
            continue
        subprocess.run(['rustup', 'target', 'add', triple], check=True)
        env = os.environ.copy()
        env['CARGO_TARGET_' + triple.upper().replace('-', '_') + '_LINKER'] = 'rust-lld'
        # Keep private workstation paths out of panic locations in published images.
        if not any(k in env for k in ('CARGO_ENCODED_RUSTFLAGS', 'RUSTFLAGS')):
            cargo = Path(env.get('CARGO_HOME', Path.home() / '.cargo')).resolve()
            env['CARGO_ENCODED_RUSTFLAGS'] = '\x1f'.join([
                f'--remap-path-prefix={cargo}=/cargo',
                f'--remap-path-prefix={Path.cwd()}=/src',
            ])
        subprocess.run(['cargo', 'build', '--locked', '--release', '--target', triple],
                       check=True, env=env)
        binary = build_dir / triple / 'release' / 'wgrelay'
        archive = out / f'wgrelay-{name}.tar'
        subprocess.run([sys.executable, 'pack.py', binary, name, archive], check=True)
        print(archive, flush=True)


if __name__ == '__main__':
    main()
