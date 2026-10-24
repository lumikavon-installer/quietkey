#!/usr/bin/env python3
"""Extract a genuine Debian MinGW resource/compiler SDK into a user directory.
Uses the retained, independently signature-checked Linux recovery Packages index.
No apt, system installation, maintainer scripts, alternative mirror, or retries.
This deliberately omits POSIX DLL runtime: it is a preprocessing/resource SDK,
not a validated Windows executable link/runtime distribution.
"""
import argparse, datetime, email.utils, hashlib, json, lzma, os, pathlib, subprocess
p=argparse.ArgumentParser()
p.add_argument('--root',type=pathlib.Path,default=pathlib.Path(__file__).resolve().parents[2]/'.quietkey-recovery-tools/mingw')
p.add_argument('--metadata',type=pathlib.Path,default=pathlib.Path(__file__).resolve().parents[1]/'evidence/linux-sysroot')
p.add_argument('--keyring',type=pathlib.Path,default=pathlib.Path('/usr/share/keyrings/debian-archive-keyring.gpg'))
p.add_argument('--plan-only',action='store_true')
a=p.parse_args(); root=a.root.resolve(); meta=a.metadata.resolve()
if os.geteuid()==0 or root in map(pathlib.Path,['/','/usr','/etc','/lib']):p.error('Use an ordinary account and a dedicated user directory')
for d in ['archives','gnupg','provenance']:(root/d).mkdir(parents=True,exist_ok=True)
(root/'gnupg').chmod(0o700)
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
release=meta/'trixie-InRelease'
cmd=['gpg','--no-options','--homedir',str(root/'gnupg'),'--batch','--no-default-keyring','--keyring',str(a.keyring.resolve()),'--lock-never','--status-fd','1','--verify',str(release)]
r=subprocess.run(cmd,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
(root/'provenance/signature.log').write_text(r.stdout);r.check_returncode()
fps={l.split()[-1] for l in r.stdout.splitlines() if l.startswith('[GNUPG:] VALIDSIG ')}
assert fps & {'04B54C3CDCA79751B16BC6B5225629DF75B188BD','41587F7DB8C774BCCF131416762F67A0B2C39DE4'},'No expected Debian 13 signer'
signed=release.read_text().split('\n\n',1)[1].split('-----BEGIN PGP SIGNATURE-----',1)[0]
signed='\n'.join(l[2:] if l.startswith('- ') else l for l in signed.splitlines())+'\n'
def fields(s):
 out={}; key=None
 for l in s.splitlines():
  if l.startswith((' ','\t')) and key:out[key]+='\n'+l[1:]
  elif ':' in l:key,v=l.split(':',1);out[key]=v.lstrip()
 return out
info=fields(signed);now=datetime.datetime.now(datetime.timezone.utc)
assert info['Codename']=='trixie'
assert email.utils.parsedate_to_datetime(info['Date'])<=now+datetime.timedelta(hours=24)
if 'Valid-Until' in info:assert now<=email.utils.parsedate_to_datetime(info['Valid-Until'])
index=meta/'trixie-Packages.xz'
hash_,size=next((l.split()[0],int(l.split()[1])) for l in info['SHA256'].splitlines() if len(l.split())==3 and l.split()[2]=='main/binary-amd64/Packages.xz')
assert sha(index)==hash_ and index.stat().st_size==size,'Index failed signed SHA256/size check'
names=['binutils-common','binutils-mingw-w64-x86-64','gcc-mingw-w64-base','mingw-w64-common','mingw-w64-x86-64-dev','gcc-mingw-w64-x86-64-posix']
records={d['Package']:d for b in lzma.open(index,'rt').read().split('\n\n') if (d:=fields(b)).get('Package') in names}
manifest=[]
for n in names:
 d=records[n];f=d['Filename'];assert f.startswith('pool/') and '..' not in pathlib.PurePosixPath(f).parts
 manifest.append({'package':n,'version':d['Version'],'architecture':d['Architecture'],'filename':f,'url':'https://deb.debian.org/debian/'+f,'sha256':d['SHA256'],'size':int(d['Size']),'declared_depends':d.get('Depends','')})
(root/'provenance/packages.json').write_text(json.dumps(manifest,indent=2)+'\n')
(root/'provenance/metadata.json').write_text(json.dumps({'utc':now.isoformat(),'source':str(meta),'release_sha256':sha(release),'index_sha256':hash_,'trust_anchor_sha256':sha(a.keyring),'valid_primary_fingerprints':sorted(fps),'scope':'Resource compilation only; host shared dependencies; package maintainer scripts not run; POSIX runtime dependency intentionally not extracted'},indent=2)+'\n')
print('Verified signed index; selected',len(manifest),'packages;',sum(x['size'] for x in manifest),'archive bytes',flush=True)
if a.plan_only:raise SystemExit()
for d in manifest:
 archive=root/'archives'/pathlib.PurePosixPath(d['filename']).name
 if not (archive.exists() and sha(archive)==d['sha256'] and archive.stat().st_size==d['size']):
  print('Downloading',d['url'],flush=True)
  temp=archive.with_suffix('.deb.part')
  command=['curl','--fail','--silent','--show-error','--location','--proto','=https','--proto-redir','=https','--tlsv1.2','--max-time','180',d['url'],'-o',str(temp)]
  (root/'provenance/current-download-command.json').write_text(json.dumps(command,indent=2)+'\n')
  subprocess.run(command,check=True)
  assert sha(temp)==d['sha256'] and temp.stat().st_size==d['size'],'Archive failed SHA256/size check'
  temp.replace(archive)
 print('SHA256 verified',archive.name,flush=True)
for d in manifest:subprocess.run(['dpkg-deb','--extract',str(root/'archives'/pathlib.PurePosixPath(d['filename']).name),str(root)],check=True)
# Reproduce only the usual Debian compiler alternative in this user directory.
# This is a symlink to the unmodified real compiler, not a fake build result.
for alias,target in [('x86_64-w64-mingw32-gcc','x86_64-w64-mingw32-gcc-posix'),('x86_64-w64-mingw32-cpp','x86_64-w64-mingw32-cpp-posix')]:
 path=root/'usr/bin'/alias
 if path.is_symlink():assert path.readlink()==pathlib.Path(target)
 elif path.exists():raise RuntimeError('Unexpected pre-existing compiler path: '+str(path))
 else:path.symlink_to(target)
(root/'provenance/extracted.json').write_text(json.dumps({'packages':len(manifest),'utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'runtime_validated':False},indent=2)+'\n')
print('Extracted genuine resource SDK:',root,flush=True)
