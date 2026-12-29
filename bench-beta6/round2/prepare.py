from pathlib import Path
import sys,subprocess,os
root=Path(sys.argv[1]).resolve()
t=root/'source'
t.mkdir(exist_ok=True)
subprocess.run(['git','archive','668bc71','Source/Guanyinma','Source/Shared','Source/Distributions/Takao/CookedDatabase'],cwd='../..',stdout=(root/'src.tar').open('wb'),check=True)
subprocess.run(['tar','xf',str(root/'src.tar'),'-C',str(t)],check=True)
g=t/'Source/Guanyinma'
s=(g/'tests/learning_session.rs').read_text().replace('mod context;','')
probe=Path('../../bench-beta5/probe.rs').read_text()
probe=probe.replace('let rank = choices', '''for k in [3,5,8] {
 let now=Instant::now();
 let r=s.nbest(k);
 let ns=now.elapsed().as_nanos();
 println!("BEAM{}\\t{}\\t{}",k,ns,serde_json::to_string(&r).unwrap());
}
println!("LIST\\t{}",serde_json::to_string(&choices).unwrap());
let rank = choices''')
(g/'tests/replay.rs').write_text(s+probe)
subprocess.run(['cargo','+1.99.1','test','--locked','--offline','--release','--test','replay','--no-run'],cwd=g,check=True)
exe,=(g/'target/release/deps').glob('replay-????????????????')
sets=Path('../../bench-beta5/sets')
def run(name,file,n):
 env=dict(os.environ,MODE=str(n),DATA=str(file.resolve()))
 env.pop('GUANYINMA_TEST_MODEL_PATH',None)
 with (root/name).open('w') as f:subprocess.run([exe,'--exact','isolated_probe','--nocapture'],env=env,stdout=f,check=True)
 print(name,flush=True)
run('validation',Path('validation.tsv'),0)
run('hold100',Path('../hold100.tsv'),0)
for name,stem,n in [('hold24','hold',0),('data','data',0),('learn','data',1),('left0','left0',1),('left1','left1',1)]:
 run(name,sets/(stem+'.tsv'),n)
for n in range(4):
 run('personal'+str(n),sets/'personal.tsv',n)
 for i,l in enumerate((sets/'data.tsv').read_text().splitlines()[:16]):
  f=root/'one.tsv'
  f.write_text(l+'\n'+l.replace('train','same',1)+'\n'+(sets/'data.tsv').read_text().splitlines()[i^1].replace('train','opposite',1)+'\n')
  run(f'single{n}-{i}',f,n)
