from infer import *
setsdir=Path('../../bench-beta5/sets')
pmi={tuple(x[:2]):float(x[2]) for line in (Path('../../Source/Guanyinma/src/context-pmi.tsv').read_text().splitlines()) if (x:=line.split())}
calls={(ds,i,k):(lp,ms,rss) for ds,i,k,lp,ms,rss in map(json.loads,(root/'scores.jsonl').open())}
def truth(ds):
    if ds.startswith('single'):
        j=int(ds.split('-')[1])
        data=(setsdir/'data.tsv').read_text().splitlines()
        return [data[j],data[j^1]]
    name='personal' if ds.startswith('personal') else {'learn':'data','hold24':'hold'}.get(ds,ds)
    f={'validation':Path('validation.tsv'),'hold100':Path('../hold100.tsv')}.get(name,setsdir/(name+'.tsv'))
    return [l for l in f.read_text().splitlines() if not l.startswith('train\t')]
def assoc(path):
    words=[s['text'] for s in path['segments']]
    return min(1,sum(pmi.get(pair,0) for pair in zip(words,words[1:]))/6)
def result(ds,i,row,beams,options,label,k,threshold,weight,qwen):
    g,w,a,t,_=label.split('\t')
    assert w==row[2]
    at=int(a)
    rank=int(row[3])
    base=row[9]
    text=base
    ns,r=beams[k]
    paths=r['paths']
    ms=0
    timeout=False
    if eligible(r,base) and r['margin']<threshold:
        bias=[weight*assoc(p) for p in paths] if weight else [0]*len(paths)
        if qwen:
            lp,ms,rss=calls[ds,i,k]
            timeout=ms+ns>=27
            if not timeout:
                bias=[x+.5*max(-2,s-max(lp)) for x,s in zip(bias,lp)]
        win=max(range(len(paths)),key=lambda j:paths[j]['base_score']+bias[j])
        if win and not timeout:
            text=paths[win]['text']
            seg=next((s for s in paths[win]['segments'] if s['start']<=at<s['start']+s['span']),None)
            if seg and seg['text'] in options:
                order=[seg['text']]+[x for x in options if x!=seg['text']]
                rank=order.index(t)+1 if t in order else 0
    return (rank==1,0<rank<=3,text[at:at+len(t)]==t,text==w,ms,timeout,text,rank,ns)
def quant(a,p):return round(sorted(a)[math.ceil(len(a)*p)-1],4) if a else '-'
def tab(name,fields):
    f=open(name+'.tsv','w')
    print(*fields.split(),sep='\t',file=f)
    return lambda *a: print(*a,sep='\t',file=f)
scores=tab('scores','set variant n first top3 target sentence calls timeouts wins losses')
coverage=tab('coverage','set k n in_beam absent different_first locked')
changes=tab('changes','set variant gold base text old_rank rank')
lat=tab('latency','set variant n calls model50 model95 beam50 beam95 rust50 rust95 sum50 sum95')
grid=tab('grid','k margin weight first target sentence calls losses')
raw=tab('raw','set group variant gold rank output model_ms input_ms beam_ms timeout')
def get(ds):
    truthset=truth(ds)
    case=list(rows(ds))
    assert len(case)==len(truthset)
    return [(ds,i,*x,y) for i,(x,y) in enumerate(zip(case,truthset))]
valid=get('validation')
def run(cases,params):return [result(*c,*params) for c in cases]
def metrics(cases,rows):
    hits=[sum(r[j] for r in rows) for j in range(4)]
    losses=sum(c[2][5]=='true' and not r[3] for c,r in zip(cases,rows))
    return hits,losses
pool=[]
for k in [3,5,8]:
    for m in [.25,.5,1]:
        for weight in [0,.2]:
            params=(k,m,weight,True)
            vals=run(valid,params)
            hits,loss=metrics(valid,vals)
            cnt=sum(r[4]>0 for r in vals)
            grid(k,m,weight,hits[0],hits[2],hits[3],cnt,loss)
            pool.append(((hits[3],-loss,hits[0],hits[2],-cnt,-k,-weight),params))
chosen=max(pool)[1]
print('selected',chosen)
variants={'base':(5,0,0,False),'stats':(5,1,.2,False),'q3':(3,1,0,True),'q5':(5,1,0,True),'q8':(8,1,0,True),'hybrid':(5,1,.2,True),'selected':chosen}
datasets={n:get(n) for n in sets() if not n.startswith('single')}
datasets['articles']=[x for x in datasets['learn'] if x[2][1]=='v5']
for j,name in enumerate(['same','opposite']):
    for n in range(4):datasets[name+str(n)]=[get('single%d-%d'%(n,i))[j] for i in range(16)]
for ds,cases in datasets.items():
    for k in [3,5,8]:
        found=sum(c[2][2] in [p['text'] for p in c[3][k][1]['paths']] for c in cases)
        coverage(ds,k,len(cases),found,len(cases)-found,sum(c[2][9]!=c[3][k][1]['paths'][0]['text'] for c in cases),sum(c[3][k][1]['protected'] for c in cases))
    for v,params in variants.items():
        vals=run(cases,params)
        hits,loss=metrics(cases,vals)
        ms=[x[4] for x in vals if x[4]]
        ns=[x[8] for x in vals]
        rust=[int(x[2][7])/1e6 for x in cases]
        sums=[t+(x[8]+x[4] if v!='base' else 0) for t,x in zip(rust,vals)]
        scores(ds,v,len(vals),*hits,len(ms),sum(x[5] for x in vals),sum(c[2][5]!='true' and r[3] for c,r in zip(cases,vals)),loss)
        lat(ds,v,len(vals),len(ms),*[quant(a,p) for a in [ms,ns,rust,sums] for p in [.5,.95]])
        for c,r,t in zip(cases,vals,rust):
            a=c[2]
            raw(ds,a[1],v,a[2],r[7],r[6],r[4],t,r[8],r[5])
            if (r[6],r[7])!=(a[9],int(a[3])):changes(ds,v,a[2],a[9],r[6],a[3],r[7])
