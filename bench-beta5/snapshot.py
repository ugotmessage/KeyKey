import json,sys,subprocess,tempfile
def run(s,keys=[],pick=None):
 a=[dict(type='character',text=c.lower(),modifiers=dict(shift=c.isupper())) if c!=' ' else dict(type='key',key='space') for c in s]+[dict(type='key',key=k) for k in keys]
 if pick!=None:a.extend([dict(type='select',index=pick),dict(type='key',key='return')])
 return [json.loads(x) for x in subprocess.check_output([sys.argv[1],sys.argv[2],json.dumps(dict(method='smart',user_database=t.name+'/u.db',learning=dict(bigrams=True,candidate_overrides=True)))],input=''.join(json.dumps(x)+'\n' for x in a),text=True).splitlines()]
t=tempfile.TemporaryDirectory()
print(json.dumps(run('vu04tj ',['home','down'])[-1]))
