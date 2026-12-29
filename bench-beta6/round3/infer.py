"""Collect prefill-only logits for eligible synthetic candidate sets, never customer data."""
from pathlib import Path
import os,sys,json,time,collections,statistics,math
root=Path(sys.argv[1]).resolve()
os.environ.update(HF_HUB_OFFLINE='1',TRANSFORMERS_OFFLINE='1',USE_TORCH='0',TOKENIZERS_PARALLELISM='false')
clock=time.perf_counter_ns
def elapsed(t):return (clock()-t)/1e6
def rows(ds):
    beams={}
    for l in (root/ds).read_text().splitlines():
        parts=l.split('\t')
        if l.startswith('BEAM'):beams[int(parts[0][-1])]=(int(parts[1])/1e6,json.loads(parts[2]))
        if l.startswith('LIST'):options=json.loads(parts[1])
        if l.startswith('ROW'):yield parts,beams.copy(),options
def sets():
    names=['validation','hold100','hold24','data','learn','left0','left1']+['personal'+str(i) for i in range(4)]+[f'single{n}-{i}' for n in range(4) for i in range(16)]
    extra=sys.argv[2:]
    return [n for n in names if not extra or n in extra]
def eligible(r,base):
    return (not r['protected']) and r['ambiguous'] and r['paths'][0]['text']==base and r['margin'] is not None
if __name__=='__main__' or os.environ.get('KEYKEY_LIVE')=='1':
    import psutil
    proc=psutil.Process()
    t=clock()
    import mlx.core as mx
    from mlx_lm import load
    model,tok=load(str(root.parent/'qwen'))
    mx.set_cache_limit(16*1024**2)
    print('load_ms',elapsed(t),flush=True)
    def score(strings):
        seq=[[151643]+tok.encode(x,add_special_tokens=False) for x in strings]
        length=max(map(len,seq))
        ids=mx.array([s+[0]*(length-len(s)) for s in seq])
        logits=model(ids[:,:-1]).astype(mx.float32)
        lp=mx.take_along_axis(logits,ids[:,1:,None],axis=-1).squeeze(-1)-mx.logsumexp(logits,axis=-1)
        return mx.stack([lp[i,:len(s)-1].mean() for i,s in enumerate(seq)]).tolist()
    for j in range(4):
        t=clock()
        score(['我要去公園','我要去公元','我要去工員'])
        print('warm_ms',j,elapsed(t),flush=True)
if __name__=='__main__':
    with (root/'scores.jsonl').open('w') as out:
        for ds in sets():
            for i,(row,beams,_) in enumerate(rows(ds)):
                ks=[3,5,8]
                for k in ks[i%3:]+ks[:i%3]:
                    ns,r=beams[k]
                    if not eligible(r,row[9]):continue
                    texts=[p['text'] for p in r['paths']]
                    t=clock()
                    lp=score(texts)
                    ms=elapsed(t)
                    assert all(map(math.isfinite,lp))
                    print(json.dumps([ds,i,k,lp,ms,proc.memory_info().rss/1e6]),file=out,flush=True)
            print(ds,flush=True)
