"""Rebuild the sparse adjacent-word PMI table without reading evaluation data."""
import collections,math,re,sqlite3
from pathlib import Path
root=Path(__file__).resolve().parents[1]
db=sqlite3.connect((root/'Source/Distributions/Takao/CookedDatabase/KeyKey.db').as_uri()+'?mode=ro',uri=True)
groups=collections.defaultdict(set)
for q,w in db.execute('select qstring,current from unigrams where length(current)=2'):
    groups[q].add(w)
words=set().union(*groups.values())
amb=set().union(*(g for g in groups.values() if len(g)>1))
counts=collections.Counter()
pairs=collections.Counter()
def observe(s,n=1):
    for i in range(len(s)-1):
        a,b=s[i:i+2],s[i+2:i+4]
        if a in words:
            counts[a]+=n
            if b in words and (a in amb or b in amb):
                pairs[a,b]+=n
data=root/'DataSource'
for line in (data/'AISyntheticBigram/article-corpus-2300-exact-dedup.txt').open():
    if not line.startswith('#'):
        for s in re.findall('[一-鿿]+',line): observe(s)
for line in (data/'McBopomofo/phrase.occ').open():
    fields=line.split()
    if len(fields)==2 and len(fields[0])>=4: observe(fields[0],2)
total=sum(counts.values())
with (root/'Source/Guanyinma/src/context-pmi.tsv').open('w') as f:
    for (a,b),n in sorted(pairs.items()):
        pmi=math.log2(n*total/(counts[a]*counts[b]))
        if pmi>=3:
            print(a,b,round(pmi*n/(n+3),3),sep='\t',file=f)
