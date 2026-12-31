"""Collects the license texts of everything in Hush into THIRD-PARTY-LICENSES.txt. Needs gh.
python scripts/licenses.py <ONNX Runtime version, from dist.tsv in the ort-sys crate>"""
import json,subprocess,re,pathlib,sys,collections
ort=sys.argv[1]
def run(*a): return subprocess.run(a,capture_output=True,text=True,encoding='utf8')
m=json.loads(run('cargo','metadata','--format-version','1','--filter-platform','x86_64-pc-windows-msvc').stdout)
tree=run('cargo','tree','-p','hush','-e','normal','--target','x86_64-pc-windows-msvc','--prefix','none','-f','{p}').stdout
want={tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
texts=collections.OrderedDict(); none=[]
def add(who,t):
    t=t.replace('\r\n','\n').strip(); k=re.sub(r'\s+',' ',t); texts.setdefault(k,[t,[]])[1].append(who)
pat=re.compile(r'^(licen[sc]e|copying|notice|copyright|unlicense|ofl)',re.I)
for p in sorted(m['packages'],key=lambda p:p['name']):
    if (p['name'],'v'+p['version']) not in want or p['name'] in('hush','hush-engine','hush-camera'): continue
    d=pathlib.Path(p['manifest_path']).parent; who=f"{p['name']} {p['version']} ({p['license']}) {p['repository'] or 'https://crates.io/crates/'+p['name']}"
    f=[x for x in d.rglob('*') if x.is_file() and pat.match(x.name) and x.suffix.lower() not in('.rs','.py','.c','.h') and len(x.relative_to(d).parts)<=3]
    if not f: none.append(who+(' by '+', '.join(p['authors']) if p['authors'] else ''))
    for x in f: add(who,x.read_text('utf8','replace'))
for n in ['@fontsource-variable/hanken-grotesk','@phosphor-icons/core','svelte','@tauri-apps/api','@tauri-apps/plugin-dialog']:
    d=pathlib.Path('node_modules')/n; f=[x for x in d.iterdir() if pat.match(x.name)]
    v=json.loads((d/'package.json').read_text('utf8')); w=f"{n} {v['version']} ({v['license']})"
    if not f: none.append(w)
    for x in f: add(w,x.read_text('utf8'))
def gh(who,repo,path,ref=None):
    r=run('gh','api','-H','Accept: application/vnd.github.raw',f'repos/{repo}/contents/{path}'+(f'?ref={ref}' if ref else '')); assert r.returncode==0 and len(r.stdout)>200,(who,r.stderr); add(who,r.stdout)
gh('DPDFNet models by Ceva (Apache-2.0) https://github.com/ceva-ip/DPDFNet','ceva-ip/DPDFNet','LICENSE')
gh('usbip-win2 0.9.8.1 (BSD-2-Clause) https://github.com/vadimgrn/usbip-win2','vadimgrn/usbip-win2','LICENSE.txt')
gh('MODNet (Apache-2.0) https://github.com/ZHKKKe/MODNet','ZHKKKe/MODNet','LICENSE')
gh('Depth Anything V2 Small (Apache-2.0) https://github.com/DepthAnything/Depth-Anything-V2','DepthAnything/Depth-Anything-V2','LICENSE')
for f in('LICENSE','NOTICE'): gh(f'2xLiveActionV1_SPAN {f.lower()} (Apache-2.0) https://github.com/jcj83429/upscaling','jcj83429/upscaling','2xLiveActionV1_SPAN/'+f)
gh('YuNet (MIT) https://github.com/opencv/opencv_zoo','opencv/opencv_zoo','models/face_detection_yunet/LICENSE')
import io,urllib.request,zipfile
with zipfile.ZipFile(io.BytesIO(urllib.request.urlopen('https://www.nuget.org/api/v2/package/Microsoft.AI.DirectML/1.15.4',timeout=60).read())) as z:
    for n in z.namelist():
        if n in('LICENSE.txt','ThirdPartyNotices.txt'): add('Microsoft DirectML 1.15.4 https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4',z.read(n).decode('utf8','replace').lstrip('\ufeff'))
gh('RNNoise (BSD-3-Clause) https://github.com/xiph/rnnoise','xiph/rnnoise','COPYING')
gh('libopus (BSD-3-Clause) https://github.com/xiph/opus','xiph/opus','COPYING')
for w,r in [('sonora-aec3 (BSD-3-Clause) https://github.com/dignifiedquire/sonora','dignifiedquire/sonora'),('alloc-stdlib (BSD-3-Clause) https://github.com/dropbox/rust-alloc-no-stdlib','dropbox/rust-alloc-no-stdlib'),('webview2-com, -macros and -sys (MIT) https://github.com/wravery/webview2-rs','wravery/webview2-rs')]:
    q=run('gh','api',f'repos/{r}/license','-q','.path'); gh(w,r,q.stdout.strip())
none=[n for n in none if not n.startswith(('sonora','alloc-','webview2'))]
gh(f'ONNX Runtime {ort} (MIT) https://github.com/microsoft/onnxruntime','microsoft/onnxruntime','LICENSE','v'+ort)
gh(f'Software inside ONNX Runtime {ort}','microsoft/onnxruntime','ThirdPartyNotices.txt','v'+ort)
o=['Licenses of the software included in Hush. THIRD-PARTY.md has the short overview.','The unmodified source of every Rust package, including those under the MPL 2.0, is at https://crates.io/crates/<name>/<version>.','']
if none: o+=['These packages state their license but ship no license text of their own. The standard texts are further down.']+['  '+n for n in none]+['']
for t,w in texts.values(): o+=['='*78]+list(dict.fromkeys(w))+['-'*78,t,'']
pathlib.Path('THIRD-PARTY-LICENSES.txt').write_text('\n'.join(o),'utf8',newline='\n')
print(len(texts),'texts',len(want),'packages'); print('no text:',*none,sep='\n ')
