"""Verify the actual file bodies in the workbench's solid zlib NSIS installer."""

import argparse
import hashlib
import pathlib
import re
import struct
import zlib

CHUNK = 1024 * 1024
MAGIC = b'\xef\xbe\xad\xdeNullsoftInst'


def payload_hashes(installer):
    with installer.open('rb') as source:
        prefix = source.read(CHUNK)
        start = prefix.index(MAGIC) - 4
        if start < 0 or start % 512 != 0:
            raise ValueError('NSIS header is missing or misaligned')
        header_size, compressed_size = struct.unpack_from('<II', prefix, start + 20)
        remaining = compressed_size - 28
        if remaining <= 0 or start + compressed_size > installer.stat().st_size:
            raise ValueError('Invalid NSIS payload bounds')
        source.seek(start + 28)
        codec = zlib.decompressobj(-15)
        pending = bytearray()

        def take(n):
            nonlocal remaining
            while len(pending) < n and not codec.eof and (remaining or codec.unconsumed_tail):
                compressed = codec.unconsumed_tail
                if not compressed:
                    compressed = source.read(min(CHUNK, remaining))
                    if not compressed:
                        break
                    remaining -= len(compressed)
                pending.extend(codec.decompress(compressed, CHUNK))
            block = bytes(pending[:n])
            del pending[:n]
            return block

        first = True
        while length := take(4):
            size, = struct.unpack('<I', length)
            if first and size != header_size:
                raise ValueError('Decompressed NSIS header size differs from the declared size')
            digest = hashlib.sha256()
            unread = size
            while unread:
                n = min(CHUNK, unread)
                block = take(n)
                if len(block) != n:
                    raise ValueError('Truncated NSIS file data')
                digest.update(block)
                unread -= n
            if not first:
                yield size, digest.hexdigest()
            first = False
        if first or not codec.eof:
            raise ValueError('Incomplete NSIS stream')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('installer', type=pathlib.Path)
    parser.add_argument('manifest', type=pathlib.Path, help='installer.nsi from this build')
    args = parser.parse_args()
    script = args.manifest.read_text(encoding='utf-8-sig')
    if 'SetCompressor /SOLID "zlib"' not in script:
        parser.error('Expected the solid zlib build of the workbench')
    files = [(name, pathlib.Path(path)) for name, path in re.findall(r'(?m)^\s*File /a "/oname=([^"]+)" "([^"]+)"\s*$', script)]
    main_exe = re.search(r'(?m)^!define MAINBINARYSRCPATH "([^"]+)"', script)
    webview = re.search(r'(?m)^!define WEBVIEW2INSTALLERPATH "([^"]+)"', script)
    if main_exe is None or webview is None:
        parser.error('The NSIS manifest is missing the workbench or offline WebView2 runtime')
    files.append(('chimon-outreach.exe', pathlib.Path(main_exe[1])))
    files.append(('WebView2 offline installer', pathlib.Path(webview[1])))
    names = {name for name, _ in files}
    required = {'chimon-outreach.exe', 'python-runtime\\python.exe', 'postgres-runtime\\bin\\postgres.exe', 'migration\\Move-WorkbenchData.ps1'}
    required.update('creative-runtime\\' + name for name in (
        'api.exe', 'worker.exe', r'web\dist\index.html', r'media-worker\main.py', r'scripts\speak.ps1',
    ))
    required.update({r'migration\Export-LegacyCreative.ps1', r'migration\CREATIVE_STUDIO.md', r'migration\CREATIVE_MODELS.md'})
    if not required <= names:
        parser.error('The NSIS manifest is missing: ' + ', '.join(sorted(required - names)))
    actual = set(payload_hashes(args.installer))
    missing = []
    for name, path in files:
        with path.open('rb') as expected:
            digest = hashlib.file_digest(expected, 'sha256').hexdigest()
        expected = (path.stat().st_size, digest)
        if name == 'chimon-outreach.exe' and expected not in actual:
            # Tauri stamps the three-byte NSIS marker during bundling and then restores the build EXE.
            binary = path.read_bytes()
            marker = b'__TAURI_BUNDLE_TYPE_VAR_UNK'
            if binary.count(marker) == 1:
                expected = (len(binary), hashlib.sha256(binary.replace(marker, b'__TAURI_BUNDLE_TYPE_VAR_NSS', 1)).hexdigest())
        if expected not in actual:
            missing.append(name)
    if missing:
        parser.error('Files absent or different in installer: ' + ', '.join(missing))
    print(f'PASS: {len(files)} file bodies verified in {args.installer.name}, including the native app, WebView2, Python, PostgreSQL, the creative runtime and migration scripts.')


if __name__ == '__main__':
    main()
