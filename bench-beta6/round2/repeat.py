from live_core import *
with open('cache.tsv','w') as cache, tempfile.TemporaryDirectory() as tmp,open('repeat.tsv','w') as out:
    print('set','index','cached_request_ms','result_changed',sep='\t',file=cache)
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
            again=clock()
            repeated,_,cached,_=decision(s,q,snap,at)
            if ms:
                print(name,idx,elapsed(again),int(repeated!=text),sep='\t',file=cache)
            choices=snap['candidates']
            before=choices.index(target)+1 if target in choices else 0
            if word:choices.insert(0,choices.pop(choices.index(word)))
            rank=choices.index(target)+1 if target in choices else 0
            assert (snap['composition'],before)==(baseline[idx][0][9],int(baseline[idx][0][3])),(name,w,snap['composition'],baseline[idx][0][9])
            idx+=1
            print(name,w,snap['composition'],text,before,rank,base,total,ms,cached,status,proc.memory_info().rss/1e6,sep='\t',file=out)
            lib.guanyinma_session_close(c.byref(s))
        print(name,idx,infer.cache_info(),flush=True)
