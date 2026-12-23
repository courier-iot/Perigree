// A pretend decoder. It writes the frames it gets to a file, in the form they had in the stream,
// so that they can be compared, and gives numbers that are as long as the real sound, to see that all of it is played.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define DIE(...) {printf("DECODER: " __VA_ARGS__);puts("");fflush(stdout);abort();}
typedef struct{int rate,sides,csdn;char mime[40];uint8_t csd[9];}fmt;
typedef struct{int state,rate,sides,mp3,samples,waiting,told,held,all;uint8_t csd[2],in[8192];int16_t out[9000];FILE*f;}codec;
fmt*AMediaFormat_new(){return calloc(1,sizeof(fmt));}
int AMediaFormat_delete(fmt*f){free(f);return 0;}
void AMediaFormat_setInt32(fmt*f,const char*k,int v){if(!strcmp(k,"sample-rate"))f->rate=v;else if(!strcmp(k,"channel-count"))f->sides=v;else DIE("%s",k);}
void AMediaFormat_setString(fmt*f,const char*k,const char*v){if(strcmp(k,"mime"))DIE("%s",k);strcpy(f->mime,v);}
void AMediaFormat_setBuffer(fmt*f,const char*k,void*p,size_t n){if(strcmp(k,"csd-0")||n!=2)DIE("%s",k);memcpy(f->csd,p,n);f->csdn=n;}
_Bool AMediaFormat_getInt32(fmt*f,const char*k,int*v){*v=!strcmp(k,"sample-rate")?f->rate:!strcmp(k,"channel-count")?f->sides:-1;return *v>=0;}
static int count;
codec*AMediaCodec_createDecoderByType(const char*m){codec*c=calloc(1,sizeof*c);c->mp3=!strcmp(m,"audio/mpeg");if(!c->mp3&&strcmp(m,"audio/mp4a-latm"))DIE("%s",m);count++;return c;}
int AMediaCodec_configure(codec*c,fmt*f,void*w,void*k,unsigned fl){if(w||k||fl||c->state)DIE("configure");static const int R[]={96000,88200,64000,48000,44100,32000,24000,22050,16000,12000,11025,8000,7350};
 if(!c->mp3){if(f->csdn!=2)DIE("no csd");int r=(f->csd[0]&7)<<1|f->csd[1]>>7,s=f->csd[1]>>3&15,p=f->csd[0]>>3;if(p!=2||r>12||R[r]!=f->rate||s!=f->sides)DIE("csd %d %d %d for %d %d",p,r,s,f->rate,f->sides);memcpy(c->csd,f->csd,2);}
 c->rate=f->rate;c->sides=f->sides;c->samples=c->mp3?(f->rate<32000?576:1152):1024;if(!c->mp3&&f->rate<=24000){c->rate*=2;c->samples*=2;c->sides=2;} // like HE-AAC
 printf("decoder: %s %d %d\n",f->mime,f->rate,f->sides);c->f=fopen(c->mp3?"/tmp/tuned.mp3":"/tmp/tuned.aac",count>1?"ab":"wb");c->state=1;return 0;}
int AMediaCodec_start(codec*c){if(c->state!=1)DIE("start");c->state=2;return 0;}
long AMediaCodec_dequeueInputBuffer(codec*c,int64_t t){if(c->state!=2)DIE("in");return c->waiting>3?-1:0;}
void*AMediaCodec_getInputBuffer(codec*c,size_t i,size_t*n){if(i)DIE("index");*n=8192;c->held=1;return c->in;}
int AMediaCodec_queueInputBuffer(codec*c,size_t i,long off,size_t n,uint64_t t,unsigned fl){if(i||off||!c->held||n>8192)DIE("queue");c->held=0;
 if(!c->mp3){int r=(c->csd[0]&7)<<1|c->csd[1]>>7,s=c->csd[1]>>3&15,l=n+7;uint8_t h[7]={255,0xf1,1<<6|r<<2|s>>2,(s&3)<<6|l>>11,l>>3,(l&7)<<5|31,0xfc};fwrite(h,1,7,c->f);}
 fwrite(c->in,1,n,c->f);fflush(c->f);c->waiting++;c->all++;return 0;}
long AMediaCodec_dequeueOutputBuffer(codec*c,int32_t*info,int64_t t){if(c->state!=2)DIE("out");if(c->waiting<2)return -1;if(!c->told){c->told=1;return -2;}if(c->told==1){c->told=2;return -3;}info[0]=64;info[1]=c->samples*c->sides*2;info[2]=info[3]=info[4]=0;return 0;}
void*AMediaCodec_getOutputBuffer(codec*c,size_t i,size_t*n){static uint16_t k;for(int j=0;j<c->samples*c->sides;j++)c->out[32+j]=k++;*n=64+c->samples*c->sides*2;return c->out;}
int AMediaCodec_releaseOutputBuffer(codec*c,size_t i,_Bool show){c->waiting--;return 0;}
fmt*AMediaCodec_getOutputFormat(codec*c){fmt*f=AMediaFormat_new();f->rate=c->rate;f->sides=c->sides;return f;}
int AMediaCodec_delete(codec*c){printf("decoder gone after %d frames\n",c->all);fclose(c->f);free(c);return 0;}
