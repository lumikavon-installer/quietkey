#!/usr/bin/env python3
"""Nonprivileged Debian 13 amd64 compile overlay; no apt/system install/config reads.
Requires a trusted host gpg, Debian archive keyring, curl, dpkg and dpkg-deb.
The signed release authenticates Packages.xz; Packages SHA256 authenticates each deb.
Only Depends/Pre-Depends are resolved (not Recommends or maintainer scripts).
"""
import argparse, concurrent.futures, datetime, email.utils, hashlib, json, lzma, os, pathlib, re, subprocess

parser=argparse.ArgumentParser()
parser.add_argument('--root', type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[2]/'.quietkey-recovery-tools'/'sysroot')
parser.add_argument('--keyring',type=pathlib.Path,default=pathlib.Path('/usr/share/keyrings/debian-archive-keyring.gpg'))
parser.add_argument('--plan-only',action='store_true')
args=parser.parse_args(); root=args.root.resolve();
if os.geteuid() == 0 or root in [pathlib.Path('/'),pathlib.Path('/usr'),pathlib.Path('/etc'),pathlib.Path('/lib')]:
    parser.error('Run as an ordinary user with a dedicated writable sysroot directory')
evidence=root/'provenance'; archives=root/'archives'; gnupg=root/'gnupg'
for path in [root,evidence,archives,gnupg]: path.mkdir(parents=True,exist_ok=True)
gnupg.chmod(0o700)
repositories=[
 ('trixie','https://deb.debian.org/debian',{'04B54C3CDCA79751B16BC6B5225629DF75B188BD','41587F7DB8C774BCCF131416762F67A0B2C39DE4'}),
 ('trixie-security','https://security.debian.org/debian-security',{'5E04A1E3223A19A20706E20F9904613D4CCE68C6'}),
]
roots=['libgtk-3-dev','libwebkit2gtk-4.1-dev','libssl-dev','librsvg2-dev','libxdo-dev','libayatana-appindicator3-dev']

