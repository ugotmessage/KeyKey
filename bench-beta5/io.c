#include "guanyinma.h"
#include <stdio.h>
#include <string.h>
#include <assert.h>
int main(int argc,char**argv){
 GuanyinmaSession *s=0; unsigned char b[65536];
 assert(!guanyinma_session_open((void*)argv[1],strlen(argv[1]),(void*)argv[2],strlen(argv[2]),&s));
 char line[8192];while(fgets(line,sizeof line,stdin)){GuanyinmaResult*r=0; size_t n=0;strcpy((char*)b,line);
 assert(!guanyinma_session_apply(s,b,strlen((char*)b),&r));
 assert(!guanyinma_result_json(r,b,sizeof b,&n));b[n]=0;puts((char*)b);guanyinma_result_close(&r);
 }guanyinma_session_close(&s);
}
