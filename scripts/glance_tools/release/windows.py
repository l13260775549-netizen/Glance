"""Inspect a Windows PE file directly without launching the executable."""
import struct

from .. import PROJECT as root


def check_pe(exe, names, version):
    data = exe.read_bytes()
    def get(fmt, i):
        return struct.unpack_from('<' + fmt, data, i)[0]

    base = get('I', 0x3c)
    assert data[:2] == b'MZ' and data[base:base + 4] == b'PE\0\0'
    assert get('H', base + 4) == 0x8664
    opt = base + 24
    assert get('H', opt) == 0x20b and get('H', opt + 68) == 2
    directory = opt + 112
    section = opt + get('H', base + 20)
    chunks = []
    for i in range(get('H', base + 6)):
        pos = section + 40 * i
        vlen, rva, size, raw = struct.unpack_from('<IIII', data, pos + 8)
        chunks.append((rva, rva + max(vlen, size), raw))

    def offset(address):
        return next(p + address - start for start, end, p in chunks if start <= address < end)

    imports = set()
    pos = offset(get('I', directory + 8))
    while get('I', pos + 12):
        p = offset(get('I', pos + 12))
        imports.add(data[p:data.index(0, p)].decode('ascii').lower())
        pos += 20
    system = {'advapi32.dll', 'comdlg32.dll', 'dwmapi.dll', 'gdi32.dll', 'kernel32.dll',
              'ntdll.dll', 'shell32.dll', 'user32.dll', 'bcryptprimitives.dll', 'ucrtbase.dll',
              'msvcrt.dll', 'shcore.dll', 'ole32.dll', 'oleaut32.dll', 'ws2_32.dll', 'userenv.dll'}
    unexpected = [name for name in imports if name not in system and not name.startswith('api-ms-win-')]
    assert not unexpected, unexpected
    res = offset(get('I', directory + 16))
    count = get('H', res + 12) + get('H', res + 14)
    resource_types = {get('I', res + 16 + i * 8) for i in range(count)}
    assert {3, 14, 16, 24} <= resource_types, resource_types
    sizes = check_icons(data, res)
    check_version(data, res, names, version)
    return dict(executable_bytes=len(data), manifest=True, icon=True, icon_sizes=sizes, gui=True, x64=True, version=version,
                import_names=len(imports), unexpected_dependencies=unexpected)


def check_icons(data, res):
    # Each Windows resource must be byte-identical to the corresponding
    # PNG in the ICO. Verify all sizes, not just the resource type.
    ico = (root / 'assets/glance.ico').read_bytes()
    sizes = []
    n = struct.unpack_from('<H', ico, 4)[0]
    for i in range(n):
        start = 6 + i * 16
        size = ico[start] or 256
        length, off = struct.unpack_from('<II', ico, start + 8)
        png = ico[off:off + length]
        assert len(png) == length and png[:4] == bytes([137, 80, 78, 71])
        assert struct.unpack_from('>II', png, 16) == (size, size)
        assert png in data[res:], size
        sizes.append(size)
    assert sizes == [16, 20, 24, 28, 32, 36, 40, 48, 64, 96, 128, 256], sizes
    return sizes


def check_version(data, res, names, version):
    def get(fmt, i):
        return struct.unpack_from('<' + fmt, data, i)[0]

    def wide(s):
        return (s + '\0').encode('utf-16le')

    def resource_node(key, start, end):
        # Win32 version resource headers precede a null-terminated UTF-16 key.
        base = data.index(wide(key), start, end) - 6
        stop = base + get('H', base)
        value = (base + 6 + len(wide(key)) + 3) & ~3
        assert start <= base < value <= stop <= end, key
        return value, stop

    vs, end = resource_node('VS_VERSION_INFO', res, len(data))
    assert get('I', vs) == 0xfeef04bd
    table, tail = resource_node('StringFileInfo', vs, end)
    locales = {'en':0x0409, 'zh-Hans':0x0804, 'ja':0x0411, 'de':0x0407}
    for lang, code in locales.items():
        start, limit = resource_node(f'{code:04X}04B0', table, tail)
        for key, value in [('FileDescription', names[lang]), ('ProductName', names[lang]),
                          ('InternalName', 'Glance'), ('OriginalFilename', 'Glance.exe'),
                          ('FileVersion', version), ('ProductVersion', version)]:
            p, q = resource_node(key, start, limit)
            assert data[p:q] == wide(value), (key, lang)
    p, q = resource_node('Translation', tail, end)
    assert data[p:q] == b''.join(struct.pack('<HH', lang, 1200) for lang in locales.values())
    assert b'name="Glance"' in data and b'<description>Glance</description>' in data
    assert f'version="{version}.0"'.encode() in data
    assert b'asInvoker' in data and b'PerMonitorV2' in data
