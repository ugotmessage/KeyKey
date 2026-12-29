"""Synthetic-only C ABI smoke test."""
import ctypes as c,json,sys,tempfile
from pathlib import Path
lib=c.CDLL('../../Source/Guanyinma/target/release/libguanyinma.dylib')
ptr=c.c_void_p
def call(name,session,op):
    payload=json.dumps(op).encode()
    result=ptr()
    assert getattr(lib,'guanyinma_session_'+name)(session,payload,c.c_size_t(len(payload)),c.byref(result))==0
    buf=c.create_string_buffer(262144)
    n=c.c_size_t()
    assert lib.guanyinma_result_json(result,buf,c.c_size_t(len(buf)),c.byref(n))==0
    lib.guanyinma_result_close(c.byref(result))
    return json.loads(buf.value)
import os
os.environ['KEYKEY_LIVE']='1'
from infer import *
sys.path.insert(0,'../../DataSource/AISyntheticBigram')
from typing_cost import reading
from functools import lru_cache
@lru_cache(256)
def infer(query,strings):
    return score(strings)
def operations(w,q):
    symbols='ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙'
    keyboard='1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347'
    for i,ch in enumerate(w):
        if ch.isascii():
            yield dict(type='character',text=ch,modifiers=dict(shift=True))
        else:
            syllable=reading(q[2*i:2*i+2])
            for symbol in syllable:yield dict(type='character',text=keyboard[symbols.index(symbol)])
            if syllable[-1] not in 'ˊˇˋ˙':yield dict(type='key',key='space')
def decision(s,q,snap,at):
    t=clock()
    obj=call('rank',s,dict(k=3))['ranking']
    text=snap['composition']
    if not eligible(obj,text) or obj['margin']>=.25:return text,0,0,'skip'
    strings=tuple(p['text'] for p in obj['paths'])
    # Limit intervention to alternatives changing the focused reading.
    if not any(len(w)==len(text) and w[at]!=text[at] for w in strings[1:]):return text,0,0,'skip'
    start=clock()
    lp=infer(q,strings)
    ms=elapsed(start)
    if elapsed(t)>=27:return text,0,ms,'timeout'
    scores=list(enumerate(x-max(lp) for x in lp))
    win=call('rank',s,dict(k=3,texts=strings,scores=scores,alpha=.5))['winner']
    if elapsed(t)>=27:return text,0,ms,'timeout'
    seg=next((x for x in obj['paths'][win]['segments'] if x['start']==at),None)
    if not seg or seg['text'] not in snap['candidates']:return text,0,ms,'boundary'
    end=at+seg['span']
    if strings[win][:at]!=text[:at] or strings[win][end:]!=text[end:]:return text,0,ms,'outside'
    return strings[win],seg['text'] if win else 0,ms,'accept' if win else 'keep'
db=str(Path('../../Source/Distributions/Takao/CookedDatabase/KeyKey.db').resolve()).encode()
with tempfile.TemporaryDirectory() as tmp,open('live.tsv','w') as out:
    print('set gold old new oldrank rank input_ms total_ms model_ms cached_ms status rss_mb',file=out,sep='\t')
    for name,file in [('validation','validation.tsv'),('hold100','../hold100.tsv'),('hold24','../../bench-beta5/sets/hold.tsv'),('data','../../bench-beta5/sets/data.tsv')]:
        infer.cache_clear()
        baseline=list(rows(name))
        idx=0
        for line in Path(file).read_text().splitlines():
            group,w,a,target,q=line.split('\t')
            if group=='train':continue
            at=int(a)
            ops=list(operations(w,q))
            s=ptr()
            conf=json.dumps(dict(method='smart',user_database=tmp+'/'+name+'.db',learning=dict(bigrams=True,candidate_overrides=True),smart=dict(space_opens_candidates=False))).encode()
            assert lib.guanyinma_session_open(db,c.c_size_t(len(db)),conf,c.c_size_t(len(conf)),c.byref(s))==0
            t=clock()
            for op in ops:snap=call('apply',s,op)
            snap=call('apply',s,dict(type='open_candidates',index=at))
            base=elapsed(t)
            text,word,ms,status=decision(s,q,snap,at)
            total=elapsed(t)
            _,_,cached,_=decision(s,q,snap,at)
            choices=snap['candidates']
            before=choices.index(target)+1 if target in choices else 0
            if word:choices.insert(0,choices.pop(choices.index(word)))
            rank=choices.index(target)+1 if target in choices else 0
            assert (snap['composition'],before)==(baseline[idx][0][9],int(baseline[idx][0][3])),(name,w,snap['composition'],baseline[idx][0][9])
            idx+=1
            print(name,w,snap['composition'],text,before,rank,base,total,ms,cached,status,proc.memory_info().rss/1e6,sep='\t',file=out)
            lib.guanyinma_session_close(c.byref(s))
        print(name,idx,infer.cache_info(),flush=True)
