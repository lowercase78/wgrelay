#!/usr/bin/env python3
"""Check Docker save metadata and extract only the wgrelay executable for testing."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from build import TARGETS
from pack import TARGETS as FORMATS, check_elf


def digest(data):
    return hashlib.sha256(data).hexdigest()


def verify(path, arch):
    cpu, variant, *_ = FORMATS[arch]
    with tarfile.open(path, 'r:') as image:
        manifest, = json.load(image.extractfile('manifest.json'))
        assert manifest['RepoTags'] == [f'wgrelay:{arch}']
        raw_config = image.extractfile(manifest['Config']).read()
        assert manifest['Config'] == digest(raw_config) + '.json'
        config = json.loads(raw_config)
        assert config['os'] == 'linux'
        assert (config['architecture'], config.get('variant')) == (cpu, variant)
        assert config['config']['Entrypoint'] == ['/wgrelay']
        assert config['config']['User'] == '65532:65532'
        name, = manifest['Layers']
        raw = image.extractfile(name).read()
        assert config['rootfs']['diff_ids'] == ['sha256:' + digest(raw)]
    with tarfile.open(fileobj=io.BytesIO(raw), mode='r:') as layer:
        exe, = layer.getmembers()
        assert exe.name == 'wgrelay' and exe.isfile() and exe.mode == 0o755
        data = layer.extractfile(exe).read()
        check_elf(data, arch)
        return data


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('folder', type=Path, nargs='?', default=Path('dist'))
    parser.add_argument('--extract', type=Path)
    args = parser.parse_args()
    for arch in TARGETS:
        data = verify(args.folder / f'wgrelay-{arch}.tar', arch)
        if args.extract:
            args.extract.mkdir(parents=True, exist_ok=True)
            binary = args.extract / f'wgrelay-{arch}'
            binary.write_bytes(data)
            binary.chmod(0o755)
        print('PASS', arch, len(data), 'bytes')
