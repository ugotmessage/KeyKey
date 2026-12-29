import csv,math,collections
def q(a,f):return round(sorted(a)[math.ceil(len(a)*f)-1],4) if a else '-'
groups=collections.defaultdict(list)
import sys
prefix=sys.argv[1] if len(sys.argv)>1 else 'live'
with open(prefix+'.tsv') as file:
    next(file)
    for r in csv.reader(file,delimiter='\t'):
        groups[r[0]].append(r)
assert list(map(len,groups.values()))==[32,100,24,257]
with open(prefix+'-summary.tsv','w') as out:
    print('set n first0 first top3 full0 full wins losses calls timeout input50 input95 total50 total95 model50 model95 cache50 cache95 rssMax'.replace(' ','\t'),file=out)
    for name,rows in [*groups.items(),('all',sum(groups.values(),[]))]:
        counts=[sum(x[4]=='1' for x in rows),sum(x[5]=='1' for x in rows),sum(0<int(x[5])<=3 for x in rows),sum(x[1]==x[2] for x in rows),sum(x[1]==x[3] for x in rows),sum(x[1]==x[3]!=x[2] for x in rows),sum(x[1]==x[2]!=x[3] for x in rows),sum(float(x[8])>0 for x in rows),sum(x[10]=='timeout' for x in rows)]
        metrics=[q([float(x[i]) for x in rows if float(x[i])>0],f) for i in range(6,10) for f in [.5,.95]]
        print(name,len(rows),*counts,*metrics,max(float(x[-1]) for x in rows),sep='\t',file=out)
