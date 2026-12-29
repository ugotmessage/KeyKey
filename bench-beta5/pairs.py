from pathlib import Path
import random
rows=[x.split('\t') for x in Path('sets/left0.tsv').read_text().splitlines()]
r=random.Random(7253)
order=list('AB'*8)
r.shuffle(order)
for i,(_,sentence,at,target,q) in enumerate(rows[16:]):
    other=rows[i^1][3]
    assert rows[i][3]==target and rows[i][4][-4:]==rows[i^1][4][-4:]
    pair=[sentence,sentence.replace(target,other)]
    if order[i]=='B':pair.reverse()
    print('A '+pair[0]+' B '+pair[1])
Path('answers.txt').write_text(''.join(order)+'\n')
