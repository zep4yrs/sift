"""Reproduce the tiny offline OCR assets (build-time only).
Install onnx, onnxruntime, numpy and PyYAML into a separate Python environment.
Usage: python scripts/paddle.py [folder containing the two official model trees]
"""
from pathlib import Path
from hashlib import sha256
import sys
import urllib.request
import numpy as np
import onnx
import onnxruntime as ort
import yaml

ROOT = Path(__file__).resolve().parents[1]
CACHE = Path(sys.argv[1]) if len(sys.argv)>1 else ROOT / '.local'
MODELS = ROOT / 'src-tauri/models'
UPSTREAM = {
    'det': ('2ba1506c0380b8f0b03dd142459aac66d4421f6c','193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8'),
    'rec': ('2612ab37152ae0a677521bae4e1e3d4fb4cf7c30','9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6'),
}
def fetch(kind,name,digest):
    repo='PP-OCRv6_tiny_'+kind+'_onnx'
    local=CACHE/repo/name
    if not local.is_file():
        local.parent.mkdir(exist_ok=True,parents=True)
        url=f'https://huggingface.co/PaddlePaddle/{repo}/resolve/{UPSTREAM[kind][0]}/{name}'
        with urllib.request.urlopen(url,timeout=90) as response:
            data=response.read(8*1024*1024)
        if sha256(data).hexdigest()!=digest: raise ValueError('Model digest mismatch')
        local.write_bytes(data)
    data=local.read_bytes()
    if sha256(data).hexdigest()!=digest: raise ValueError(f'Bad digest for {local}')
    return data

def check_ir9(data):
    original=onnx.load_model_from_string(data)
    assert original.ir_version==10 and original.opset_import[0].version==14
    assert not original.functions and not original.graph.metadata_props
    assert all(not n.metadata_props and not n.overload for n in original.graph.node)
    assert data[:2]==bytes([8,10])
    adapted=bytes([8,9])+data[2:]
    result=onnx.load_model_from_string(adapted)
    assert result.graph==original.graph and result.opset_import==original.opset_import
    onnx.checker.check_model(result,full_check=True)
    options=ort.SessionOptions()
    options.intra_op_num_threads=2
    a,b=[ort.InferenceSession(buf,sess_options=options,providers=['CPUExecutionProvider']) for buf in (data,adapted)]
    for h,w in [(128,224),(544,960),(768,512)]:
        array=np.random.default_rng(42).standard_normal((1,3,h,w)).astype('float32')
        before,after=[m.run(None,{'x':array})[0] for m in (a,b)]
        np.testing.assert_array_equal(before,after)
        print('Identical detector outputs',before.shape)
    return adapted

if __name__=='__main__':
    MODELS.mkdir(exist_ok=True,parents=True)
    for part,(_,digest) in UPSTREAM.items():
        data=fetch(part,'inference.onnx',digest)
        if part=='det': data=check_ir9(data)
        else: onnx.checker.check_model(onnx.load_model_from_string(data),full_check=True)
        (MODELS/('ppocr-'+part+'.onnx')).write_bytes(data)
    cfg=yaml.safe_load(fetch('rec','inference.yml','66170210bad538e83fff3c4a3867e547d6bf20b50d64b20347c4b913f3034ea1'))
    vocab=['']+cfg['PostProcess']['character_dict']+[' ']
    assert len(vocab)==6906 and all('\n' not in s and '\r' not in s for s in vocab)
    (MODELS/'ppocr-keys.txt').write_bytes('\n'.join(vocab).encode('utf-8'))
