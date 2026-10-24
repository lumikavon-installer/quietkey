#!/usr/bin/env python3
"""Collect local locked dependency notices without fetching or executing packages.

This is a file/provenance inventory, not legal distribution clearance. Missing
optional/foreign-platform packages and standalone notice gaps stay explicit.
"""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
MAX_ARCHIVE = 32 * 1024 * 1024
MAX_TEXT = 256 * 1024
MAX_MEMBERS = 20000
GLIB_ARCHIVE_SHA256 = '233daaf6e83ae6a12a52055f568f9d7cf4671dabb78ff9560ab6da230ce00ee5'
KEEPASS_ARCHIVE_SHA256 = '83630a8882d1f2a8c03ee00911b67904c1b878daf1d51efe3fed133d20fc9b87'


def sha(data): return hashlib.sha256(data).hexdigest()


def registry_path(explicit=None):
    if explicit is not None:
        return Path(explicit).expanduser().resolve()
    home = Path(os.environ['CARGO_HOME']).expanduser() if os.environ.get('CARGO_HOME') else Path.home() / '.cargo'
    return (home / 'registry').resolve()


def bounded_file(path, limit=MAX_TEXT):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_size > limit or getattr(info, 'st_file_attributes', 0) & 0x400:
        raise ValueError('Linked or oversized inventory input: ' + path.name)
    data = path.read_bytes()
    after = path.lstat()
    if len(data) != info.st_size or (info.st_ino, info.st_size, info.st_mtime_ns) != (after.st_ino, after.st_size, after.st_mtime_ns):
        raise ValueError('Inventory input changed while reading: ' + path.name)
    return data


def notice_name(name):
    base=PurePosixPath(name).name.lower()
    return bool(re.match(r'^(?:licen[cs]e|copying|copyright|notice|authors)(?:$|[._-])', base))


def archive_notices(path, name, version, expected_sha):
    data=bounded_file(path, MAX_ARCHIVE)
    if sha(data)!=expected_sha:
        raise ValueError('Cargo archive checksum mismatch: ' + name + ' ' + version)
    prefix=name+'-'+version+'/'
    notices=[]; metadata={}; seen=set(); count=0
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as archive:
        for member in archive:
            count+=1
            if count>MAX_MEMBERS: raise ValueError('Too many crate archive members')
            p=PurePosixPath(member.name)
            if p.is_absolute() or '..' in p.parts or '\\' in member.name:
                raise ValueError('Unsafe crate archive path')
            if not member.name.startswith(prefix): continue
            relative=member.name[len(prefix):]
            if relative in seen: raise ValueError('Duplicate crate archive path')
            seen.add(relative)
            if not (relative=='Cargo.toml' or notice_name(relative)): continue
            if not member.isfile() or member.size>MAX_TEXT:
                raise ValueError('Linked or oversized crate metadata/notice')
            stream=archive.extractfile(member)
            if stream is None: raise ValueError('Missing crate notice bytes')
            raw=stream.read(MAX_TEXT+1)
            if len(raw)!=member.size: raise ValueError('Truncated crate notice')
            text=raw.decode('utf-8')
            if relative=='Cargo.toml': metadata=tomllib.loads(text).get('package',{})
            else: notices.append(dict(path=relative,sha256=sha(raw),bytes=len(raw),text=text))
    if metadata.get('name')!=name or metadata.get('version')!=version:
        raise ValueError('Cargo archive identity mismatch')
    return metadata,notices


def node_notices(directory):
    if directory.is_symlink() or not directory.is_dir(): raise ValueError('Linked npm package directory')
    result=[]
    # Standalone top-level notices plus conventional LICENSES directory only.
    candidates=[p for p in directory.iterdir() if notice_name(p.name) and not p.is_dir()]
    licenses=directory/'LICENSES'
    if licenses.exists() or licenses.is_symlink():
        if licenses.is_symlink(): raise ValueError('Linked npm LICENSES directory')
        candidates.extend(p for p in licenses.iterdir() if p.is_file() or p.is_symlink())
    for path in sorted(candidates):
        raw=bounded_file(path)
        result.append(dict(path=path.relative_to(directory).as_posix(),sha256=sha(raw),bytes=len(raw),text=raw.decode('utf-8')))
    return result


