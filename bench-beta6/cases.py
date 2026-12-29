from pathlib import Path
import os,sys,subprocess
root=Path(sys.argv[1]).resolve()
sets=Path('../bench-beta5/sets')
for v in sys.argv[2:]:
    exe,=(root/v/'Source/Guanyinma/target/release/deps').glob('abprobe-????????????????')
    def run(name,f,n):
        env=dict(os.environ,MODE=str(n),DATA=str(f.resolve()))
        env.pop('GUANYINMA_TEST_MODEL_PATH',None)
        log=subprocess.check_output([exe,'--exact','isolated_probe','--nocapture'],env=env,text=True)
        assert 'test result: ok. 1 passed' in log
        (root/(name+'.'+v)).write_text(log)
        print(name,v,flush=True)
    run('hold100',Path('hold100.tsv'),0)
    for name,stem,n in [('hold24','hold',0),('data','data',0),('learn','data',1),('left0','left0',1),('left1','left1',1),('personal','personal',2)]:
        run(name,sets/(stem+'.tsv'),n)
    for i,l in enumerate((sets/'data.tsv').read_text().splitlines()[:16]):
        f=root/'same.tsv'
        f.write_text(l+'\n'+l.replace('train','same',1)+'\n')
        run('same'+str(i),f,1)
