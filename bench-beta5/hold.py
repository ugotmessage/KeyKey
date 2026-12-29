from typing_cost import query_for_reading, Lexicon,DEFAULT_DB
lex=Lexicon(DEFAULT_DB)
def query(s):
    return ''.join('~'+c if c.isascii() else ''.join(i['query'] for i in lex.segment(c)) for c in s)
for l in open('hold.txt'):
    group,a,t,b=l.split()
    a=a.strip('-')
    q=query(a)+''.join(i['query'] for i in lex.segment(t))+query(b)
    fixes={'會':'ㄏㄨㄟˋ','估':'ㄍㄨ','率':'ㄌㄩˋ','要':'ㄧㄠˋ','聞':'ㄨㄣˊ','嗎':'ㄇㄚ˙','息':'ㄒㄧ','薄':'ㄅㄛˊ'}
    if '很長' in b: fixes['長']='ㄔㄤˊ'
    q=''.join(query_for_reading(fixes[c]) if c in fixes else q[2*j:2*j+2] for j,c in enumerate(a+t+b))
    assert len(q)==2*len(a+t+b)
    print(group,a+t+b,len(a),t,q,sep='\t')
