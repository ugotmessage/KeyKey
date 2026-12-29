from pathlib import Path
import sys, subprocess, os
root=Path(sys.argv[1]).resolve()
out=root/'out'
out.mkdir(exist_ok=True)
engines=['7253c18','beta5']
def pair(name,file,n,reverse=False):
    for rev in engines[::-1] if reverse else engines:
        exe,=(root/rev/'Source/Guanyinma/target/release/deps').glob('abprobe-????????????????')
        dest=out/f'{name}.{rev}'
        env=dict(os.environ, MODE=str(n),DATA=str(file.resolve()))
        env.pop('GUANYINMA_TEST_MODEL_PATH',None)
        with dest.open('w') as log:
            subprocess.run([exe,'--exact','isolated_probe','--nocapture'],env=env,stdout=log,check=True)
        assert 'test result: ok. 1 passed' in dest.read_text()
    print(name,flush=True)
sets=Path('sets')
for name in ['new','hold','data','fresh']:
    for n in range(1 if name in ('new','hold') else 4):
        pair(name+str(n),sets/(name+'.tsv'),n,n%2)
for i in range(4):
    pair('time'+str(i),sets/'data.tsv',1,i%2)
for file in sorted(sets.glob('*[0-5].tsv')):
    pair('order-'+file.stem,file,1,int(file.stem[-1])%2)
for n in range(4):
    pair('personal'+str(n),sets/'personal.tsv',n,n%2)
training=(sets/'data.tsv').read_text().splitlines()[:16]
for n in range(4):
    for i,line in enumerate(training):
        fixture=root/'single.tsv'
        fixture.write_text(line+'\n'+line.replace('train','same',1)+'\n'+training[i^1].replace('train','opposite',1)+'\n')
        pair(f'single{n}-{i}',fixture,n,(n+i)%2)