def collect_glib_notice(project, registry):
    vendor=project/'vendor/glib'
    raw=bounded_file(vendor/'LICENSE')
    local_notices=node_notices(vendor)
    patch=bounded_file(vendor/'PATCHES.md')
    record=dict(ecosystem='vendored',name='glib',version='0.18.5',source='https://crates.io/crates/glib/0.18.5',declared_upstream_archive_sha256=GLIB_ARCHIVE_SHA256,license_expression='MIT',status='retained license and patch note; upstream archive absent from selected cache',patch_sha256=sha(patch),notices=[dict(item, path='vendor/glib/'+item['path']) for item in local_notices])
    archives=sorted(registry.glob('cache/*/glib-0.18.5.crate'))
    for archive in archives:
        _,notices=archive_notices(archive,'glib','0.18.5',GLIB_ARCHIVE_SHA256)
        upstream={item['path']:item for item in notices}
        if any(item['path'] not in upstream or upstream[item['path']]['sha256']!=item['sha256'] for item in local_notices):
            raise ValueError('GLib vendor notice differs from exact upstream archive')
        record['status']='license bytes match checksum-verified upstream archive; local patch source requires separate review'
    return record


def collect(project, registry, vendor_archive=None):
    cargo_bytes=bounded_file(project/'Cargo.lock',4*1024*1024)
    npm_bytes=bounded_file(project/'package-lock.json',4*1024*1024)
    packages=tomllib.loads(cargo_bytes.decode())['package']
    npm=json.loads(npm_bytes)['packages']
    records=[]
    for p in packages:
        if 'source' not in p: continue
        r=dict(ecosystem='cargo',name=p['name'],version=p['version'],source=p['source'],lock_checksum=p.get('checksum'),license_expression=None,notices=[])
        if not p['source'].startswith('registry+'):
            r['status']='non-registry source not reviewed'
        else:
            filename=p['name']+'-'+p['version']+'.crate'
            candidates=sorted(registry.glob('cache/*/'+filename))
            if not candidates: r['status']='archive not present in selected cache'
            else:
                # Every matching archive must agree with the locked checksum.
                for path in candidates:
                    meta,notices=archive_notices(path,p['name'],p['version'],p['checksum'])
                r.update(archive_file=filename,archive_sha256=p['checksum'],license_expression=meta.get('license'),declared_license_file=meta.get('license-file'),notices=notices,status='collected' if notices else 'no standalone notice found')
        records.append(r)
    for location,p in sorted(npm.items()):
        if not location: continue
        path=PurePosixPath(location)
        if path.is_absolute() or '..' in path.parts or not location.startswith('node_modules/') or '\\' in location:
            raise ValueError('Unsafe npm lock package location')
        directory=project/location
        r=dict(ecosystem='npm',name=p.get('name') or location.rsplit('node_modules/',1)[1],version=p.get('version'),source=p.get('resolved'),lock_integrity=p.get('integrity'),license_expression=p.get('license'),notices=[])
        if directory.is_symlink(): raise ValueError('Linked npm package input')
        if not directory.exists(): r['status']='not installed on this host'
        else:
            if directory.is_symlink() or any((project/parent).is_symlink() for parent in directory.relative_to(project).parents if str(parent)!='.'):
                raise ValueError('Linked npm package input')
            package_raw=bounded_file(directory/'package.json')
            meta=json.loads(package_raw)
            if meta.get('version')!=p.get('version') or meta.get('name')!=r['name']:
                raise ValueError('npm installed package identity mismatch: '+location)
            notices=node_notices(directory)
            r.update(license_expression=meta.get('license',r['license_expression']),package_json_sha256=sha(package_raw),notices=notices,status='collected' if notices else 'no standalone notice found',provenance_limit='Installed-file hashes only; npm tarball integrity is recorded from lock but not independently revalidated by this helper.')
        records.append(r)
    vendor=project/'vendor/keepass'
    license_bytes=bounded_file(vendor/'LICENSE')
    patch_bytes=bounded_file(vendor/'PATCHES.md')
    vend=dict(ecosystem='vendored',name='keepass',version='0.15.2',source='https://crates.io/crates/keepass/0.15.2',declared_upstream_archive_sha256=KEEPASS_ARCHIVE_SHA256,license_expression='MIT',status='retained license and patch note; upstream archive not independently compared',patch_sha256=sha(patch_bytes),notices=[dict(path='vendor/keepass/LICENSE',sha256=sha(license_bytes),bytes=len(license_bytes),text=license_bytes.decode())])
    if vendor_archive:
        meta,notices=archive_notices(Path(vendor_archive),'keepass','0.15.2',KEEPASS_ARCHIVE_SHA256)
        license_notice=next((r for r in notices if r['path']=='LICENSE'),None)
        if not license_notice or license_notice['sha256']!=sha(license_bytes): raise ValueError('Vendor license differs from exact upstream archive')
        vend['status']='license bytes match checksum-verified upstream archive; local patch source requires separate review'
    records.append(vend)
    if any(p['name']=='glib' and 'source' not in p for p in packages):
        records.append(collect_glib_notice(project,registry))
    unknown_local=[p['name'] for p in packages if 'source' not in p and p['name'] not in {'quietkey-core','quietkey-desktop','keepass','glib'}]
    if unknown_local: raise ValueError('Unreviewed local dependency identities: '+', '.join(unknown_local))
    output=dict(schema_version=1,scope='New reconstructed source; all Cargo.lock and npm lock packages, not a resolved target-only or binary distribution inventory. No prior lost archive acceptance inherited.',source_hashes={'Cargo.lock':sha(cargo_bytes),'package-lock.json':sha(npm_bytes),'collector':sha(Path(__file__).read_bytes())},limitations=['No network, Cargo, npm, package code or native executable is run.','Standalone notice discovery is bounded and is not an exhaustive source-header copyright review.','System libraries, operating-system/toolchain licensing, installed native packages and actual binary bundling are outside this inventory.','Missing cached or foreign-platform packages stay explicit. Metadata license expressions and integrity matches are not legal distribution clearance.'],packages=records)
    return output


