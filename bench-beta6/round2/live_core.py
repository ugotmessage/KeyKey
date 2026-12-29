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
