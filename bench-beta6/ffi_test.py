"""Synthetic-only C ABI smoke test."""
import ctypes as c,json,sys,tempfile
from pathlib import Path
lib=c.CDLL(sys.argv[1])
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
with tempfile.TemporaryDirectory() as tmp:
    db=str(Path('../Source/Distributions/Takao/CookedDatabase/KeyKey.db').resolve()).encode()
    conf=json.dumps(dict(method='smart',user_database=tmp+'/empty.db',learning=dict(bigrams=True,candidate_overrides=True))).encode()
    s=ptr()
    assert lib.guanyinma_session_open(db,c.c_size_t(len(db)),conf,c.c_size_t(len(conf)),c.byref(s))==0
    for key in 'd04Kvu04tj ':
        op=dict(type='character',text=key.lower(),modifiers=dict(shift=key.isupper())) if key!=' ' else dict(type='key',key='space')
        snap=call('apply',s,op)
    view=call('rank',s,{})
    paths=view['ranking']['paths']
    texts=[p['text'] for p in paths]
    assert 1<len(paths)<=5 and all('k' in t for t in texts)
    assert all(''.join(seg['text'] for seg in p['segments'])==p['text'] for p in paths)
    scores=[[i,0 if i==1 else -2] for i in range(len(paths))]
    assert call('rank',s,dict(texts=texts[::-1],scores=scores,alpha=.5))['winner']==0
    assert call('rank',s,dict(texts=texts,scores=scores,alpha=.5))['ranking']==view['ranking']
    assert call('rank',s,{})==view
    lib.guanyinma_session_close(c.byref(s))
    print('C ABI OK',texts)
