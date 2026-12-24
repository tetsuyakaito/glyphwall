#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build/verify the optional x64 GNU settings DLL. A component proof is not a full picker/staging receipt."""
import argparse, hashlib, json, os, re, subprocess, sys
from pathlib import Path
HERE=Path(__file__).resolve().parent
CRATE=HERE.parent; TARGET='x86_64-pc-windows-gnu'; DLL='glyphfall_picker_settings.dll'; IMPLIB='libglyphfall_picker_settings.dll.a'
ABI=('gf_picker_settings_request','gf_picker_settings_free')
def sha(p):
    with Path(p).open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()
def provider_names(provider):
    if provider=='standalone':return DLL,IMPLIB
    if provider=='preview':return 'glyphfall_picker_preview.dll','libglyphfall_picker_preview.dll.a'
    raise ValueError('unknown settings provider')
def sources(provider='standalone'):
    m=CRATE.parent
    files={p for k in ['picker-settings','settings'] for p in [m/k/'Cargo.toml',m/k/'Cargo.lock',*(m/k/'src').rglob('*.rs')]}
    if provider=='preview':
        # Receipt binds all local Rust/native source crates of the preview build;
        # Cargo.lock pins registry packages. Runtime/system dependencies remain separate.
        for k in ('picker-preview','preview-clock','offscreen','offscreen/support/atlas','offscreen/support/motion',
                  'media-native','media-native/media-clock','media-native/media-postprocess'):
            cr=m/k
            files.update([cr/'Cargo.toml',*(cr/'src').rglob('*.rs')])
            if (cr/'Cargo.lock').is_file():files.add(cr/'Cargo.lock')
            if (cr/'build.rs').is_file():files.add(cr/'build.rs')
        files.add(m/'media-native/c/ff_abi.c')
        if 'pub use glyphfall_picker_settings::{gf_picker_settings_free, gf_picker_settings_request};' not in (m/'picker-preview/src/lib.rs').read_text():raise ValueError('preview does not reexport the same settings ABI')
    files.update([HERE/'PickerSettingsRust.hpp',HERE/'port_controller.py'])
    return {p.relative_to(m).as_posix():sha(p) for p in sorted(files)}
def run(*args):
    return subprocess.check_output(args,text=True,errors='replace')
def check(b,kind,syms):
    for s in syms:
        if not re.search(r'\b'+kind+r' (?:__imp_)?'+s+r'$',b,re.M): raise ValueError('missing '+kind+' '+s)
def inputs(dll,implib,od,nm,provider='standalone'):
    dn,iname=provider_names(provider)
    if not dll.is_file() or not implib.is_file() or dll.name!=dn or implib.name!=iname:raise ValueError('wrong input name or missing files')
    dump=run(od,'-p',dll)
    if 'file format pei-x86-64' not in dump or not re.search(r'\[Ordinal/Name Pointer\] Table|\[Ordinal/Name Pointer\] Table|Export Address Table --',dump):raise ValueError('not an AMD64 PE DLL export table')
    exports=dump.split('[Ordinal/Name Pointer] Table')[-1] if '[Ordinal/Name Pointer] Table' in dump else dump.split('Export Address Table --',1)[1]
    required=ABI if provider=='standalone' else (*ABI,'gf_preview_run','gf_preview_free')
    for s in required:
        if not re.search(r'(?m)^\s*\[\s*\d+\][^\n]*\s'+s+r'\s*$',exports):raise ValueError('missing DLL export '+s)
    check(run(nm,'--defined-only',implib),'I',required)
    forms=run(od,'-f',implib)
    if 'file format pe-x86-64' not in forms or re.search(r'file format (?!pe-x86-64\b)',forms):raise ValueError('not a Windows x64 GNU import archive')
    if dn.encode()+b'\0' not in implib.read_bytes():raise ValueError('unexpected import archive DLL binding')
    return {dll.name:sha(dll),implib.name:sha(implib)}
def metadata(dll,implib,od,nm,provider='standalone'):
    if provider=='preview':return dict(format='glyphfall-windows-shared-preview-settings-inputs-v1',target=TARGET,kind='component-only',provider='picker-preview',files=inputs(dll,implib,od,nm,provider),inputs=sources(provider))
    return dict(format='glyphfall-windows-picker-settings-inputs-v1',target=TARGET,kind='component-only',files=inputs(dll,implib,od,nm),inputs=sources())
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('op',choices=['produce','verify']);p.add_argument('--dll',type=Path);p.add_argument('--implib',type=Path);p.add_argument('--record',required=True,type=Path);p.add_argument('--target-dir',type=Path);p.add_argument('--cargo',default='cargo');p.add_argument('--objdump',default='x86_64-w64-mingw32-objdump');p.add_argument('--nm',default='x86_64-w64-mingw32-nm');p.add_argument('--provider',choices=('standalone','preview'),default='standalone');a=p.parse_args()
    if a.op=='produce':
        if a.target_dir is None or a.dll or a.implib: p.error('produce requires --target-dir only')
        td=a.target_dir.resolve();td.mkdir(parents=True,exist_ok=True)
        dn,iname=provider_names(a.provider); build_crate=CRATE if a.provider=='standalone' else CRATE.parent/'picker-preview'
        subprocess.run([a.cargo,'rustc','--locked','--offline','--release','--lib','--target',TARGET,'--target-dir',td,'--manifest-path',build_crate/'Cargo.toml','--crate-type','cdylib'],check=True)
        base=td/TARGET/'release';proof=metadata(base/dn,base/iname,a.objdump,a.nm,a.provider)
        with a.record.open('x') as f:json.dump(proof,f,indent=2,sort_keys=True)
    else:
        if a.dll is None or a.implib is None or a.target_dir:p.error('verify needs --dll, --implib')
        if json.loads(a.record.read_text())!=metadata(a.dll,a.implib,a.objdump,a.nm,a.provider):raise ValueError('picker settings producer/source/input digest mismatch')
    print('PASS: locked picker settings component only, not a stage or native execution')
if __name__=='__main__':main()