def digest(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()

def download(url,path,expected=None,size=None):
    if path.exists() and expected and digest(path)==expected and (size is None or path.stat().st_size==size): return
    temp=path.with_name(path.name+'.download')
    subprocess.run(['curl','--fail','--silent','--show-error','--location','--proto','=https','--proto-redir','=https','--tlsv1.2','--retry','3','--max-time','180',url,'-o',str(temp)],check=True)
    if expected and digest(temp)!=expected: raise RuntimeError('SHA256 mismatch: '+url)
    if size is not None and temp.stat().st_size!=size: raise RuntimeError('Size mismatch: '+url)
    temp.replace(path)

def fields(block):
    out={}; key=None
    for line in block.splitlines():
        if line.startswith((' ','\t')) and key: out[key]+='\n'+line[1:]
        elif ': ' in line:
            key,value=line.split(': ',1); out[key]=value
    return out

records={}; metadata=[]
for suite,base,trusted in repositories:
    release=evidence/(suite+'-InRelease')
    # Fresh signatures and metadata on every invocation, not stale cached indexes.
    download(base+'/dists/'+suite+'/InRelease',release)
    command=['gpg','--no-options','--homedir',str(gnupg),'--batch','--no-default-keyring','--keyring',str(args.keyring.resolve()),'--lock-never','--status-fd','1','--verify',str(release)]
    verified=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    (evidence/(suite+'-signature.log')).write_text(verified.stdout)
    verified.check_returncode()
    valid=[line.split()[-1] for line in verified.stdout.splitlines() if line.startswith('[GNUPG:] VALIDSIG ')]
    if not trusted.intersection(valid): raise RuntimeError('No expected Debian 13 signature: '+suite)
    signed=release.read_text().split('\n\n',1)[1].split('-----BEGIN PGP SIGNATURE-----',1)[0]
    signed='\n'.join(line[2:] if line.startswith('- ') else line for line in signed.splitlines())+'\n'
    (evidence/(suite+'-Release')).write_text(signed)
    info=fields(signed); now=datetime.datetime.now(datetime.timezone.utc)
    issued=email.utils.parsedate_to_datetime(info['Date'])
    if issued > now+datetime.timedelta(hours=24): raise RuntimeError('Release date is in future')
    if 'Valid-Until' in info and now > email.utils.parsedate_to_datetime(info['Valid-Until']): raise RuntimeError('Expired release: '+suite)
    if info.get('Codename')!=suite: raise RuntimeError('Unexpected release codename')
    index='main/binary-amd64/Packages.xz'
    checksums=signed.split('\nSHA256:\n',1)[1].split('\nSHA512:',1)[0]
    expected,size=next((line.split()[0],int(line.split()[1])) for line in checksums.splitlines() if len(line.split())==3 and line.split()[2]==index)
    path=evidence/(suite+'-Packages.xz'); download(base+'/dists/'+suite+'/'+index,path,expected,size)
    metadata.append({'suite':suite,'base':base,'release_sha256':digest(release),'date':info['Date'],'valid_until':info.get('Valid-Until'),'verified_primary_fingerprints':valid,'index_sha256':expected,'index_size':size})
    for block in lzma.decompress(path.read_bytes()).decode().split('\n\n'):
        pkg=fields(block)
        if pkg.get('Architecture') not in ['amd64','all'] or 'Package' not in pkg: continue
        pkg['_base']=base; pkg['_suite']=suite
        old=records.get(pkg['Package'])
        if not old or subprocess.run(['dpkg','--compare-versions',pkg['Version'],'gt',old['Version']]).returncode==0: records[pkg['Package']]=pkg
    print('Verified index',suite,expected,flush=True)

providers={}
for name,pkg in records.items():
    for p in pkg.get('Provides','').split(','):
        match=re.match(r'\s*([a-z0-9+.-]+)(?:\s*\(=\s*([^)]*)\))?',p)
        if match: providers.setdefault(match[1],[]).append((name,match[2]))

selected={}; reasons={}; edges=[]; pending=list(roots)
pattern=re.compile(r'^\s*([a-z0-9+.-]+)(?::[a-z0-9-]+)?(?:\s*\((<<|<=|=|>=|>>)\s*([^)]*)\))?\s*$')
def compatible(version,op,wanted):
    return not op or bool(version) and subprocess.run(['dpkg','--compare-versions',version,op,wanted]).returncode==0

def choose(group):
    for alternative in group.split('|'):
        match=pattern.match(alternative)
        if not match: raise RuntimeError('Unsupported dependency grammar: '+group)
        name,op,version=match.groups()
        if name in records and compatible(records[name]['Version'],op,version): return name
        alternatives=sorted(providers.get(name,[]),key=lambda v:(v[0] not in selected,v[0]))
        for provider,provided_version in alternatives:
            if compatible(provided_version,op,version): return provider
    raise RuntimeError('Unsatisfied dependency: '+group)

while pending:
    name=pending.pop()
    if name in selected: continue
    selected[name]=records[name]
    pkg=records[name]
    for group in filter(str.strip,(pkg.get('Pre-Depends','')+','+pkg.get('Depends','')).split(',')):
        dep=choose(group); edges.append({'package':name,'requirement':group.strip(),'selected':dep})
        reasons.setdefault(dep,[]).append(name)
        if dep not in selected: pending.append(dep)

manifest=[]
for name,pkg in sorted(selected.items()):
    filename=pkg['Filename']
    if not filename.startswith('pool/') or '..' in pathlib.PurePosixPath(filename).parts: raise RuntimeError('Unexpected archive path')
    manifest.append({'package':name,'version':pkg['Version'],'architecture':pkg['Architecture'],'suite':pkg['_suite'],'url':pkg['_base']+'/'+filename,'filename':filename,'sha256':pkg['SHA256'],'size':int(pkg['Size'])})
(evidence/'repositories.json').write_text(json.dumps(metadata,indent=2)+'\n')
(evidence/'packages.json').write_text(json.dumps(manifest,indent=2)+'\n')
(evidence/'dependency-edges.json').write_text(json.dumps(edges,indent=2)+'\n')
(evidence/'trust-anchor.sha256').write_text(digest(args.keyring)+'  '+str(args.keyring)+'\n')
(evidence/'packages.tsv').write_text('package\tversion\tarchitecture\tsuite\tsha256\turl\n'+''.join('\t'.join(str(p[k]) for k in ['package','version','architecture','suite','sha256','url'])+'\n' for p in manifest))
print('Resolved',len(manifest),'packages;',sum(p['size'] for p in manifest)//1024//1024,'MiB archives',flush=True)
if args.plan_only: raise SystemExit(0)
def fetch(pkg):
    path=archives/pathlib.PurePosixPath(pkg['filename']).name
    download(pkg['url'],path,pkg['sha256'],pkg['size'])
    return path
with concurrent.futures.ThreadPoolExecutor(max_workers=6) as executor:
    paths=list(executor.map(fetch,manifest))
print('All archive SHA256 values verified',flush=True)
for index,path in enumerate(paths,1):
    subprocess.run(['dpkg-deb','--extract',str(path),str(root)],check=True)
    if index%50==0: print('Extracted',index,'/',len(paths),flush=True)
(evidence/'archive-sha256.txt').write_text(''.join(digest(p)+'  archives/'+p.name+'\n' for p in paths))
(evidence/'completed.json').write_text(json.dumps({'utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'roots':roots,'packages':len(manifest),'archive_bytes':sum(p['size'] for p in manifest),'method':'signed Debian HTTPS metadata; hash-verified data archive extraction; no installation or maintainer scripts'},indent=2)+'\n')
print('Sysroot ready:',root,flush=True)
