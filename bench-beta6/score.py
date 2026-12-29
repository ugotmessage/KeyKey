"""Offline-only inference. No decoding and no network model resolution."""
import os,sys,json,time
from pathlib import Path
os.environ.update(HF_HUB_OFFLINE='1',TRANSFORMERS_OFFLINE='1',USE_TORCH='0',TOKENIZERS_PARALLELISM='false')
from time import perf_counter as clock
import psutil,numpy as np
root=Path(sys.argv[1]).resolve()
mode=sys.argv[2]
proc=psutil.Process()
rss=lambda:proc.memory_info().rss/1e6
start=clock()
if mode=='A':
    import coremltools as ct
    from tokenizers import Tokenizer
    tok=Tokenizer.from_file(str(root/'mac/tokenizer.json'))
    model=ct.models.MLModel(str(root/'MacBertFixed.mlpackage'),compute_units=ct.ComputeUnit.CPU_AND_NE)
    def score(strings):
        seq=[tok.encode(x).ids for x in strings]
        if len(set(map(len,seq)))!=1 or len(seq[0])>16:return None
        ids=np.array(seq,np.int32)
        diff=np.where((ids!=ids[0]).any(axis=0))[0]
        if not len(diff):return None
        x=np.zeros((1,16),np.int32)
        x[0,:ids.shape[1]]=ids[0]
        x[0,diff]=tok.token_to_id('[MASK]')
        pred=next(iter(model.predict({'ids':x,'mask':(x!=0).astype(np.int32)}).values()))
        logits=pred[0,diff].astype(np.float32)
        logits-=logits.max(axis=1,keepdims=True)
        logits-=np.log(np.exp(logits).sum(axis=1,keepdims=True))
        return logits[np.arange(len(diff)),ids[:,diff]].mean(axis=1).tolist()
elif mode=='B':
    import mlx.core as mx
    from mlx_lm import load
    model,tok=load(str(root/'qwen'))
    mx.set_cache_limit(16*1024**2)
    def score(strings):
        seq=[[151643]+tok.encode(x,add_special_tokens=False) for x in strings]
        length=max(map(len,seq))
        ids=mx.array([s+[0]*(length-len(s)) for s in seq])
        logits=model(ids[:,:-1]).astype(mx.float32)
        lp=mx.take_along_axis(logits,ids[:,1:,None],axis=-1).squeeze(-1)-mx.logsumexp(logits,axis=-1)
        return mx.stack([lp[i,:len(s)-1].mean() for i,s in enumerate(seq)]).tolist()
loadms=(clock()-start)*1000
warm=score(['他去了公園','他去了公元'])
print(mode,loadms,rss(),warm,flush=True)
assert warm and np.isfinite(warm).all() and warm[0]!=warm[1]
with (root/(mode+'.jsonl')).open('w') as out:
    for ds in ['hold100','hold24','data','learn','left0','left1','personal']+['same'+str(i) for i in range(16)]:
        for line in (root/(ds+'.pmi')).read_text().splitlines():
            if not line.startswith('BEST'):continue
            item=json.loads(line.split('\t')[2])
            strings=[p['text'] for p in item['paths']]
            t=clock()
            values=score(strings) if len(strings)>1 else None
            ms=1000*(clock()-t)
            if values is not None:assert np.isfinite(values).all()
            print(json.dumps([ds,strings,values,ms,rss()]),file=out,flush=True)
        print(ds,rss(),flush=True)
