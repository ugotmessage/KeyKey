"""Run after run.py. Rebuild only the scratch archive and restore it at exit."""
from pathlib import Path
import sys,os,subprocess
root=Path(sys.argv[1]).resolve()
g=root/'beta5/Source/Guanyinma'
w=g/'src/walker.rs'
source=w.read_text()
baseline=(root/'7253c18/Source/Guanyinma/src/walker.rs').read_text()
def build(s):
    w.write_text(s)
    subprocess.run(['cargo','+1.99.1','test','--manifest-path',str(g/'Cargo.toml'),'--locked','--offline','--release','--test','abprobe','--no-run'],check=True)
def metrics(text):
    rows=[l.split('\t') for l in text.splitlines() if l.startswith('ROW\t') and not l.startswith('ROW\ttuned\t')]
    return [len(rows),sum(x[3]=='1' for x in rows),sum(x[3] in ['1','2','3'] for x in rows),sum(x[4]=='true' for x in rows),sum(x[5]=='true' for x in rows)]
def block(s):
    return s[s.index('        // Align the list'):s.index('    pub fn select(',s.index('        // Align the list'))]
try:
    for name,s in [('alignment',source.replace('if let Some(choice) = self.follower(node)', 'if let Some(choice) = None::<String>')),('followers',source.replace(block(source),block(baseline)))]:
        assert s!=source
        build(s)
        exe,=(g/'target/release/deps').glob('abprobe-????????????????')
        for f,n in [('data',1),('left0',1),('fresh',1),('new',0),('hold',0)]:
            env=dict(os.environ,MODE=str(n),DATA=str(Path('sets',f+'.tsv').resolve()))
            env.pop('GUANYINMA_TEST_MODEL_PATH',None)
            text=subprocess.check_output([exe,'--exact','isolated_probe','--nocapture'],env=env,text=True)
            print(name,f,*metrics(text),sep='\t',flush=True)
finally:
    build(source)
