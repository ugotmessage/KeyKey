from pathlib import Path
import json,sys,collections,math
root=Path(sys.argv[1])
sets=Path('../bench-beta5/sets')
def quant(a,p):return round(sorted(a)[math.ceil(len(a)*p)-1],3) if a else '-'
def table(name,header):
    f=open(name+'.tsv','w')
    print(*header.split(),sep='\t',file=f)
    return f
scores=table('scores','set mode n first top3 target sentence')
lat=table('latency','set mode n p50_ms p95_ms max_sampled_RSS_MB')
diff=table('changes','set mode gold base actual old_rank rank')
abl=table('ablation','set mode first_delta sentence_delta wins losses')
raw=table('raw','set id group expected mode first_rank output_ms composition')
oracle=table('coverage','set n in_five top_path_equal protected ambiguous')
def loglines(ds,v,label):
    return [x.split('\t') for x in (root/(ds+'.'+v)).read_text().splitlines() if x.startswith(label+'\t')]
models={}
for v in ['A','B']:
    models[v]=collections.defaultdict(list)
    for line in (root/(v+'.jsonl')).read_text().splitlines():
        ds,*entry=json.loads(line)
        models[v][ds].append(entry)
for ds in models['A']:
    file=Path('hold100.tsv') if ds=='hold100' else sets/({'hold24':'hold','learn':'data'}.get(ds,ds)+'.tsv')
    if ds.startswith('same'):file=root/'same.tsv'
    rows=[s.split('\t') for s in file.read_text().splitlines()]
    if ds.startswith('same'):rows=[(sets/'data.tsv').read_text().splitlines()[int(ds[4:])].split('\t')]
    else:rows=[s for s in rows if s[0]!='train']
    baseline={v:loglines(ds,v,'ROW') for v in ('b4','b5','pmi')}
    details=loglines(ds,'pmi','BEST')
    assert all(len(ls)==len(rows) for ls in [*baseline.values(),details,models['A'][ds],models['B'][ds]])
    stats=collections.defaultdict(list)
    cov=[0]*4
    for i,(_,gold,a,target,_) in enumerate(rows):
        at=int(a)
        base=baseline['pmi'][i]
        _,ns,path,options=details[i]
        obj=json.loads(path)
        choices=json.loads(options)
        paths=obj['paths']
        strings=[p['text'] for p in paths]
        for j,hit in enumerate([gold in strings,strings[0]==base[9],obj['protected'],obj['ambiguous']]):cov[j]+=hit
        def add(mode,rank,text,ms,rss=0):
            stats[mode].append([rank==1,0<rank<=3,text[at:at+len(target)]==target,text==gold,ms,rss])
            print(ds,i,base[1],gold,mode,rank,round(ms,4),text,sep='\t',file=raw)
            if text!=base[9] or rank!=int(base[3]):print(ds,mode,gold,base[9],text,base[3],rank,sep='\t',file=diff)
        for v,arr in baseline.items():
            row=arr[i]
            assert row[2]==gold
            add(v,int(row[3]),row[9],int(row[7])/1e6)
        data={}
        for v in ('A','B'):
            seq,lp,ms,rss=models[v][ds][i]
            assert seq==strings
            data[v]=(lp,ms,rss)
        for mode in ('A','B','AB','guarded'):
            methods='B' if mode=='guarded' else mode
            valid=[data[v][0] for v in methods if data[v][0] is not None]
            winner=0
            if valid and obj['ambiguous'] and not obj['protected']:
                values=[sum(s[j]-max(s) for s in valid)/len(valid) for j in range(len(paths))]
                winner=max(range(len(paths)),key=lambda j:paths[j]['base_score']+0.5*max(-2,values[j]))
            rank=int(base[3])
            text=base[9]
            if mode=='guarded' and (strings[0]!=text or float(ns)/1e6+data['B'][1]>=27):winner=0
            if winner:
                text=strings[winner]
                seg=next((s for s in paths[winner]['segments'] if s['start']<=at<s['start']+s['span']),None)
                if seg and seg['text'] in choices:
                    order=[seg['text']]+[x for x in choices if x!=seg['text']]
                    rank=order.index(target)+1 if target in order else 0
            ms=sum(data[v][1] for v in methods if data[v][0] is not None)
            add(mode,rank,text,ms,sum(data[v][2] for v in methods))
    print(ds,len(rows),*cov,sep='\t',file=oracle)
    for v,r in stats.items():
        print(ds,v,len(r),*[sum(x[k] for x in r) for k in range(4)],sep='\t',file=scores)
        times=[x[4] for x in r if x[4]>0]
        print(ds,v,len(times),quant(times,.5),quant(times,.95),round(max(x[5] for x in r),2) or '-',sep='\t',file=lat)
        p=stats['pmi']
        print(ds,v,*[sum(x[k]-y[k] for x,y in zip(r,p)) for k in (0,3)],sum(x[3]>y[3] for x,y in zip(r,p)),sum(x[3]<y[3] for x,y in zip(r,p)),sep='\t',file=abl)
