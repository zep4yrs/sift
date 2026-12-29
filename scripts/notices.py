"""Collect notices from locked local dependencies. No third-party network fetches."""
import os, pathlib, tomllib, json
from collections import defaultdict
root=pathlib.Path(__file__).resolve().parents[1]
app=root/'src-tauri'
registry=pathlib.Path(os.environ.get('CARGO_HOME',pathlib.Path.home()/'.cargo'))/'registry/src'
bodies=defaultdict(list)
index=[]
def add(label,p):
    if not p.is_file() or p.stat().st_size>300000:return
    body=p.read_text(encoding='utf-8',errors='replace').strip()
    if body and label not in bodies[body]:bodies[body].append(label)
for pkg in tomllib.loads((app/'Cargo.lock').read_text(encoding='utf-8'))['package']:
    if 'source' not in pkg:continue
    label=pkg['name']+' '+pkg['version']
    path=next(registry.glob('*/'+pkg['name']+'-'+pkg['version']),None)
    if not path:continue
    spec=tomllib.loads((path/'Cargo.toml').read_text(encoding='utf-8'))['package']
    index.append(label+'  '+spec.get('license',spec.get('license-file','see package'))+'  '+spec.get('repository','https://crates.io/crates/'+pkg['name']))
    for f in path.iterdir():
        if f.name.lower().startswith(('license','licence','notice','copying')):add(label,f)
for name in ['react','react-dom','scheduler','lucide-react','@fontsource-variable/outfit','@tauri-apps/api']:
    path=root/'node_modules'/name
    spec=json.loads((path/'package.json').read_text(encoding='utf-8'))
    label=name+' '+spec['version']
    index.append(label+'  '+str(spec.get('license',''))+'  https://www.npmjs.com/package/'+name)
    for f in path.glob('LICENSE*'):add(label,f)
for notice in (app/'models').glob('LICENSE-*.txt'):add(notice.stem.removeprefix('LICENSE-'),notice)
text='Sift | Third-party notices\n\nSome packages below are build or target specific. See Cargo.lock and package-lock.json for the exact dependency graph.\n\n'
text+='\n'.join(sorted(index))+'\n'
for body,projects in sorted(bodies.items(),key=lambda p:p[1][0].lower()):
    text+='\n'+'='*72+'\n'+', '.join(sorted(projects))+'\n'+'='*72+'\n'+body+'\n'
dest=app/'THIRD-PARTY.txt'
dest.write_bytes(text.encode('utf-8'))
print(len(index),'packages,',len(bodies),'notice texts,',dest.stat().st_size,'bytes')
