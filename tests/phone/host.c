#define _GNU_SOURCE
#include <dlfcn.h>
#include <poll.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
struct cb{int fd;int(*f)(int,int,void*);void*d;}; extern struct cb cbs[]; extern int ncb,qn,W,H,STRIDE,DENS,painted;
typedef struct{int action;float x,y;int key;}ev; int handled; extern char apk_files[]; extern int sdk,answer; extern void*the_vm,*the_window; void java_report(); void java_tell(int,long,void*); void java_picked(int,const char*); void java_stage(const char*); void*java_env(); void java_types(int,const char*); void java_news(int); void java_looked(int); void java_asks(int,const char*); void java_plugs(int); void java_radio(int); void java_sees(const char*); void java_wakes(void*,const char*); void java_snapped(); extern ev q[]; extern int (*qf)(int,int,void*); void shot(const char*);
typedef struct{void*cb[16];}calls;
typedef struct{calls*c;void*vm,*env,*clazz;const char*in,*ex;int32_t sdk;void*inst,*assets;const char*obb;}act;
static calls c; static act a; static int32_t rect[4];
// callbacks must keep the registers that C expects to be kept
#define CHECKED(call) {register long r19 __asm__("x19")=0x1919,r20 __asm__("x20")=0x2020,r23 __asm__("x23")=0x2323,r28 __asm__("x28")=0x2828;__asm__ volatile("":"+r"(r19),"+r"(r20),"+r"(r23),"+r"(r28));call;__asm__ volatile("":"+r"(r19),"+r"(r20),"+r"(r23),"+r"(r28));if(r19!=0x1919||r20!=0x2020||r23!=0x2323||r28!=0x2828){puts("REGISTER LOST");abort();}}
static void run(int ms){struct timespec t0,t;clock_gettime(CLOCK_MONOTONIC,&t0);for(;;){struct pollfd p[8];for(int i=0;i<ncb;i++)p[i]=(struct pollfd){cbs[i].fd,POLLIN,0};extern void(*beat_f)(long,void*);extern void*beat_d;static long next_;clock_gettime(CLOCK_MONOTONIC,&t);long at=t.tv_sec*1000000000L+t.tv_nsec;int most=ms;if(beat_f){if(next_<at-16666667L)next_=at;while(next_<=at)next_+=16666667;most=(next_-at)/1000000+1;if(most>ms)most=ms;}int n=poll(p,ncb,most);
 if(n<=0&&beat_f){void(*f)(long,void*)=beat_f;beat_f=0;clock_gettime(CLOCK_MONOTONIC,&t);long b=t.tv_sec*1000000000L+t.tv_nsec;CHECKED(f(b,beat_d));if(ms>1&&(t.tv_sec-t0.tv_sec)*1000+(t.tv_nsec-t0.tv_nsec)/1000000<ms)continue;return;}if(n<=0)return;clock_gettime(CLOCK_MONOTONIC,&t);if((t.tv_sec-t0.tv_sec)*1000+(t.tv_nsec-t0.tv_nsec)/1000000>ms*4+200)return;for(int i=0;i<ncb;i++)if(p[i].revents)CHECKED(if(cbs[i].f(cbs[i].fd,1,cbs[i].d)!=1)abort());clock_gettime(CLOCK_MONOTONIC,&t);if((t.tv_sec-t0.tv_sec)*1000+(t.tv_nsec-t0.tv_nsec)/1000000>20000){puts("(still busy)");return;}}}
