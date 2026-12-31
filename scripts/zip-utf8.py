#!/usr/bin/env python3
"""Set the UTF-8 name flag omitted by some versions of ditto.

Only the general-purpose flags in the local and central ZIP headers change.
File data, checksums, AppleDouble entries and code signatures are preserved.
"""
from pathlib import Path
import struct
import sys
from zipfile import ZipFile

path = Path(sys.argv[1])
data = bytearray(path.read_bytes())
changed = 0
with ZipFile(path) as z:
    cursor = z.start_dir
    for item in z.infolist():
        local = item.header_offset
        assert data[cursor:cursor+4] == b'PK\x01\x02'
        assert data[local:local+4] == b'PK\x03\x04'
        name_len, extra, comment = struct.unpack_from('<HHH', data, cursor+28)
        name = data[cursor+46:cursor+46+name_len]
        assert name == data[local+30:local+30+name_len]
        if not name.isascii() and not (item.flag_bits & 0x800):
            name.decode('utf-8', 'strict')
            for offset in (local+6,cursor+8):
                flags, = struct.unpack_from('<H', data, offset)
                struct.pack_into('<H', data, offset, flags | 0x800)
            changed += 1
        cursor += 46 + name_len + extra + comment

if changed:
    temp = path.with_suffix(".utf8.zip.tmp")
    temp.write_bytes(data)
    with ZipFile(temp) as z:
        assert z.testzip() is None
    temp.replace(path)
print(f"UTF-8 filename flags updated for {changed} entries.")