def render_notices(inventory):
    lines=['QuietKey reconstructed source — third-party notice inventory','This is a new collection; no lost source archive verification is inherited.','See docs/THIRD_PARTY.md and evidence/licenses/inventory.json for scope and gaps.','']
    for p in inventory['packages']:
        lines.extend(['='*72,f"{p['ecosystem']}: {p['name']} {p['version']}", 'Source: '+str(p.get('source')), 'Declared license: '+str(p.get('license_expression')), 'Collection status: '+p['status']])
        for n in p['notices']:
            lines.extend(['Notice file: '+n['path'],'SHA-256: '+n['sha256'],'',n['text'],''])
    return '\n'.join(lines)+'\n'


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--project',type=Path,default=ROOT)
    parser.add_argument('--cargo-registry',type=Path)
    parser.add_argument('--vendor-archive',type=Path)
    parser.add_argument('--output',type=Path,default=ROOT/'evidence/licenses/inventory.json')
    parser.add_argument('--notices',type=Path,default=ROOT/'THIRD_PARTY_NOTICES.txt')
    args=parser.parse_args()
    try:
        inventory=collect(args.project.resolve(),registry_path(args.cargo_registry),args.vendor_archive)
        for path in (args.output,args.notices):
            if path.is_symlink(): raise ValueError('Refusing linked output')
            path.parent.mkdir(parents=True,exist_ok=True)
        notice_text=render_notices(inventory)
        # Full unchanged license texts live only in the root notices bundle, outside
        # evidence path rewriting. The evidence inventory contains identifiers/hashes.
        for package in inventory['packages']:
            for notice in package['notices']:
                del notice['text']
        args.output.write_text(json.dumps(inventory,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
        args.notices.write_text(notice_text,encoding='utf-8')
        gaps=[p for p in inventory['packages'] if p['status'] in {'no standalone notice found','archive not present in selected cache','not installed on this host','non-registry source not reviewed'}]
        print(f"Inventory completed: {len(inventory['packages'])} packages, {len(gaps)} explicit collection gaps. Not legal clearance.")
    except (OSError,ValueError,KeyError,tarfile.TarError) as error:
        parser.exit(2,'Inventory rejected: '+str(error)+'\n')


if __name__=='__main__': main()