static void touch(int act_,float x,float y){q[qn++]=(ev){act_,x,y,0};CHECKED(qf(0,1,0));}
static void space(int l,int t,int r,int b){rect[0]=l;rect[1]=t;rect[2]=r;rect[3]=b;CHECKED(((void(*)(act*,int32_t*))c.cb[13])(&a,rect));}
static void life(int k){CHECKED(((void(*)(act*))c.cb[k])(&a));}
int main(int n,char**v){
 setvbuf(stdout,0,_IONBF,0); int top,bottom; char dir[300]="/tmp/appXXXXXX";if(getenv("APPDIR"))strcpy(dir,getenv("APPDIR"));else mkdtemp(dir);
 void*h=dlopen(v[1],RTLD_NOW);if(!h){puts(dlerror());return 1;}
 void(*create)(act*,void*,size_t)=dlsym(h,"ANativeActivity_onCreate");
 for(int i=3;i<n;i++)if(sscanf(v[i],"android=%d",&sdk)==1||sscanf(v[i],"answer=%d",&answer)==1);else if(!strncmp(v[i],"size=",5)){sscanf(v[i],"size=%d,%d,%d",&W,&H,&DENS);STRIDE=W+8;}
 top=H/27,bottom=H-H/50;
 a.c=&c;a.in=dir;a.vm=the_vm;a.clazz=the_window;a.sdk=sdk;a.env=java_env();strcpy(apk_files,v[2]);a.assets=(void*)0x1234;
 void(*wake)(void*,void*,void*,void*)=dlsym(h,"Java_app_perigree_Face_wake");
 char*first=getenv("WOKEN");if(first){extern int woken;extern char woken_in[];woken=1;strcpy(woken_in,dir);if(!wake){puts("can't be woken");return 9;}CHECKED(java_wakes(wake,first));run(300);goto steps;}
 CHECKED(create(&a,0,0));if(!c.cb[11]){puts("nothing to show");((void(*)(act*))c.cb[5])(&a);return 9;}life(0);life(1);run(100);
 CHECKED(((void(*)(act*,void*))c.cb[11])(&a,(void*)0x9999));
 CHECKED(((void(*)(act*,void*))c.cb[7])(&a,(void*)0x7777));space(0,top,W,bottom);run(300);
 steps:for(int i=3;i<n;i++){char*s=v[i];float x,y,x2,y2;
  if(!strncmp(s,"size=",5)||!strncmp(s,"android=",8)||!strncmp(s,"answer=",7))continue;
  if(!strcmp(s,"swipeback")){extern int back_heard;if(back_heard){CHECKED(java_tell(15,0,0));}else puts("Android shows the home screen");run(60);continue;}
  if(!strcmp(s,"back")){q[qn++]=(ev){0,0,0,4};CHECKED(qf(0,1,0));q[qn++]=(ev){1,0,0,4};CHECKED(qf(0,1,0));printf("back %s\n",handled?"handled":"closes the app");run(60);continue;}
  if(!strcmp(s,"question")){life(3);run(50);life(1);run(60);continue;}
  if(!strncmp(s,"button=",7)){long w,x=0;sscanf(s,"button=%ld,%ld",&w,&x);CHECKED(java_tell(w,x,0));run(100);continue;}
  if(!strncmp(s,"keys=",5)){CHECKED(java_types(10,s+5));run(60);continue;}
  if(!strncmp(s,"word=",5)){CHECKED(java_types(11,s+5));run(60);continue;}
  if(!strcmp(s,"worddone")){CHECKED(java_types(12,s));run(60);continue;}
  if(!strncmp(s,"erase=",6)){CHECKED(java_types(13,s+6));run(60);continue;}
  if(!strncmp(s,"key=",4)){CHECKED(java_types(14,s+4));run(60);continue;}
  if(!strncmp(s,"plug=",5)){int k=atoi(s+5);q[qn++]=(ev){0,0,0,k};CHECKED(qf(0,1,0));q[qn++]=(ev){1,0,0,k};CHECKED(qf(0,1,0));run(60);continue;}
  if(!strncmp(s,"news=",5)){CHECKED(java_news(atoi(s+5)));run(100);continue;}
  if(!strncmp(s,"deleted=",8)){CHECKED(java_tell(29,atoi(s+8)?-1:0,0));run(100);continue;}
  if(!strncmp(s,"asks=",5)){CHECKED(java_asks(30,s+5));run(100);continue;}
  if(!strncmp(s,"widget=",7)){char t[99]="android.appwidget.action.APPWIDGET_UPDATE";if(atoi(s+7))sprintf(t,"app.perigree.PART|do=%d",atoi(s+7));CHECKED(java_asks(32,t));run(100);continue;}
  if(!strncmp(s,"wakes=",6)){CHECKED(java_wakes(wake,s+6));run(100);continue;}
  if(!strncmp(s,"page=",5)){CHECKED(java_asks(33,s+5));run(100);continue;}
  if(!strcmp(s,"pagegone")){CHECKED(java_tell(34,0,0));run(100);continue;}
  if(!strncmp(s,"connects=",9)){CHECKED(java_plugs(atoi(s+9)));run(100);continue;}
  if(!strncmp(s,"press=",6)){CHECKED(java_asks(31,s+6));run(100);continue;}
  if(!strncmp(s,"looked=",7)){CHECKED(java_looked(atoi(s+7)));run(100);continue;}
  if(!strncmp(s,"radio=",6)){CHECKED(java_radio(atoi(s+6)));run(100);continue;}
  if(!strncmp(s,"sees=",5)){CHECKED(java_sees(s+5));run(150);continue;}
  if(!strcmp(s,"snapped")){CHECKED(java_snapped());run(100);continue;}
  if(!strcmp(s,"watched")){CHECKED(java_tell(26,0,0));run(100);continue;}
  if(!strncmp(s,"room=",5)){space(0,H/27,W,atoi(s+5));run(100);continue;}
  if(!strncmp(s,"stage=",6)){CHECKED(java_stage(s+6));run(30);continue;}
  if(!strncmp(s,"picked=",7)){int w;char p[500]="";sscanf(s,"picked=%d,%499s",&w,p);CHECKED(java_picked(w,*p?p:0));run(150);continue;}
  if(!strcmp(s,"away")){life(3);CHECKED(((void(*)(act*,void*))c.cb[10])(&a,(void*)0x7777));life(4);run(100);continue;}
  if(!strcmp(s,"return")){life(0);life(1);CHECKED(((void(*)(act*,void*))c.cb[7])(&a,(void*)0x7777));run(100);continue;}
  if(!strcmp(s,"swiped")||!strcmp(s,"remade")){extern int finishing;finishing=*s=='s';life(3);CHECKED(((void(*)(act*,void*))c.cb[10])(&a,(void*)0x7777));life(4);
   CHECKED(((void(*)(act*,void*))c.cb[12])(&a,(void*)0x9999));life(5);static int left;puts("lives on");left++;run(100);if(*s=='r')goto again;continue;}
  if(!strcmp(s,"opened")){again:;static act b;extern int finishing,woken;finishing=0;woken=0;b=a;memset(&a,0x55,sizeof a);memset(&c,0,sizeof c);a=b;a.clazz=the_window;
   CHECKED(create(&a,0,0));life(0);life(1);CHECKED(((void(*)(act*,void*))c.cb[11])(&a,(void*)0x9999));CHECKED(((void(*)(act*,void*))c.cb[7])(&a,(void*)0x7777));space(0,top,W,bottom);run(300);continue;}
  if(!strcmp(s,"gap")){extern long paint_gap;printf("longest without a new picture: %ld ms\n",paint_gap);paint_gap=0;continue;}
  if(!strncmp(s,"shot=",5))shot(s+5);
  else if(sscanf(s,"tap=%f,%f",&x,&y)==2){touch(0,x,y);touch(1,x,y);run(60);}
  else if(sscanf(s,"down=%f,%f",&x,&y)==2){touch(0,x,y);}
  else if(sscanf(s,"slide=%f,%f,%f",&x,&y,&x2)==3){touch(0,x,y);for(int k=1;k<=8;k++){touch(2,x+(x2-x)*k/8,y);run(12);}touch(1,x2,y);run(60);}
  else if(sscanf(s,"drag=%f,%f,%f",&x,&y,&y2)==3){touch(0,x,y);for(int k=1;k<=8;k++)touch(2,x,y+(y2-y)*k/8);touch(1,x,y2);run(60);}
  else if(sscanf(s,"wait=%f",&x)==1)run(x);
  else if(!strcmp(s,"turn")){int t=W;W=H;H=t;STRIDE=W+8;CHECKED(((void(*)(act*,void*))c.cb[8])(&a,(void*)0x7777));space(60,40,W-60,H-20);run(100);}
  else if(!strcmp(s,"hide")){CHECKED(((void(*)(act*,void*))c.cb[10])(&a,(void*)0x7777));run(100);}
  else if(!strcmp(s,"showagain")){CHECKED(((void(*)(act*,void*))c.cb[7])(&a,(void*)0x7777));run(100);}
  else if(!strncmp(s,"type=",5)){ // find keys by the same layout as the app
   int kh=DENS*48/160,lim=(rect[3]-rect[1])/9;if(lim<kh)kh=lim;int cw=DENS*24/420,kt=rect[3]-kh*5-cw/2+cw/4;const char*rows[]={"1234567890","qwertyuiop","asdfghjkl"," zxcvbnm<","#, .\n"};double u=(rect[2]-rect[0])/20.0;
   for(char*p=s+5;*p;p++){char ch=*p=='|'?'\n':*p;for(int r=0;r<5;r++){const char*f=strchr(rows[r],ch);if(!f||(ch==' '&&r!=4))continue;int k=f-rows[r];double hx=r<2?k*2+1:r==2?k*2+2:r==3?(k==8?18.5:k*2+2):(double[]){1.5,4,9,15,18}[k];float X=rect[0]+hx*u,Y=kt+kh*(r+.5);touch(0,X,Y);touch(1,X,Y);run(15);break;}}}
  else printf("? %s\n",s);}
 {extern int asked_player;extern long told_n,told_most;printf("painted %d times, asked the player %d times, longest picture %ld ms\n",painted,asked_player,told_most/1000000);}java_report();
 char ls[400];sprintf(ls,"ls -la %s | tail -n +4",dir);fflush(stdout);system(ls);
 fflush(stdout);{extern int finishing,woken;finishing=1;if(woken)return 0;}((void(*)(act*))c.cb[5])(&a);puts("still there, which is only right while music plays");return 0;}
