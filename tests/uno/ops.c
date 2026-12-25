// Calls single pieces of machine code with random values, and compares with this computer.
#include <simavr/sim_avr.h>
#include <simavr/sim_hex.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
static avr_t*a; static uint64_t rs=88172645463325252ull;
static uint64_t rnd(){rs^=rs<<13;rs^=rs>>7;rs^=rs<<17;return rs;}
static int at(char*map,char*n){FILE*f=fopen(map,"r");char s[200];unsigned p;while(fscanf(f,"%x %199[^\n]",&p,s)==2)if(!strcmp(s,n)){fclose(f);return p;}fclose(f);return -1;}
static uint64_t cyc;
static void call(int pc){ int sp=0x8f0; a->data[sp]=0x7F; a->data[sp-1]=0x3F; /* returns to word 0x3F7F */ 
  a->data[sp]=0x7F&0xff; a->data[sp-1]=0x3F; sp-=2; a->data[0x5d]=sp&255;a->data[0x5e]=sp>>8; a->data[2]=0; a->pc=pc; a->sreg[7]=0; a->state=cpu_Running; uint64_t c=a->cycle;
  while(a->pc!=0x3F7F*2){avr_run(a); if(a->cycle-c>4000000){printf("no end\n");exit(1);} } cyc+=a->cycle-c; }
static uint64_t get(int r){uint64_t v;memcpy(&v,a->data+r,8);return v;}
static void put(int r,uint64_t v){memcpy(a->data+r,&v,8);}
static double pick(){int k=rnd()%10;double d;uint64_t b;
  switch(k){case 0:b=rnd();memcpy(&d,&b,8);return isnan(d)?1.5:d;case 1:return (double)(int64_t)(rnd()%2001)-1000;case 2:return ((int64_t)(rnd()%2000001)-1000000)/1000.0;case 3:return 0.0;case 4:b=(rnd()&0x800fffffffffffffull)|(uint64_t)(1023+rnd()%4)<<52;memcpy(&d,&b,8);return d;
  case 5:b=(rnd()&0x800fffffffffffffull)|(uint64_t)(rnd()%3)<<52;memcpy(&d,&b,8);return d; case 6: b=(rnd()&0x8000000000000000ull)|(uint64_t)(1000+rnd()%60)<<52|(rnd()%8)<<49;memcpy(&d,&b,8);return d; case 7: b=(rnd()&0x800fffffffffffffull)|(uint64_t)(2040+rnd()%7)<<52;memcpy(&d,&b,8);return d;
  default:b=(rnd()&0x800fffffffffffffull)|(uint64_t)(980+rnd()%90)<<52;memcpy(&d,&b,8);return d;}}
static int64_t pickw(){int k=rnd()%6;int64_t v=rnd();if(k==0)return v;if(k==1)return v%1000;if(k==2)return v>>(rnd()%63);if(k==3)return INT64_MIN+(rnd()%3);if(k==4)return (int64_t)(rnd()%5)-2;return v>>32;}
int main(int n,char**v){ a=avr_make_mcu_by_name("atmega328p");avr_init(a);a->frequency=16000000;uint32_t z,s;uint8_t*b=read_ihex_file(v[1],&z,&s);memcpy(a->flash,b,z);a->codeend=a->flashend;
  char*names[]={"radd","rsub","rmul","rdiv","rmod","rcmp","fromwhole","towhole","mulc8","mul8","div8","fits","zerob"}; int N=atoi(v[3]);
  for(int k=0;k<13;k++){ char q[50];sprintf(q,"@%s",names[k]); int p=at(v[2],q); if(p<0){printf("%s isn't there\n",names[k]);continue;} int bad=0; cyc=0;
    for(int i=0;i<N;i++){ double x=pick(),y=pick(); uint64_t X,Y,W; double w; if(rnd()%20==0)y=x; if(rnd()%20==0)y=-x; int64_t c=pickw(),d=pickw(); __int128 big;
      if(k==4&&(fabs(x)>1e30||fabs(y)<1e-10))x=fmod(x,1e6),y=y==0?3:fabs(y)<1e-10?0.37:y; if((k==3||k==4)&&y==0)y=7; if(k==4&&(isinf(x)||isnan(x)))x=5; if(k==7&&!(fabs(x)<9.2e18))x=1.5;
      if(k==8||k==9||k==10){X=c;Y=d;if(k==10&&d==0)Y=d=3;} else if(k==6)X=c; else memcpy(&X,&x,8); if(k<8||k>10)memcpy(&Y,&y,8);
      put(18,X);put(10,Y);call(p);uint64_t g=get(18);int bad1;
      switch(k){case 0:w=x+y;break;case 1:w=x-y;break;case 2:w=x*y;break;case 3:w=x/y;break;case 4:w=fmod(x,y);break;case 6:w=(double)c;break;}
      if(k<5||k==6){memcpy(&W,&w,8);bad1=g!=W;} else if(k==5){W=x<y?255:x==y?0:1;g=a->data[26];bad1=g!=W;} else if(k==7){W=(int64_t)x;bad1=g!=W;}
      else if(k==8){big=(__int128)c*d;int o=big!=(int64_t)big;W=c*(uint64_t)d;bad1=o!=a->sreg[0]||!o&&g!=W;} else if(k==9){W=c*(uint64_t)d;bad1=g!=W;}
      else if(k==10){int o=c==INT64_MIN&&d==-1;W=o?0:c/d;uint64_t r=o?0:c%d,gr=0;int m[]={26,27,30,31,4,5,6,7};for(int j=0;j<8;j++)gr|=(uint64_t)a->data[m[j]]<<8*j;bad1=o!=a->sreg[0]||!o&&(g!=W||gr!=r);}
      else if(k==11){W=!(x>=-9223372036854775808.0&&x<9223372036854775808.0);g=a->sreg[0];bad1=g!=W;} else {W=y==0;g=a->sreg[1];bad1=g!=W;}
      if(bad1&&bad++<3)printf("%s %.17g %.17g (%lld %lld): got %016llx, want %016llx\n",names[k],x,y,(long long)c,(long long)d,(unsigned long long)g,(unsigned long long)W);
      if(a->data[2])printf("r2!\n"),exit(1);
    } printf("%s: %d wrong of %d, %.0f microseconds each\n",names[k],bad,N,cyc/16.0/N); } }
