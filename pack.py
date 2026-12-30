#!/usr/bin/env python3
"""Build a deterministic, single-layer Docker save archive from a static ELF."""

import argparse
import hashlib
import io
import json
import struct
import tarfile
from pathlib import Path
from tempfile import NamedTemporaryFile


# Docker architecture, variant, ELF class, e_machine. ARM CPU generation
# comes from the selected build target, not the shared ELF machine number.
TARGETS = {
    "amd64": ("amd64", None, 2, 62),
    "arm64": ("arm64", "v8", 2, 183),
    "armv7": ("arm", "v7", 1, 40),
    "armv5": ("arm", "v5", 1, 40),
    "riscv64": ("riscv64", None, 2, 243),
}


def check_elf(data, arch):
    _, _, elf_class, machine = TARGETS[arch]
    if len(data) < 64 or data[:7] != b"\x7fELF" + bytes([elf_class, 1, 1]):
        raise ValueError(f"expected a little-endian {arch} ELF executable")
    kind, cpu = struct.unpack_from("<HH", data, 16)
    if kind not in (2, 3) or cpu != machine:
        raise ValueError(f"wrong ELF type or CPU for {arch}")

    wide = elf_class == 2
    offset = struct.unpack_from("<Q" if wide else "<I", data, 32 if wide else 28)[0]
    stride, count = struct.unpack_from("<HH", data, 54 if wide else 42)
    if not count or stride < (56 if wide else 32) or offset + stride * count > len(data):
        raise ValueError("invalid ELF program header table")

    executable = False
    for i in range(count):
        start = offset + stride * i
        if wide:
            typ, flags, pos, size = struct.unpack_from("<IIQ16xQ", data, start)
        else:
            typ, pos, size, flags = struct.unpack_from("<II8xI4xI", data, start)
        if size and pos + size > len(data):
            raise ValueError("truncated ELF segment")
        if typ == 1 and flags & 1 and size:  # executable PT_LOAD
            executable = True
        if typ == 3:  # PT_INTERP
            raise ValueError("requires a dynamic loader, build a static Linux binary")
        if typ == 2:  # Static PIE may have PT_DYNAMIC but must have no DT_NEEDED.
            entries = struct.iter_unpack("<QQ" if wide else "<II", data[pos:pos + size])
            if any(tag == 1 for tag, value in entries):
                raise ValueError("executable depends on shared libraries")
    if not executable:
        raise ValueError("missing executable ELF segment")


def add(archive, name, data, mode=0o644):
    # TarInfo defaults to uid, gid and mtime zero. Keep host metadata out.
    info = tarfile.TarInfo(name)
    info.mode = mode
    info.size = len(data)
    archive.addfile(info, io.BytesIO(data))


def encode(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":")).encode()


def pack(data, arch, output):
    check_elf(data, arch)
    cpu, variant, _, _ = TARGETS[arch]
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.USTAR_FORMAT) as layer:
        add(layer, "wgrelay", data, 0o755)
    layer_bytes = buffer.getvalue()
    layer_id = hashlib.sha256(layer_bytes).hexdigest()
    layer_path = f"{layer_id}/layer.tar"
    config = {
        "architecture": cpu,
        "os": "linux",
        "config": {"Entrypoint": ["/wgrelay"], "User": "65532:65532", "WorkingDir": "/"},
        "rootfs": {"type": "layers", "diff_ids": ["sha256:" + layer_id]},
        "history": [{"created_by": "COPY wgrelay /wgrelay"}],
    }
    if variant:
        config["variant"] = variant
    config_bytes = encode(config)
    config_name = hashlib.sha256(config_bytes).hexdigest() + ".json"
    manifest = [{
        "Config": config_name,
        "RepoTags": [f"wgrelay:{arch}"],
        "Layers": [layer_path],
    }]
    with tarfile.open(fileobj=output, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        add(archive, config_name, config_bytes)
        add(archive, layer_path, layer_bytes)
        add(archive, "manifest.json", encode(manifest))
        add(archive, "repositories", encode({"wgrelay": {arch: layer_id}}))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("arch", choices=TARGETS)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.output.resolve() == args.binary.resolve():
        parser.error("output and input must be different files")
    temp = None
    try:
        with NamedTemporaryFile(dir=args.output.parent, delete=False) as stream:
            temp = Path(stream.name)
            pack(args.binary.read_bytes(), args.arch, stream)
        temp.replace(args.output)
    except (OSError, ValueError, struct.error) as error:
        parser.error(str(error))
    finally:
        if temp is not None and temp.exists():
            temp.unlink()


if __name__ == "__main__":
    main()
