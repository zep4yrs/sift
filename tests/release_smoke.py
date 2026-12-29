"""Exercise the shipped reader entry points on synthetic data and verify the NSIS payload."""
from __future__ import annotations
from pathlib import Path
import hashlib,json,subprocess,sys,tempfile,time,shutil
sys.stdout.reconfigure(encoding="utf-8",errors="replace")
ROOT=Path(__file__).resolve().parents[1]
VERSION=json.loads((ROOT/'src-tauri/tauri.conf.json').read_text(encoding='utf-8'))['version']
OUT=ROOT/'release'/VERSION
def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,'sha256').hexdigest()
def run(exe,args,data):
    t=time.perf_counter()
    p=subprocess.run([str(exe),*args],input=data,capture_output=True,timeout=90,cwd=exe.parent,creationflags=subprocess.CREATE_NO_WINDOW)
    if p.returncode: raise RuntimeError([exe.name,p.returncode,p.stderr[:350]])
    return p.stdout,round(time.perf_counter()-t,3)
def check(path):
    exe=path/"Sift.exe"
    lite=path.name=="Lite"
    for row in (path/'SHA256SUMS.txt').read_text(encoding='utf-8-sig').splitlines():
        checksum,name=row.split('  ',1)
        assert (path/name).is_file()
        assert digest(path/name)==checksum,name
    installer=path/f'拾序-Sift-{VERSION}-x64-setup.exe'
    assert installer.is_file(),installer
    cmd=shutil.which('7z.exe')
    assert cmd
    with tempfile.TemporaryDirectory(prefix='SiftInstallTest-') as temp:
        subprocess.run([cmd,"t",str(installer)],check=True,capture_output=True)
        subprocess.run([cmd,'x','-o'+temp,str(installer),'sift.exe','THIRD-PARTY.txt','MODELS.md','LICENSE.txt','NOTICE.txt'],check=True,capture_output=True)
        # Tauri patches its format slot on the NSIS copy, then restores UNK
        # on the portable output. Check every byte, allowing just this slot.
        original=exe.read_bytes()
        packaged=(Path(temp)/'sift.exe').read_bytes()
        marker=b'_TYPE_VAR_UNK'
        assert original.count(marker)==1
        assert original.replace(marker,b'_TYPE_VAR_NSS',1)==packaged
        for file in ('THIRD-PARTY.txt','MODELS.md','LICENSE.txt','NOTICE.txt'):
            assert digest(Path(temp)/file)==digest(path/file),file
    print("verified",path.name,installer.name,exe.stat().st_size,'bytes')
    for stem,expected in [('linear','线性代数期末模拟试卷D卷'),('advanced','高等代数期末模拟试卷E卷')]:
        for ext in ('pdf','png'):
            data=(ROOT/'src-tauri/fixtures'/f'{stem}.{ext}').read_bytes()
            raw,secs=run(exe,['--local-reader',ext],data)
            result=json.loads(raw)['Ok']
            assert expected in ''.join(result['text'].split()),result
            if not lite:assert 'PP-OCRv6' in result['source'] and not result['uncertain']
            print(stem,ext,result['source'],secs)
    malformed,_=run(exe,['--local-reader','pdf'],b'Not a PDF')
    assert 'Err' in json.loads(malformed)
    raw,_=run(exe,['--local-reader','txt'],'中文会议纪要\n示例内容'.encode())
    assert json.loads(raw)['Ok']['text'].startswith('中文会议纪要')
    if lite:return
    pack=OUT/"Sift-GLM-OCR"
    for line in (ROOT/'src-tauri/models/vision-b3.tsv').read_text().splitlines():
        _,length,name=line.split('\t')
        assert (pack/name).stat().st_size==int(length)
        assert digest(pack/name)==digest(ROOT/'.local/glm/assets'/name)
    pixels,t=run(exe,['--vision-frame','pdf'],(ROOT/'src-tauri/fixtures/advanced.pdf').read_bytes())
    raw,secs=run(pack/'sift-vision.exe',[],pixels)
    text=''.join(raw.decode('utf-8').split())
    assert '高等代数期末模拟试卷E卷' in text,text
    print('GLM-OCR',text,t,secs)
if __name__=='__main__':
    check(OUT/'Lite')
    if '--lite' not in sys.argv:check(OUT)
    print("PASS release smoke")
