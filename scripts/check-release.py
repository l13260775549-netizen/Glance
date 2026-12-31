#!/usr/bin/env python3
"""Check the staged macOS and Windows distributions without launching either app."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import plistlib
import re
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('directory', type=Path, default=root / 'outputs', nargs='?')
parser.add_argument('--windows-only', action='store_true', help='Check the Windows EXE and ZIP without a Mac build')
args = parser.parse_args()
out = args.directory.resolve()
app = out / 'Glance.app'
mac = app / 'Contents/MacOS/Glance'
win = out / 'Glance.exe'
winzip = out / 'Glance-Windows-x64.zip'
maczip = out / 'Glance-macOS-Universal.zip'
version = re.search(r'^version = "([^"]+)"', (root/'Cargo.toml').read_text(),re.M).group(1)
names = {'zh-Hans':'余光', 'en':'Glance', 'ja':'Glance', 'de':'Glance'}


def run(*cmd):
    subprocess.run(list(map(str, cmd)), check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def contains_no_builder_path(data):
    for private in (str(root), str(Path.home())):
        if len(private) > 5:
            assert private.encode() not in data
            assert private.encode('utf-16le') not in data


def check_pe(exe):
    data = exe.read_bytes()
    contains_no_builder_path(data)
    get = lambda fmt, i: struct.unpack_from('<'+fmt,data,i)[0]
    base = get('I',0x3c)
    assert data[:2] == b'MZ' and data[base:base+4] == b'PE\0\0'
    assert get('H',base+4) == 0x8664
    opt = base + 24
    assert get('H',opt) == 0x20b and get('H',opt+68) == 2
    directory = opt + 112
    section = opt + get('H',base+20)
    chunks = []
    for i in range(get('H',base+6)):
        pos = section + 40*i
        vlen, rva, size, raw = struct.unpack_from('<IIII',data,pos+8)
        chunks.append((rva,rva+max(vlen,size),raw))
    def offset(address):
        return next(p+address-start for start,end,p in chunks if start<=address<end)
    imports = set()
    pos = offset(get('I',directory+8))
    while get('I',pos+12):
        p = offset(get('I',pos+12))
        imports.add(data[p:data.index(0,p)].decode('ascii').lower())
        pos += 20
    system = {'advapi32.dll','comdlg32.dll','dwmapi.dll','gdi32.dll','kernel32.dll',
              'ntdll.dll','shell32.dll','user32.dll','bcryptprimitives.dll','ucrtbase.dll',
              'msvcrt.dll','shcore.dll','ole32.dll','oleaut32.dll','ws2_32.dll','userenv.dll'}
    unexpected = [name for name in imports if name not in system and not name.startswith('api-ms-win-')]
    assert not unexpected,unexpected
    res = offset(get('I',directory+16))
    count = get('H',res+12)+get('H',res+14)
    resource_types = {get('I',res+16+i*8) for i in range(count)}
    assert {3,14,16,24} <= resource_types,resource_types
    # Each Windows resource must be byte-identical to the corresponding
    # PNG in the ICO. Verify all sizes, not just the resource type.
    ico=(root/'assets/glance.ico').read_bytes()
    sizes=[]
    n=struct.unpack_from('<H',ico,4)[0]
    for i in range(n):
        start=6+i*16
        size=ico[start] or 256
        length,off=struct.unpack_from('<II',ico,start+8)
        png=ico[off:off+length]
        assert len(png)==length and png[:4]==bytes([137,80,78,71])
        assert struct.unpack_from('>II',png,16)==(size,size)
        assert png in data[res:],size
        sizes.append(size)
    assert sizes==[16,20,24,28,32,36,40,48,64,96,128,256],sizes
    def wide(s):
        return (s+'\0').encode('utf-16le')
    def resource_node(key, start, end):
        # Win32 version resource headers precede a null-terminated UTF-16 key.
        base = data.index(wide(key),start,end)-6
        stop = base+get('H',base)
        value = (base+6+len(wide(key))+3) & ~3
        assert start <= base < value <= stop <= end,key
        return value,stop
    vs,end = resource_node('VS_VERSION_INFO',res,len(data))
    assert get('I',vs) == 0xfeef04bd
    table,tail = resource_node('StringFileInfo',vs,end)
    locales = {'en':0x0409, 'zh-Hans':0x0804, 'ja':0x0411, 'de':0x0407}
    for lang,code in locales.items():
        start,limit = resource_node(f'{code:04X}04B0',table,tail)
        for key,value in [('FileDescription',names[lang]), ('ProductName',names[lang]),
                          ('InternalName','Glance'), ('OriginalFilename','Glance.exe'),
                          ('FileVersion',version), ('ProductVersion',version)]:
            p,q = resource_node(key,start,limit)
            assert data[p:q] == wide(value),(key,lang)
    p,q = resource_node('Translation',tail,end)
    assert data[p:q] == b''.join(struct.pack('<HH',lang,1200) for lang in locales.values())
    assert b'name="Glance"' in data and b'<description>Glance</description>' in data
    assert f'version="{version}.0"'.encode() in data
    assert b'asInvoker' in data and b'PerMonitorV2' in data
    return dict(executable_bytes=len(data), manifest=True, icon=True, icon_sizes=sizes, gui=True, x64=True, version=version,
                import_names=len(imports), unexpected_dependencies=unexpected)


def compare_files(z, name, original):
    assert z.read(name) == original.read_bytes(),name


result = {'windows':check_pe(win)}
docs = [root/'LICENSE',root/'assets/OFL.txt', root/'assets/THIRD-PARTY-NOTICES.txt', root/'docs/使用说明.md']
docs.extend(root/'docs'/f'Guide-{lang}.md' for lang in ('en','ja','de'))
languages = tuple(names)
result['languages'] = languages
result['localized_names'] = names
with ZipFile(winzip) as z:
    assert z.testzip() is None
    for item in [win,*docs]:
        compare_files(z, 'Glance/'+item.name, item)
    assert len(z.namelist()) == len(docs)+1
if args.windows_only:
    print(json.dumps(result, indent=2))
    sys.exit(0)
contents = app / 'Contents'
contains_no_builder_path(mac.read_bytes())
plist = plistlib.loads((contents/'Info.plist').read_bytes())
assert plist['LSUIElement'] and plist['CFBundleExecutable'] == mac.name
for key in ('CFBundleName','CFBundleDisplayName','CFBundleExecutable','CFBundleIconFile'):
    assert plist[key] == 'Glance', key
assert plist['CFBundleIdentifier'] == 'local.island.codex-progress'
assert plist['CFBundleShortVersionString'] == version
assert set(plist['CFBundleLocalizations']) == set(languages)
assert (contents/'Resources/Glance.icns').read_bytes() == (root/'assets/Glance.icns').read_bytes()
for item in docs:
    assert item.read_bytes() == (contents/'Resources'/item.name).read_bytes()
with ZipFile(maczip) as z:
    assert z.testzip() is None
    assert all(p.startswith('Glance.app/') and '/._' not in p for p in z.namelist())
    compare_files(z, 'Glance.app/Contents/MacOS/Glance', mac)
    compare_files(z, 'Glance.app/Contents/Resources/Glance.icns',root/'assets/Glance.icns')
    compare_files(z, 'Glance.app/Contents/Info.plist', root/'assets/Info.plist')
    for lang in languages:
        path = f'{lang}.lproj/InfoPlist.strings'
        original = root/'assets'/path
        for key in ('CFBundleName','CFBundleDisplayName'):
            assert f'"{key}" = "{names[lang]}";' in original.read_text(),(lang,key)
        assert (contents/'Resources'/path).read_bytes() == original.read_bytes()
        compare_files(z, 'Glance.app/Contents/Resources/'+path, original)
    for item in docs:
        compare_files(z, 'Glance.app/Contents/Resources/'+item.name, item)
result['mac'] = dict(executable_bytes=mac.stat().st_size, version=plist['CFBundleShortVersionString'])
if sys.platform == 'darwin':
    run('lipo',mac,'-verify_arch','arm64','x86_64')
    run('codesign','--verify','--deep','--strict',app)
    with TemporaryDirectory(prefix='glance-unpack-') as tmp:
        run('ditto','-x','-k',maczip,tmp)
        run('codesign','--verify','--deep','--strict',Path(tmp)/app.name)
    result['mac'].update(universal=True, ad_hoc_signature_checked=True, extracted_signature_checked=True)
result['sha256'] = {p.name:sha256(p.read_bytes()).hexdigest() for p in (maczip,winzip,win)}
print(json.dumps(result,indent=2))
