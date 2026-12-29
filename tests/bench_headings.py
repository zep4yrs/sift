"""Synthetic printed-header and CPU working-set check. No personal files."""
from pathlib import Path
import sys, io, json, subprocess, os, time, statistics, hashlib
import psutil,threading
from PIL import Image, ImageDraw, ImageFont
ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'release'/json.loads((ROOT/'src-tauri/tauri.conf.json').read_text(encoding='utf-8'))['version']
FONT=Path(os.environ['WINDIR'])/'Fonts'
sys.stdout.reconfigure(encoding='utf-8',errors='replace')
def sample(title,font,height,x,y,top):
    im=Image.new('RGB',(1200,900),'white')
    d=ImageDraw.Draw(im)
    face=lambda pt: ImageFont.truetype(str(FONT/font),pt)
    if top:d.text((70,22),top,fill='#636975',font=face(18))
    d.text((x,y),title,fill='#131929',font=face(height))
    d.line((64,220,1136,220),fill='#acb6c3',width=2)
    d.text((78,267),'适用范围   对照验收样本      仅供本机测试',font=face(24),fill='#4a5468')
    d.text((78,345),'请按附件所列信息核对日期和章节。',font=face(22),fill='#4a5468')
    b=io.BytesIO();im.save(b,'PNG');return b.getvalue()
def measure(exe,args,source):
    t0=time.perf_counter()
    proc=subprocess.Popen([str(exe),*args],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,creationflags=subprocess.CREATE_NO_WINDOW,cwd=exe.parent)
    try:
        live=psutil.Process(proc.pid);peak=0;cpu=0
        chunks=[]
        rx=threading.Thread(target=lambda:chunks.append(proc.stdout.read()),daemon=True)
        rx.start()
        proc.stdin.write(source);proc.stdin.close()
        while proc.poll() is None:
            if time.perf_counter()-t0>95:raise TimeoutError()
            try:
                mem=live.memory_info()
                peak=max(peak,mem.peak_wset)
                t=live.cpu_times();cpu=max(cpu,t.user+t.system)
            except psutil.NoSuchProcess:break
            time.sleep(.012)
        proc.wait(timeout=4)
        assert proc.returncode==0,proc.returncode
        rx.join(timeout=4);out=chunks[0]
    finally:
        if proc.poll() is None:proc.kill();proc.wait()
    return out,{'wall_s':round(time.perf_counter()-t0,3),'cpu_s':round(cpu,3),'peak_process_mib':round(peak/1048576,1)}
def main():
    samples=[
    ('大学物理实验报告','msyh.ttc',42,82,104,''),
    ('秋季项目评审会议纪要','simsun.ttc',46,271,110,''),
    ('上海出差交通费报销单','msyhbd.ttc',52,185,95,''),
    ('高等数学期末模拟试卷 B 卷','simsun.ttc',39,90,108,''),
    ('第三届大学生数学建模竞赛报名表','msyh.ttc',38,244,117,''),
    ('城际列车乘车信息表','simhei.ttf',44,78,96,''),
    ('应届毕业生个人求职履历','msyh.ttc',54,83,82,'校招资料    仅作示例'),
    ('北辰计划产品需求说明书','msyhbd.ttc',42,156,106,'资料编号   QX 2026 010'),
    ('微积分复习讲义','msyh.ttc',30,322,116,''),
    ('样本房屋租赁协议','simsun.ttc',52,360,71,''),
    ]
    rows=[]
    for (title,font,h,x,y,top) in samples:
        if not (FONT/font).exists():font="msyh.ttc"
        data=sample(title,font,h,x,y,top)
        out,meta=measure(OUT/'Sift.exe',['--local-reader','png'],data)
        result=json.loads(out).get('Ok',{})
        heading=(result.get('text') or '').split('\n')[0]
        ok=''.join(heading.split())==''.join(title.split())
        note=result.get('source','未读到文字')
        row=dict(expected=title,actual=heading,ok=ok,agreement=not result.get('uncertain',True),source=note,**meta)
        rows.append(row);print(title,ok,heading,note,meta,flush=True)
    result={'samples':rows,'exact_count':sum(r['ok'] for r in rows),'confirmed':sum(r['agreement'] for r in rows),'wrong_agreement':sum(r['agreement'] and not r['ok'] for r in rows),'median_s':statistics.median([r['wall_s'] for r in rows]),'peak_mib':max(r['peak_process_mib'] for r in rows)}
    result['median_s']=round(result['median_s'],4)
    result['median_cpu_s']=round(statistics.median(r['cpu_s'] for r in rows),4)
    result['version']=OUT.name
    result['exe_sha256']=hashlib.sha256((OUT/'Sift.exe').read_bytes()).hexdigest()
    f=(ROOT/'src-tauri/fixtures/linear.pdf').read_bytes()
    _,result['pdf_default']=measure(OUT/'Sift.exe',['--local-reader','pdf'],f)
    _,result['pdf_lite']=measure(OUT/'Lite/Sift.exe',['--local-reader','pdf'],f)
    pixels,result['frame']=measure(OUT/'Sift.exe',['--vision-frame','pdf'],f)
    text,result['glm']=measure(OUT/'Sift-GLM-OCR/sift-vision.exe',[],pixels)
    result['glm']['text']=text.decode().strip()
    (ROOT/'docs/heading-check.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n',encoding='utf-8')
    print({k:v for k,v in result.items() if k!='samples'})
if __name__=='__main__':main()
