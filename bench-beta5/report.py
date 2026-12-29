from pathlib import Path
import sys, math
root=Path(sys.argv[1])/'out'
rev=['7253c18','beta5']
def read(name,v):
    text=(root/(name+'.'+v)).read_text()
    assert 'test result: ok. 1 passed' in text,name
    return [l.split('\t') for l in text.splitlines() if l.startswith('ROW\t')]
def counts(rows):
    return [sum(r[3]=='1' for r in rows),sum(r[3] in ['1','2','3'] for r in rows),sum(r[4]=='true' for r in rows),sum(r[5]=='true' for r in rows)]
def stats(label,a,b):
    assert [x[1:3] for x in a]==[x[1:3] for x in b] and a
    print(label,len(a),*counts(a),*counts(b),sep='\t')
    for x,y in zip(a,b):
        if x[3:6]+x[9:]!=y[3:6]+y[9:]:
            print(label,x[2],x[3],y[3],x[9],y[9],x[10],y[10],sep='\t',file=diff)
def series(name,split=False):
    a,b=[read(name,v) for v in rev]
    if name!='new0': stats(name,a,b)
    if split:
        for g in sorted(set(x[1] for x in a)):
            stats(name+'/'+g,*[[x for x in rows if x[1]==g] for rows in [a,b]])
    if name=='new0': stats('new36',*[[x for x in rows if x[1]!='tuned'] for rows in [a,b]])
diff=open('changes.tsv','w')
print('set n B4first B4top3 B4target B4sentence B5first B5top3 B5target B5sentence'.replace(' ','\t'))
for n in range(4):
    series('data'+str(n),True)
    series('fresh'+str(n))
    series('personal'+str(n),True)
    for group in ('same','opposite'):
        stats(group+str(n),*[[r for i in range(16) for r in read(f'single{n}-{i}',v) if r[1]==group] for v in rev])
series('new0',True)
series('hold0',True)
for f in sorted(Path('sets').glob('*[0-5].tsv')):
    series('order-'+f.stem)
with open('latency.tsv','w') as log:
    for v in rev:
        pool=[]
        for n in range(5):
            rows=read('time'+str(n),v) if n<4 else pool
            if n<4: pool+=rows
            values=sorted(int(x[7])/1e6 for x in rows)
            print(v,n,len(rows),values[math.ceil(.5*len(rows))-1],values[math.ceil(.95*len(rows))-1],sep='\t',file=log)
with open('transfer.tsv','w') as log:
    for v in rev:
        for dataset in ['data','fresh']:
            for x,y in zip(read(dataset+'0',v),read(dataset+'1',v)):
                assert x[2]==y[2]
                if x[3:6]!=y[3:6] or x[9:]!=y[9:]:
                    print(v,dataset,x[2],x[3],y[3],x[9],y[9],x[10],y[10],sep='\t',file=log)
with open('order.tsv','w') as log:
    for v in rev:
        for prefix,k in [('',6),('collision',2),('left',2),('right',2),('cross',6),('mirror',2),('repeat',2),('sameleft',2)]:
            runs=[read('order-'+prefix+str(i),v) for i in range(k)]
            assert all([r[2] for r in run]==[r[2] for r in runs[0]] for run in runs)
            print(v,prefix or 'data',k,len(runs[0]),*[sum(len(set(x[col] for x in row))>1 for row in zip(*runs)) for col in (10,9)],sep='\t',file=log)
