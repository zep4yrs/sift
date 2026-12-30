"""Create self-contained portable archives and a clean, allow-listed source snapshot."""
import hashlib, json, sys, tomllib, zipfile
from pathlib import Path

ROOT=Path(__file__).resolve().parent.parent
VERSION=json.loads((ROOT/'src-tauri/tauri.conf.json').read_text(encoding='utf-8'))['version']
DEST=ROOT/'release'/VERSION

def checksum(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream,'sha256').hexdigest()

def package(dest, members):
    staged=dest.with_suffix('.zip.part')
    with zipfile.ZipFile(staged,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=6) as z:
        for path,arcname in sorted(members, key=lambda m:m[1]):
            assert path.resolve().is_relative_to(ROOT.resolve()) and path.is_file() and not path.is_symlink(), path
            assert not Path(arcname).is_absolute() and '..' not in Path(arcname).parts
            z.write(path,arcname=arcname)
    with zipfile.ZipFile(staged,'r') as z:
        assert z.testzip() is None
        assert len(z.namelist())==len(set(z.namelist()))==len(members)
        for path,arcname in members:
            assert hashlib.sha256(z.read(arcname)).hexdigest()==checksum(path)
    staged.replace(dest)
    print(dest.name, dest.stat().st_size, 'bytes',len(members),'entries')

def make_source():
    assert tomllib.loads((ROOT/'src-tauri/Cargo.toml').read_text(encoding='utf-8'))['package']['version']==VERSION
    assert json.loads((ROOT/'package.json').read_text(encoding='utf-8'))['version']==VERSION
    paths=[ROOT/p for p in ['package.json','package-lock.json','tsconfig.json','vite.config.ts','index.html',
        'README.md','README.en.md','CHANGELOG.md','LICENSE','NOTICE.txt','.gitignore','.cnb.yml','.gitattributes','.prettierrc.json','src-tauri/Cargo.toml','src-tauri/Cargo.lock',
        'src-tauri/tauri.conf.json','src-tauri/build.rs','src-tauri/MODELS.md','src-tauri/THIRD-PARTY.txt']]
    for folder in ['.github','public','src','docs','scripts','tests','src-tauri/capabilities','src-tauri/examples',
                   'src-tauri/fixtures','src-tauri/icons','src-tauri/models','src-tauri/src']:
        for path in (ROOT/folder).rglob('*'):
            if not path.is_file() or '__pycache__' in path.parts or path.name.startswith('.'):continue
            assert path.suffix.lower() not in ['.log','.pyo','.pyc','.db','.exe','.sqlite3','.dll','.gguf','.mp4','.bak','.key','.pem','.env'],path
            paths.append(path)
    package(DEST/f'拾序-Sift-{VERSION}-源码.zip',[(p,f'Sift-{VERSION}/'+p.relative_to(ROOT).as_posix()) for p in paths])

def main():
    sys.stdout.reconfigure(encoding='utf-8')
    for edition in ['','Lite']:
        location=DEST/edition
        files=['Sift.exe','使用说明.md','MODELS.md','THIRD-PARTY.txt','LICENSE.txt','NOTICE.txt']
        package(location/f'拾序-Sift-{VERSION}{("-"+edition) if edition else ""}-免安装.zip',
                [(location/name,name) for name in files])
    make_source()
    write_checksums()


def write_checksums():
    for location in [DEST/'Lite',DEST]:
        files=[p for p in location.iterdir() if p.is_file() and p.name!='SHA256SUMS.txt' and p.suffix in ['.exe','.zip','.mp4','.md','.txt']]
        (location/'SHA256SUMS.txt').write_bytes(''.join(f'{checksum(p)}  {p.name}\n' for p in sorted(files)).encode('utf-8'))
if __name__=='__main__':main()
