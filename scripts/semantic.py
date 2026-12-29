"""Rebuild fixed reference vectors from the pinned, offline BGE model. No personal paths."""
import onnxruntime as ort, numpy as np, time, re, json
from pathlib import Path
from hashlib import sha256
base=Path(__file__).resolve().parent.parent/"src-tauri"/"models"
path=base/"bge-zh-q8.onnx"
assert sha256(path.read_bytes()).hexdigest()=="15b717c382bcb518ba457b93ea6850ede7f4f1cd8937454aa06972366cd19bcc"
# U+2028 is a vocabulary entry; splitlines() would shift all subsequent token IDs.
vocab={word:i for i,word in enumerate((base/"vocab.txt").read_text(encoding="utf-8").rstrip("\n").split("\n"))}
assert vocab["城"] == 1814 and len(vocab)==21128
o=ort.SessionOptions()
o.intra_op_num_threads=2
o.inter_op_num_threads=1
t0=time.perf_counter()
s=ort.InferenceSession(str(path),sess_options=o,providers=["CPUExecutionProvider"])
def tokens(text):
    ids=[101]
    for word in re.findall(r"[0-9a-z]+|[^\s]",text.lower())[:80]:
        if word in vocab:ids.append(vocab[word]);continue
        pieces=[];start=0
        while start<len(word):
            for end in range(len(word),start,-1):
                key=("##" if start else "")+word[start:end]
                if key in vocab:
                    pieces.append(vocab[key]);start=end;break
            else:pieces=[100];break
        ids+=pieces
    return ids[:79]+[102]
def encode(t):
    x=np.array([tokens(t)],np.int64)
    y=s.run(None,{"input_ids":x,"attention_mask":np.ones_like(x),"token_type_ids":np.zeros_like(x)})[0][0,0,:]
    return y/np.linalg.norm(y)
def make():
    lines=(base/"references.tsv").read_text(encoding="utf-8").splitlines()
    labels=[];vectors=[]
    for line in lines:
        label,*texts=line.split("\t")
        for text in texts:
            labels.append(label);vectors.append(encode(text))
    f=np.stack(vectors).astype("<f4")
    (base/"centroids.f32").write_bytes(f.tobytes())
    print(f.shape,"init and prototypes",round((time.perf_counter()-t0)*1000,1),"ms")
    data=["关于做好新生校园卡补办工作的通知","李同学的应聘履历及技术能力介绍","四月房租出租人与承租人签字盖章","电商平台购买电脑配件后开具的电子票据","明天几点出发到北京南站的铁路乘车凭证","三月复习微积分的课堂ppt","第三届大学生数学建模比赛提交作品表格","青岛五天四晚的吃住游玩路线","四月二日晨会问题讨论及负责人安排","本科阶段各科分数及毕业学位证明","论文方法章节引用格式说明","附件一","截图","明天去吃什么","附件_20261009","猫猫和小狗","毕业旅行路线","山水风景照","帮忙看下","导出日志","你好世界","写给妈妈的一封信","化学练习册习题详解","城际列车乘车信息表","一季度收入支出核算单据","关于本次招标的中标结果公示","第34次团队讨论，参与成员张三李四，确定由王五负责","上月住宿费用增值税普通票据","游戏更新说明","2026年校园春季招聘会登记表"]
    start=time.perf_counter()
    for text in data:
        scores=f@encode(text)
        vals=sorted(((max(scores[i] for i,l in enumerate(labels) if l==k),k) for k in dict.fromkeys(labels)),reverse=True)
        print("%.3f +%.3f"%(vals[0][0],vals[0][0]-vals[1][0]),vals[0][1],text)
    print("ms per",round((time.perf_counter()-start)*1000/len(data),2))
if __name__=="__main__":make()
