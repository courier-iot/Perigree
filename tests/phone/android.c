// A pretend libandroid.so: enough of Android's native functions to run the app.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
int W=1080,H=2400,STRIDE=1088,DENS=420; uint32_t*px; int locked,painted,smash;
struct cb{int fd;int(*f)(int,int,void*);void*d;}; struct cb cbs[8]; int ncb;
typedef struct{int action;float x,y;int key;}ev; ev q[64]; int qn,qi; int (*qf)(int,int,void*);
// overwrite every register a real function may use, to catch code that relies on them
#define SMASH() __asm__ volatile("mov x1,#-1\nmov x2,#-1\nmov x3,#-1\nmov x4,#-1\nmov x5,#-1\nmov x6,#-1\nmov x7,#-1\nmov x8,#-1\nmov x9,#-1\nmov x10,#-1\nmov x11,#-1\nmov x12,#-1\nmov x13,#-1\nmov x14,#-1\nmov x15,#-1\nmov x16,#-1\nmov x17,#-1\n":::"x1","x2","x3","x4","x5","x6","x7","x8","x9","x10","x11","x12","x13","x14","x15","x16","x17")
#define R(v) {long r_=(long)(v);SMASH();return r_;}
extern int handled;
#define HI(v) (0xdead00000000L|(uint32_t)(v)) // 4-byte results have junk above
long AConfiguration_new(){R(malloc(64))}
void AConfiguration_delete(void*p){free(p);SMASH();}
void AConfiguration_fromAssetManager(void*c,void*a){if(a!=(void*)0x1234){puts("bad assets");abort();}SMASH();}
long AConfiguration_getDensity(void*c){R(HI(DENS))}
long ALooper_forThread(){R(0x5555)}
long ALooper_addFd(void*l,int fd,int id,int e,void*f,void*d){if(l!=(void*)0x5555||id!=-2||e!=1){puts("bad looper");abort();}cbs[ncb++]=(struct cb){fd,f,d};R(HI(1))}
long ANativeWindow_setBuffersGeometry(void*w,int a,int b,int f){if(w!=(void*)0x7777||f!=1)abort();R(HI(0))}
typedef struct{int32_t w,h,s,f;void*bits;uint32_t r[6];}buf;
long ANativeWindow_lock(void*w,buf*b,void*r){if(w!=(void*)0x7777||locked||r)abort();locked=1;px=realloc(px,(size_t)STRIDE*(H+2)*4);memset(px,0x5A,(size_t)STRIDE*(H+2)*4);b->w=W;b->h=H;b->s=STRIDE;b->f=1;b->bits=px+STRIDE;R(HI(0))}
long ANativeWindow_unlockAndPost(void*w){if(!locked)abort();locked=0;painted++;
 for(int i=0;i<STRIDE;i++)if(px[i]!=0x5A5A5A5A||px[STRIDE*(H+1)+i]!=0x5A5A5A5A){puts("DREW OUTSIDE");abort();}
 for(int y=1;y<=H;y++)for(int x=0;x<STRIDE;x++){uint32_t v=px[y*STRIDE+x];if(x<W?(v>>24)!=255:v!=0x5A5A5A5A){printf("BAD DOT %d %d %08x\n",x,y-1,v);abort();}}
 R(HI(0))}
void AInputQueue_attachLooper(void*q_,void*l,int id,void*f,void*d){if(q_!=(void*)0x9999||l!=(void*)0x5555||id!=-2)abort();qf=f;SMASH();}
void AInputQueue_detachLooper(void*q_){qf=0;SMASH();}
long AInputQueue_getEvent(void*q_,ev**o){if(qi>=qn){qi=qn=0;R(HI(-1))}*o=(ev*)((uintptr_t)&q[qi++]|0xb400000000000000UL);R(HI(0))}
long AInputQueue_preDispatchEvent(void*q_,void*e){R(HI(0))}
void AInputQueue_finishEvent(void*q_,void*e,int h){ev*x=(ev*)((uintptr_t)e&0xffffffffffffffUL);if(h!=1&&!x->key)abort();handled=h;SMASH();}
long AInputEvent_getType(ev*e){R(HI(e->key?1:2))}

long AKeyEvent_getKeyCode(ev*e){R(HI(e->key))}
long AKeyEvent_getMetaState(ev*e){R(HI(0))}
long AKeyEvent_getAction(ev*e){R(HI(e->action))}
long AMotionEvent_getAction(ev*e){R(HI(e->action))}
float AMotionEvent_getX(ev*e,long i){float v=e->x;SMASH();return v;}
float AMotionEvent_getY(ev*e,long i){float v=e->y;SMASH();return v;}
void shot(const char*n){FILE*f=fopen(n,"wb");fprintf(f,"P6 %d %d 255\n",W,H);for(int y=1;y<=H;y++)for(int x=0;x<W;x++)fwrite(&px[y*STRIDE+x],1,3,f);fclose(f);}
