// A pretend Java with the few Android services Perigree uses. It stops the test
// at anything a real phone could crash on: a call while a problem is waiting,
// a dead or missing thing, or a method that doesn't exist. With JAVA_LOG set to
// a file, it writes down each method used, to compare with the real Android.
#define _GNU_SOURCE
#include <fcntl.h>
#include <math.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
typedef int64_t J;
typedef struct obj{unsigned magic;char cls[80];int local;void*data;J n,a,b,c,d;double t0,pos;int refs;}obj;
typedef struct{char cls[80],name[64],sig[200];int stat;}mid;
#define LIVE 0x600DF00D
#define SMASH() __asm__ volatile("mov x1,#-1\nmov x2,#-1\nmov x3,#-1\nmov x4,#-1\nmov x5,#-1\nmov x6,#-1\nmov x7,#-1\nmov x8,#-1\nmov x9,#-1\nmov x10,#-1\nmov x11,#-1\nmov x12,#-1\nmov x13,#-1\nmov x14,#-1\nmov x15,#-1\nmov x16,#-1\nmov x17,#-1\n":::"x1","x2","x3","x4","x5","x6","x7","x8","x9","x10","x11","x12","x13","x14","x15","x16","x17")
#define DIE(...) {printf("JAVA: " __VA_ARGS__);puts("");fflush(stdout);abort();}
#define HI(v) (0xdead00000000L|(uint32_t)(v))
extern void*the_window; char apk_files[500]; static pthread_t main_thread; int finishing; int sdk=34,answer=1; static int granted,may_notify,granted_photos,granted_camera; static __thread int pending,attached; static __thread char why[200]; static __thread void**mine;
static __thread obj*locals[5000]; static __thread int nl,frames[100],nf; static int most,asked,threads; static int tones,effects,buzzes,songs,focus;
static double now(){struct timespec t;clock_gettime(1,&t);return t.tv_sec+t.tv_nsec/1e9;}
static void on(){if(!attached)DIE("wrong thread");}
static void calm(const char*w){on();if(pending)DIE("%s while a problem is waiting",w);}
static obj*make(const char*cls){obj*o=calloc(1,sizeof*o);o->magic=LIVE;strcpy(o->cls,cls);o->local=1;if(!nf)DIE("no frame");if(nl-frames[nf-1]>=512)DIE("too many local things");locals[nl++]=o;if(nl>most)most=nl;return o;}
static obj*ok(obj*o,const char*w){if(!o||o->magic!=LIVE)DIE("%s on something dead or missing",w);return o;}
static void throw_(const char*w){if(getenv("JAVA_LOUD"))printf("throws %s\n",w);snprintf(why,200,"%s",w);pending=1;}
static J ExceptionOccurred(void*e){on();if(!pending)return 0;obj*o=make("java/lang/Throwable");o->data=strdup(why);SMASH();return(J)o;}
static J FindClass(void*e,const char*n){calm("FindClass");obj*o=make("java/lang/Class");strcpy((char*)(o->data=calloc(1,100)),n);SMASH();return(J)o;}
static J ExceptionCheck(void*e){on();SMASH();J r=pending|0xabc00;return r;}
static J ExceptionClear(void*e){on();pending=0;SMASH();return 0;}
static J Push(void*e,int n){calm("Push");frames[nf++]=nl;SMASH();return HI(0);}
static J Pop(void*e,void*r){on();if(pending)DIE("left a problem behind");if(!nf)DIE("Pop");nl=nl<frames[nf-1]?nl:nl;int f=frames[--nf];while(nl>f){obj*o=locals[--nl];if(o&&o->local==1)o->magic=0xDEAD;}SMASH();return 0;}
static J NewGlobalRef(void*e,obj*o){calm("Global");ok(o,"Global")->local=2;o->refs++;SMASH();return(J)o;}
static J DeleteGlobalRef(void*e,obj*o){if(ok(o,"DeleteGlobal")->local!=2)DIE("not global");if(--o->refs<1)o->magic=0xDEAD;SMASH();return 0;}
static J DeleteLocalRef(void*e,obj*o){ok(o,"DeleteLocal");for(int i=nl-1;i>=0;i--)if(locals[i]==o){if(o->local==1)o->magic=0xDEAD;for(;i<nl-1;i++)locals[i]=locals[i+1];nl--;SMASH();return 0;}DIE("not a local thing");}
static J GetObjectClass(void*e,obj*o){calm("GetObjectClass");ok(o,"GetObjectClass");return FindClass(e,o->cls);}
int woken; char woken_in[300];
static J getid(obj*c,const char*n,const char*s,int st){calm("GetMethodID");
 // Without a screen, there is an app but no activity.
 if(woken&&!st&&!strcmp(ok(c,n)->data,"android/app/NativeActivity")){for(const char**p=(const char*[]){"getIntent","startActivityForResult","startIntentSenderForResult","moveTaskToBack","isFinishing","finish","getWindow","setResult","requestPermissions","runOnUiThread","isInMultiWindowMode",0};*p;p++)if(!strcmp(n,*p)){printf("(no screen for %s)\n",n);throw_("no such method");SMASH();return 0;}}
mid*m=calloc(1,sizeof*m);strcpy(m->cls,strcmp(ok(c,"GetMethodID")->data,"android/content/Context")?ok(c,"GetMethodID")->data:"android/app/NativeActivity");strcpy(m->name,n);strcpy(m->sig,s);m->stat=st;const char*l=getenv("JAVA_LOG");if(l&&*l){FILE*f=fopen(l,"a");fprintf(f,"%s %s %s %d\n",m->cls,n,s,st);fclose(f);}SMASH();return(J)m;}
static J GetMethodID(void*e,obj*c,const char*n,const char*s){return getid(c,n,s,0);}
static J GetStaticMethodID(void*e,obj*c,const char*n,const char*s){return getid(c,n,s,1);}
static J GetFieldID(void*e,obj*c,const char*n,const char*s){return getid(c,n,s,2);}
static J text(const char*s){obj*o=make("java/lang/String");o->data=strdup(s);return(J)o;}
static J NewStringUTF(void*e,const char*s){calm("NewStringUTF");J r=text(s);SMASH();return r;}
static int wide(const char*s,uint16_t*o){int n=0;while(*s){unsigned c=(unsigned char)*s++;if(c>=0xf0){c=(c&7)<<18|(s[0]&63)<<12|(s[1]&63)<<6|(s[2]&63);s+=3;c-=65536;o[n++]=0xd800+(c>>10);o[n++]=0xdc00+(c&1023);continue;}if(c>=0xe0){c=(c&15)<<12|(s[0]&63)<<6|(s[1]&63);s+=2;}else if(c>=0xc0)c=(c&31)<<6|(*s++&63);o[n++]=c;}return n;}
static uint16_t W_[20000];
static J GetStringLength(void*e,obj*o){calm("len");int n=wide(ok(o,"len")->data,W_);SMASH();return HI(n);}
static J GetStringRegion(void*e,obj*o,int s,int n,uint16_t*to){calm("region");wide(ok(o,"region")->data,W_);memcpy(to,W_+s,n*2);SMASH();return 0;}
static J GetStringUTFChars(void*e,obj*o,void*x){calm("chars");J r=(J)ok(o,"chars")->data;SMASH();return r;}
static J IsSameObject(void*e,obj*a,obj*b){on();J r=0x5500|(ok(a,"same")==ok(b,"same"));SMASH();return r;}
static J GetArrayLength(void*e,obj*o){calm("alen");J n=ok(o,"alen")->n;SMASH();return HI(n);}
static J NewObjectArray(void*e,int n,obj*c,obj*f){calm("arr");ok(c,"arr");obj*o=make("[Ljava/lang/String;");o->n=n;o->data=calloc(n,8);for(int i=0;i<n;i++)((obj**)o->data)[i]=f;SMASH();return(J)o;}
static J SetObjectArrayElement(void*e,obj*a,int i,obj*v){calm("set");if(i>=ok(a,"set")->n)DIE("index");((obj**)a->data)[i]=ok(v,"set");SMASH();return 0;}
static J arr(const char*c,int n,int size){calm("arr");if(n<0)DIE("size");obj*o=make(c);o->n=n;o->a=size;o->data=calloc(n+1,size);SMASH();return(J)o;}
static J NewByteArray(void*e,int n){return arr("[B",n,1);} static J NewShortArray(void*e,int n){return arr("[S",n,2);} static J NewIntArray(void*e,int n){return arr("[I",n,4);}
static J put(void*e,obj*a,int s,int n,void*b){calm("put");if(s+n>ok(a,"put")->n)DIE("range");memcpy((char*)a->data+s*a->a,b,n*a->a);SMASH();return 0;}
static J get(void*e,obj*a,int s,int n,void*b){calm("get");if(s+n>ok(a,"get")->n)DIE("range");memcpy(b,(char*)a->data+s*a->a,n*a->a);SMASH();return 0;}
static J*field(obj*o,mid*m){ok(o,"field");if(strcmp(o->cls,m->cls)||m->stat!=2)DIE("field of another class");const char*n=m->name;if(!strcmp(n,"inJustDecodeBounds"))return&o->a;if(!strcmp(n,"inSampleSize"))return&o->b;if(!strcmp(n,"outWidth"))return&o->c;if(!strcmp(n,"outHeight"))return&o->d;if(!strcmp(n,"facing"))return&o->a;if(!strcmp(n,"orientation"))return&o->b;if(!strcmp(n,"width")||!strcmp(n,"layoutInDisplayCutoutMode"))return&o->c;if(!strcmp(n,"height"))return&o->d;DIE("no field %s",n);}
static J GetIntField(void*e,obj*o,mid*m){calm("field");J v=*field(o,m);SMASH();return HI(v);}
static J SetField(void*e,obj*o,mid*m,int v){calm("field");*field(o,m)=v;SMASH();return 0;}
static float F(J v){float f;memcpy(&f,&v,4);return f;}
static double at(obj*p){double v=p->pos+(p->a==4?now()-p->t0:0);double len=p->n/1000.0;if(p->c&&len>0)v=fmod(v,len);return v>len?len:v;}
static const char*TITLES[]={"Blue Orbit","Café at Midnight","Dust & Starlight","東京 Drift 🚀","Echoes of a Very Long Song Title That Keeps Going","Falling Up","Gravity Well","Halo"};
static J tellfn; static obj main_class={LIVE,"java/lang/Class",2,"app/perigree/Main"}; static int ready,notes,serves,awake,has_classes=-1; static obj*session,*pending_note;
int back_heard;
static const char*ours[]={"app.perigree.Main","app.perigree.Keeper","app.perigree.Buttons","app.perigree.Bell","app.perigree.Typist","app.perigree.Answer","app.perigree.Look","app.perigree.Ear","app.perigree.Eye","app.perigree.Theater","app.perigree.Stage","app.perigree.Face","app.perigree.Visit","app.perigree.Guide","app.perigree.Plug","app.perigree.Back"};
// Any thing that is put together step by step keeps what it was told, as text.
static void note_down(obj*o,const char*n,const char*sig,J*v){char*t=o->data?o->data:calloc(1,20000);o->data=t;if(strlen(t)>15000)return;t+=strlen(t);t+=sprintf(t,"%s(",n);
 for(const char*p=sig+1;*p!=')';p++,v++){if(*p=='L'||*p=='['){obj*x=(obj*)*v;while(*p=='[')p++;if(*p=='L')while(*p!=';')p++;if(!x)t+=sprintf(t,"null");else{ok(x,n);if(!strcmp(x->cls,"java/lang/String"))t+=sprintf(t,"%.300s",(char*)x->data);else if(!strcmp(x->cls,"android/app/PendingIntent")||!strcmp(x->cls,"android/app/Notification$Action"))t+=sprintf(t,"<%.600s>",(char*)x->data);else t+=sprintf(t,"%s",strrchr(x->cls,'/')?strrchr(x->cls,'/')+1:x->cls);}}
  else if(*p=='J')t+=sprintf(t,"%ld",*v);else if(*p=='F')t+=sprintf(t,"%g",F(*v));else t+=sprintf(t,"%d",(int)*v);if(p[1]!=')')t+=sprintf(t,",");}sprintf(t,") ");}
// ---- a video on the whole screen ----
// What is drawn on it is written down, for stage.py to make a picture of.
static int stage_w=2400,stage_h=1080,stage_open,video_ready,video_on,video_len,loud=8,filled; static double video_from,video_at; static FILE*drawn; static obj*theater,*stage_;
static double video_now(){double t=video_from+(video_on&&video_ready?now()-video_at:0);return video_len&&t>video_len/1000.0?video_len/1000.0:t;}
static int stage_is(const char*c,const char*of){
 static const char*pairs[][2]={{"app/perigree/Theater","android/app/Activity"},{"app/perigree/Theater","android/app/NativeActivity"},{"app/perigree/Stage","android/view/View"},{"android/widget/VideoView","android/view/View"},{"android/widget/FrameLayout","android/view/View"},{"android/widget/FrameLayout","android/view/ViewGroup"},{"android/text/TextPaint","android/graphics/Paint"},{"android/text/StaticLayout","android/text/Layout"},{0}};
 for(int i=0;pairs[i][0];i++)if(!strcmp(c,pairs[i][0])&&!strcmp(of,pairs[i][1]))return 1;return 0;}
static int stage_call(obj*o,mid*m,J*v,J*r){const char*c=m->cls,*n=m->name;if(o==theater&&!strcmp(c,"android/app/NativeActivity"))c="android/content/Context";if(!strcmp(c,"app/perigree/Stage"))c="android/view/View";
#define ON(k,f) (!strcmp(c,k)&&!strcmp(n,f))
 if(ON("android/app/Activity","getWindow"))*r=(J)make("android/view/Window");
 else if(ON("android/view/Window","getAttributes"))*r=(J)make("android/view/WindowManager$LayoutParams");
 else if(ON("android/view/Window","setAttributes"))ok((obj*)v[0],n);
 else if(ON("android/view/Window","getDecorView"))*r=(J)make("app/perigree/Stage");
 else if(ON("android/view/View","setSystemUiVisibility")){if((int)v[0]==8208)puts("signs dark");else if(!v[0])puts("signs light");}
 else if(ON("android/view/View","setBackgroundColor")||ON("android/view/View","setKeepScreenOn"));
 else if(ON("android/view/ViewGroup","addView")){ok((obj*)v[0],n);ok((obj*)v[1],n);}
 else if(ON("android/content/Context","getClassLoader")){if(o!=theater)return 0;*r=(J)make("dalvik/system/PathClassLoader");}
 else if(ON("android/content/Context","getSystemService")&&o==theater)*r=(J)make("android/media/AudioManager");
 else if(ON("android/content/Context","getContentResolver")&&o==theater)*r=(J)make("android/content/ContentResolver");
 else if(ON("android/media/AudioManager","getStreamMaxVolume"))*r=HI(25);
 else if(ON("android/media/AudioManager","getStreamVolume"))*r=HI(loud);
 else if(ON("android/media/AudioManager","setStreamVolume")){loud=v[1];if(loud<0||loud>25)DIE("volume");printf("volume %d\n",loud);}
 else if(ON("android/app/Activity","setContentView"))ok((obj*)v[0],n);
 else if(ON("android/app/Activity","setRequestedOrientation"))printf("turned %s\n",(int)v[0]==6?"wide":(int)v[0]==7?"tall":"?");
 else if(ON("android/app/Activity","finish"))puts("video screen closes");
 else if(ON("android/app/Activity","enterPictureInPictureMode")){puts("video in a small window");*r=0xab01;}
 else if(!strcmp(c,"android/widget/VideoView")){
  if(!strncmp(n,"setOn",5))ok((obj*)v[0],n);
  else if(!strcmp(n,"setVideoURI")){printf("shows %s\n",(char*)ok((obj*)v[0],n)->data);video_ready=0;video_from=0;video_on=0;}
  else if(!strcmp(n,"start")){if(!video_on){video_on=1;video_at=now();puts("video plays");}}
  else if(!strcmp(n,"pause")){video_from=video_now();if(video_on)puts("video pauses");video_on=0;}
  else if(!strcmp(n,"seekTo")){video_from=(int)v[0]/1000.0;video_at=now();printf("video moves to %.0f\n",video_from);}
  else if(!strcmp(n,"getCurrentPosition"))*r=HI((int)(video_now()*1000));
  else if(!strcmp(n,"getDuration"))*r=HI(video_len?video_len:-1);
  else DIE("VideoView.%s",n);}
 else if(ON("android/view/View","setLayoutParams")){obj*p=ok((obj*)v[0],n);printf("video is %ldx%ld\n",(long)p->a,(long)p->b);}
 else if(ON("android/view/View","getWidth"))*r=HI(stage_w);
 else if(ON("android/view/View","getHeight"))*r=HI(stage_h);
 else if(ON("android/view/View","postInvalidateDelayed"))stage_open=1;
 else if(o&&o->n==4242&&ON("android/media/MediaPlayer","getVideoWidth"))*r=HI(o->a);
 else if(o&&o->n==4242&&ON("android/media/MediaPlayer","getVideoHeight"))*r=HI(o->b);
 else if(ON("android/view/MotionEvent","getActionMasked"))*r=HI(o->a);
 else if(ON("android/text/TextUtils","ellipsize")){ok((obj*)v[1],n);*r=text(ok((obj*)v[0],n)->data);}
 else if(ON("java/lang/CharSequence","toString")&&!strcmp(o->cls,"java/lang/String"))*r=text(o->data);
 else if(ON("android/text/Layout","getHeight"))*r=HI(60);
 else if(ON("android/text/Layout","draw")){ok((obj*)v[0],n);if(drawn){fprintf(drawn,"words ");for(char*p=o->data;*p;p++)fputc(*p==10?'|':*p,drawn);fputc(10,drawn);}}
 else if(ON("java/lang/Class","getField")){obj*f=make("java/lang/reflect/Field");if(strcmp(ok((obj*)v[0],n)->data,"screenBrightness"))DIE("field");*r=(J)f;}
 else if(ON("java/lang/reflect/Field","setFloat")){ok((obj*)v[0],n);printf("brightness %.2f\n",F(v[1]));}
 else if(ON("android/provider/Settings$System","getInt"))*r=HI(128);
 else if(!strcmp(c,"android/graphics/Canvas")||!strcmp(c,"android/graphics/Paint")||!strcmp(c,"android/graphics/Path")){
  if(drawn){fprintf(drawn,"%s",n);for(const char*p=m->sig+1;*p!=')';p++,v++){if(*p=='L'){obj*x=(obj*)*v;while(*p!=';')p++;if(!x)fprintf(drawn,"\t-");else fprintf(drawn,"\t%s",!strcmp(ok(x,n)->cls,"java/lang/String")?(char*)x->data:x->data&&!strcmp(x->cls,"android/graphics/Paint$Align")?(char*)x->data:"+");}else if(*p=='F')fprintf(drawn,"\t%g",F(*v));else fprintf(drawn,"\t%u",(unsigned)*v);}fputc(10,drawn);}
  else for(const char*p=m->sig+1;*p!=')';p++,v++)if(*p=='L'){if(*v)ok((obj*)*v,n);while(*p!=';')p++;}
  if(!strcmp(n,"save"))*r=HI(1);else if(!strcmp(n,"setShader"))*r=v[-1];}
 else return 0;
 return 1;}
static int frame_turn; static obj*video_surface; static unsigned char*frame_yuv;
static int frames_call(obj*o,mid*m,J*v,J*r){const char*c=m->cls,*n=m->name;
 if(ON("android/media/ImageReader","newInstance")){obj*k=make(c);k->a=v[0];k->b=v[1];if((int)v[2]!=35)DIE("format");*r=(J)k;}
 else if(ON("android/media/ImageReader","getSurface")){obj*k=make("android/view/Surface");k->a=o->a;k->b=o->b;*r=(J)k;}
 else if(ON("android/media/MediaPlayer","setSurface")){if(v[0])ok((obj*)v[0],n);video_surface=(obj*)v[0];printf("player %s its pictures\n",v[0]?"gives":"keeps");}
 else if(ON("android/media/MediaPlayer","getVideoWidth"))*r=HI(getenv("VIDEO")?1280:0);
 else if(ON("android/media/MediaPlayer","getVideoHeight"))*r=HI(getenv("VIDEO")?720:0);
 else if(ON("android/media/ImageReader","close"));
 else if(ON("android/media/ImageReader","acquireLatestImage")){if(!video_surface||++frame_turn%2)return 1;obj*k=make("android/media/Image");k->a=o->a;k->b=o->b;int w=o->a,h=o->b;if(!frame_yuv)frame_yuv=malloc(w*h*2);
  for(int y=0;y<h;y++)for(int x=0;x<w;x++)frame_yuv[y*w+x]=((x+frame_turn*4)/80+y/80)&1?200:60;
  for(int y=0;y<h/2;y++)for(int x=0;x<w/2;x++){frame_yuv[w*h+y*w+x*2]=x*255/(w/2);frame_yuv[w*h+y*w+x*2+1]=y*255/(h/2);}*r=(J)k;}
 else if(ON("android/media/Image","getPlanes")){obj*k=make("[Landroid/media/Image$Plane;");k->n=3;k->a=o->a;k->b=o->b;k->c=77;*r=(J)k;}
 else if(ON("android/media/Image","getWidth"))*r=HI(o->a);
 else if(ON("android/media/Image","getHeight"))*r=HI(o->b);
 else if(ON("android/media/Image","close"));
 else if(!strcmp(c,"android/media/Image$Plane")){if(!strcmp(n,"getBuffer")){obj*k=make("java/nio/ByteBuffer");k->data=(char*)frame_yuv+(o->c?o->a*o->b+o->c-1:0);k->n=o->c?o->a*o->b/2-(o->c-1):o->a*o->b;*r=(J)k;}else *r=HI(!strcmp(n,"getRowStride")?o->a:o->c?2:1);}
 else if(ON("android/net/ConnectivityManager","isActiveNetworkMetered"))*r=getenv("MOBILE")!=0;
 else if(ON("android/telephony/TelephonyManager","getNetworkCountryIso"))*r=text("ca");
 else return 0;
 return 1;}
static int is_a(const char*c,const char*of){return !strcmp(c,of)||(!strcmp(of,"java/net/URLConnection")&&!strcmp(c,"java/net/HttpURLConnection"))||(!strcmp(of,"java/lang/ClassLoader")&&strstr(c,"ClassLoader"))||(!strcmp(of,"android/view/View")&&!strcmp(c,"app/perigree/Typist"))||stage_is(c,of)||(!strcmp(of,"java/lang/CharSequence")&&!strcmp(c,"java/lang/String"));}
static char clip[100000]; static int kb_shown; static long installs;
static int is_in(const char*c,const char**list){for(;*list;list++)if(!strcmp(c,*list))return 1;return 0;}
// ---- the web ----
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
static int cam,cam_wants,cam_w,cam_h;
typedef struct{long headn;char url[1000],method[20],headers[9000];char*out;long outn;int done,code;char*in;long inn,at,want;int live;}net;
static int visit(net*w){ // 0 if the site can't be reached
 if(w->done)return 1;
 for(int hop=0;hop<5;hop++){int port=80;char path[900]="/",host[100];if(sscanf(w->url,"http://%99[^:/]:%d%899s",host,&port,path)<2)return 0;
 struct sockaddr_in a={AF_INET,htons(port)};a.sin_addr.s_addr=inet_addr(host);int f=socket(AF_INET,SOCK_STREAM,0);if(connect(f,(void*)&a,sizeof a))return 0;
 char*q=malloc(10000+w->outn);int n=sprintf(q,"%s %s HTTP/1.0\r\nHost: %s\r\nConnection: close\r\n%sContent-Length: %ld\r\n\r\n",w->method,path,host,w->headers,w->outn);memcpy(q+n,w->out,w->outn);n+=w->outn;for(int k=0;k<n;){int g=write(f,q+k,n-k);if(g<=0)return 0;k+=g;}
 long cap=1<<20,have=0,g;char*b=malloc(cap+1);while((g=read(f,b+have,cap-have))>0){have+=g;b[have]=0;if(strstr(b,"\r\n\r\n")&&strcasestr(b,"icy-name:")){w->live=f+1;break;}char*z=strstr(b,"\r\n\r\n"),*y=strcasestr(b,"content-length: ");if(z&&y&&y<z&&have>=z+4-b+atol(y+16))break;if(have==cap)b=realloc(b,(cap*=2)+1);}if(!w->live)close(f);b[have]=0;
 char*end=strstr(b,"\r\n\r\n");if(!end)return 0;w->code=atoi(b+9);w->in=end+4;w->headn=w->in-b;w->inn=have-(w->in-b);char*l=strcasestr(b,"content-length: ");w->want=l&&l<end?atol(l+16):w->inn;
 l=strcasestr(b,"location: ");if(w->code/100==3&&l&&l<end){sscanf(l+10,"%899s",path);if(path[0]=='/')sprintf(w->url,"http://%s:%d%s",host,port,path);else strcpy(w->url,path);continue;}
 w->done=1;return 1;}return 0;}
static obj*tuning; int asked_player; static int have_key,granted_ears;
static J call(void*e,obj*o,mid*m,J*v){
 if(e!=&mine)DIE("another thread's way into Java");
 calm(m->name);ok(o,m->name);J r=0;const char*n=m->name,*c=m->stat==1?m->cls:o->cls;
 if(m->stat==0&&!is_a(o->cls,m->cls))DIE("%s of another class",n);
 if(!strcmp(m->cls,"android/view/View")&&!strcmp(o->cls,"app/perigree/Typist"))c=m->cls;
 if(stage_call(o,m,v,&r)||frames_call(o,m,v,&r)){SMASH();return r;}
 static const char*makers[]={"android/app/Notification$Builder","android/media/session/PlaybackState$Builder","android/media/MediaMetadata$Builder","android/app/Notification$MediaStyle","android/app/Notification$Action$Builder","android/content/Intent",0};
#define IS(k,f) (!strcmp(c,k)&&!strcmp(n,f))
 #define ACT "android/app/NativeActivity"
 if(IS(ACT,"getSystemService")){const char*s=ok((obj*)v[0],n)->data;r=(J)make(!strcmp(s,"usb")?"android/hardware/usb/UsbManager":!strcmp(s,"connectivity")?"android/net/ConnectivityManager":!strcmp(s,"phone")?"android/telephony/TelephonyManager":!strcmp(s,"vibrator")?"android/os/Vibrator":!strcmp(s,"audio")?"android/media/AudioManager":!strcmp(s,"notification")?"android/app/NotificationManager":!strcmp(s,"alarm")?"android/app/AlarmManager":!strcmp(s,"power")?"android/os/PowerManager":!strcmp(s,"clipboard")?"android/content/ClipboardManager":!strcmp(s,"input_method")?"android/view/inputmethod/InputMethodManager":!strcmp(s,"wifi")?"android/net/wifi/WifiManager":!strcmp(s,"activity")?"android/app/ActivityManager":"?");}
 else if(!strcmp(c,"android/hardware/usb/UsbManager")){static int may;
  if(!strcmp(n,"getDeviceList"))r=(J)make("java/util/HashMap");
  else if(!strcmp(n,"hasPermission")){ok((obj*)v[0],n);r=may>1?1:0;if(may)may++;}
  else if(!strcmp(n,"requestPermission")){ok((obj*)v[0],n);ok((obj*)v[1],n);puts("asks for the chip at the cable");may=1;}
  else if(!strcmp(n,"openDevice")){obj*k=make("android/hardware/usb/UsbDeviceConnection");k->a=open(getenv("BOARD"),O_RDWR|O_NOCTTY|O_CLOEXEC);if(k->a<0)DIE("no board at %s",getenv("BOARD"));r=(J)k;}else DIE("%s",n);}
 else if(IS("java/util/HashMap","values"))r=(J)make("java/util/HashMap$Values");
 else if(IS("java/util/HashMap$Values","iterator"))r=(J)make("java/util/HashMap$ValueIterator");
 else if(!strcmp(c,"java/util/HashMap$ValueIterator")){char*b=getenv("BOARD");int all=b&&!access(b,F_OK)?2:1;if(!strcmp(n,"hasNext"))r=o->a<all;else{obj*k=make("android/hardware/usb/UsbDevice");k->a=o->a++;r=(J)k;}}
 else if(!strcmp(c,"android/hardware/usb/UsbDevice")){if(!strcmp(n,"getVendorId"))r=HI(o->a?0x303A:0x1234);else if(!strcmp(n,"getProductId"))r=HI(0x1001);else r=text("/dev/bus/usb/001/002");}
 else if(!strcmp(c,"android/hardware/usb/UsbDeviceConnection")){if(!strcmp(n,"getFileDescriptor"))r=HI(o->a);else close(o->a);}
 else if(IS("android/app/ActivityManager","getHistoricalProcessExitReasons")){obj*k=make("java/util/List");k->n=getenv("ENDED")?1:0;k->data=getenv("ENDED");r=(J)k;}
 else if(!strcmp(c,"android/app/ApplicationExitInfo")){if(!strcmp(n,"getReason"))r=HI(atoi(getenv("ENDED")));else if(!strcmp(n,"getDescription"))r=text(strchr(getenv("ENDED"),32)+1);else DIE("%s",n);}
 else if(IS("java/util/List","get")&&o->data)r=(J)make("android/app/ApplicationExitInfo");
 else if(IS("android/net/wifi/WifiManager","createMulticastLock")){ok((obj*)v[0],n);r=(J)make("android/net/wifi/WifiManager$MulticastLock");}
 else if(IS("android/net/wifi/WifiManager$MulticastLock","acquire")||IS("android/net/wifi/WifiManager$MulticastLock","release"))printf("hearing everyone: %s\n",n);
 else if(IS("android/net/wifi/WifiManager","createWifiLock")){ok((obj*)v[1],n);r=(J)make("android/net/wifi/WifiManager$WifiLock");}
 else if(!strcmp(c,"android/net/wifi/WifiManager$WifiLock"))printf("wifi awake: %s\n",n);
 else if(IS(ACT,"getAssets"))r=(J)make("android/content/res/AssetManager");
 else if(IS(ACT,"getContentResolver"))r=(J)make("android/content/ContentResolver");
 else if(IS(ACT,"checkSelfPermission")&&strstr(ok((obj*)v[0],n)->data,"RECORD_AUDIO"))r=HI(granted_ears?0:-1);
 else if(IS(ACT,"requestPermissions")&&strstr(ok(((obj**)ok((obj*)v[0],n)->data)[0],n)->data,"RECORD_AUDIO")){puts("asked to hear itself");granted_ears=answer;}
 else if(IS(ACT,"checkSelfPermission")&&strstr(ok((obj*)v[0],n)->data,"CAMERA"))r=HI(granted_camera?0:-1);
 else if(IS(ACT,"requestPermissions")&&strstr(ok(((obj**)ok((obj*)v[0],n)->data)[0],n)->data,"CAMERA")){puts("asked about the camera");granted_camera=answer;}
 else if(IS(ACT,"checkSelfPermission")&&strstr(ok((obj*)v[0],n)->data,"MEDIA_VIDEO"))r=HI(granted_photos?0:-1);
 else if(IS(ACT,"requestPermissions")&&strstr(ok(((obj**)ok((obj*)v[0],n)->data)[0],n)->data,"MEDIA_VIDEO")){puts("asked about videos");granted_photos=answer;}
 else if(IS(ACT,"checkSelfPermission")&&strstr(ok((obj*)v[0],n)->data,sdk>=33?"READ_MEDIA_IMAGES":"none"))r=HI(granted_photos?0:-1);
 else if(IS(ACT,"requestPermissions")&&strstr(ok(((obj**)ok((obj*)v[0],n)->data)[0],n)->data,"IMAGES")){puts("asked about photos");granted_photos=answer;}
 else if(IS(ACT,"checkSelfPermission")){const char*w=ok((obj*)v[0],n)->data;if(!strcmp(w,"android.permission.POST_NOTIFICATIONS")){r=HI(may_notify?0:-1);SMASH();return r;}if(strcmp(w,sdk>=33?"android.permission.READ_MEDIA_AUDIO":"android.permission.READ_EXTERNAL_STORAGE"))DIE("asks for %s",w);r=HI(granted?0:-1);}
 else if(IS(ACT,"requestPermissions")){obj*w=ok(((obj**)ok((obj*)v[0],n)->data)[0],n);if(strstr(w->data,"NOTIFICATIONS")){puts("asked about notifications");may_notify=answer;}else{puts("asked about music");granted=answer;}}
 else if(IS("android/os/Vibrator","vibrate")){buzzes++;}
 else if(IS("android/media/AudioManager","requestAudioFocus")){if((int)v[1]!=3||(int)v[2]!=1||(v[0]&&strcmp(ok((obj*)v[0],n)->cls,"app/perigree/Buttons")))DIE("focus");focus++;r=HI(1);}
 else if(IS("android/content/res/AssetManager","openFd")){char p[800];sprintf(p,"%s/%s",apk_files,(char*)ok((obj*)v[0],n)->data);if(access(p,0))throw_("FileNotFound");else{obj*f=make("android/content/res/AssetFileDescriptor");f->data=strdup(p);r=(J)f;}}
 else if(IS("android/content/res/AssetFileDescriptor","getStartOffset"))r=1000;
 else if(IS("android/content/res/AssetFileDescriptor","getLength"))r=2500;
 else if(IS("android/content/res/AssetFileDescriptor","getFileDescriptor"))r=(J)make("java/io/FileDescriptor");
 else if(IS("android/content/res/AssetFileDescriptor","close"));
 else if(IS("android/net/Uri","parse")){obj*u=make("android/net/Uri");u->data=strdup(ok((obj*)v[0],n)->data);r=(J)u;}
 else if(IS("android/content/ContentResolver","query")&&strstr(ok((obj*)v[0],n)->data,"video/media")){if(ok((obj*)v[1],n)->n!=7)DIE("video columns");obj*k=make("android/database/Cursor");k->n=9;k->a=-1;k->b=7;k->c=1;r=(J)k;}
 else if(IS("android/database/Cursor","getLong")&&o->b==7&&v[0]==5)r=61500+o->a*1000;
 else if(IS("android/content/ContentResolver","query")&&strstr(ok((obj*)v[0],n)->data,"images/media")){if(!granted_photos&&sdk>=33)throw_("Security");else if(getenv("STRICT")&&strstr(ok((obj*)v[4],n)->data,"CASE"))throw_("Invalid token CASE");else{obj*k=make("android/database/Cursor");k->n=30;k->a=-1;k->b=7;r=(J)k;}}
 else if(IS("android/database/Cursor","getLong")&&o->b==7){int k=v[0];r=k==0?900+o->a:k==3?(o->a==1?0:1700000000000+o->a):k==4?1600000000:k==6?3000000+o->a:0;}
 else if(IS("android/database/Cursor","getString")&&o->b==7){char s[99];if(o->c&&v[0]==1){sprintf(s,o->a%3?"Comet %ld over the bay.mp4":"The Nebulas - Voyage %ld (Official Video).mp4",(long)o->a);r=text(s);}else if(o->c&&o->a%3==0)r=text("Stellar Disc S");else if(v[0]==1){sprintf(s,"IMG_%ld.jpg",(long)o->a);r=text(s);}else if(o->a!=2)r=text("Camera");}
 else if(IS("android/content/ContentResolver","loadThumbnail")){if(sdk<29)DIE("loadThumbnail");int k=atoi(strrchr(ok((obj*)v[0],n)->data,'/')+1);int side=(int)ok((obj*)v[1],n)->a;if(k==903)throw_("IOException");else{obj*i=make("android/graphics/Bitmap");i->a=side>1000?1200:side;i->b=i->a*3/4;uint32_t*d=i->data=malloc(4L*i->a*i->b);for(int y=0;y<i->b;y++)for(int x=0;x<i->a;x++)d[y*i->a+x]=0xff000000|(k*37%256)<<16|(x*255/i->a)<<8|(y*255/i->b);r=(J)i;}}
 else if(IS("android/content/ContentResolver","query")){
  if(!strcmp(m->cls,"android/content/ContentResolver")&&strncmp(ok((obj*)v[0],n)->data,"content:",8)){obj*k=make("android/database/Cursor");k->n=1;k->a=-1;k->data=strdup(strrchr(ok((obj*)v[0],n)->data,'/')+1);r=(J)k;}else if(!granted)throw_("Security");else{
  if(strcmp(ok((obj*)v[0],n)->data,"content://media/external/audio/media"))DIE("query %s",(char*)((obj*)v[0])->data);
  static const char*want[]={"_id","title","artist","album","duration","_data","date_added","track"};if(ok((obj*)v[1],n)->n!=(sdk>=30?10:9))DIE("how many columns");for(int i=0;i<8;i++)if(strcmp(ok(((obj**)ok((obj*)v[1],n)->data)[i],n)->data,want[i]))DIE("columns");
  if(v[3])DIE("args");ok((obj*)v[2],n);ok((obj*)v[4],n);obj*k=make("android/database/Cursor");k->n=getenv("SONGS")?atoi(getenv("SONGS")):8;k->a=-1;r=(J)k;}}
 else if(IS("android/database/Cursor","getCount"))r=HI(o->n);
 else if(IS("android/database/Cursor","moveToNext"))r=0xab00|(++o->a<o->n);
 else if(IS("android/database/Cursor","getLong")){if((int)v[0]==0)r=5000000000+o->a;else if((int)v[0]==4)r=o->a==2?1200:180000+o->a*7000;else if((int)v[0]==6)r=1700000000+o->a;else if((int)v[0]==7)r=1001+o->a;else if((int)v[0]==8)r=4000000+o->a;else DIE("column");}
 else if(IS("android/database/Cursor","getString")&&o->data)r=text(o->data);
 else if(IS("android/database/Cursor","getString")){char s[200];int k=v[0];if(k==1){if(o->a<8)strcpy(s,TITLES[o->a]);else sprintf(s,"Song %ld",(long)o->a);}else if(k==2)strcpy(s,o->a==5?"<unknown>":"The Nebulas");else if(k==3){if(o->a==6)goto null;strcpy(s,"First Light");}else if(k==5)sprintf(s,"/storage/emulated/0/Music/song%ld.mp3",(long)o->a);else if(k==9){const char*g[]={"Synthwave","Rock","","Jazz"};if(o->a%5==4)goto null;strcpy(s,g[o->a%5%4]);}else DIE("column");r=text(s);null:;}
 else if(IS("android/database/Cursor","close"));
 else if(IS("android/media/AudioManager","generateAudioSessionId"))r=HI(77);
 else if(!strncmp(c,"android/media/audiofx/",22)&&(!strcmp(c+22,"DynamicsProcessing")||!strcmp(c+22,"Visualizer")?!strcmp(n,"setEnabled"):strncmp(c+22,"DynamicsProcessing",18))){const char*k=c+22;
  if(!strcmp(n,"setEnabled")&&strcmp(k,"DynamicsProcessing$MbcBand")&&strcmp(k,"DynamicsProcessing$Limiter")){printf("%s %s\n",k,v[0]&255?"on":"off");r=HI(0);}
  else if(!strcmp(k,"Equalizer")&&!strcmp(n,"getNumberOfBands"))r=0x770005;
  else if(!strcmp(k,"Equalizer")&&!strcmp(n,"getCenterFreq")){int f[]={60000,230000,910000,3600000,14000000};if((short)v[0]<0||(short)v[0]>4)DIE("band");r=HI(f[(short)v[0]]);}
  else if(!strcmp(k,"Equalizer")&&!strcmp(n,"getBandLevelRange")){obj*x=(obj*)arr("[S",2,2);((short*)x->data)[0]=-1200;((short*)x->data)[1]=1200;r=(J)x;}
  else if(!strcmp(k,"Equalizer")&&!strcmp(n,"setBandLevel")){if((short)v[1]<-1200||(short)v[1]>1200)DIE("level");printf("band %d at %d\n",(short)v[0],(short)v[1]);}
  else if((!strcmp(k,"BassBoost")||!strcmp(k,"Virtualizer"))&&!strcmp(n,"setStrength")){if((short)v[0]<0||(short)v[0]>1000)DIE("strength");printf("%s %d\n",k,(short)v[0]);}
  else if(!strcmp(k,"LoudnessEnhancer")&&!strcmp(n,"setTargetGain"))printf("%s %d\n",k,(int)v[0]);
  else if(!strcmp(k,"PresetReverb")&&!strcmp(n,"setPreset"))printf("%s %d\n",k,(short)v[0]);
  else DIE("no %s.%s",c,n);}
 else if(!strcmp(c,"android/media/PlaybackParams")){if(!strcmp(n,"setSpeed"))o->t0=F(v[0]);else o->pos=F(v[0]);r=(J)o;}
 else if(IS(ACT,"getFilesDir")){obj*k=make("java/io/File");k->data=strdup(woken?woken_in:"/files");r=(J)k;}
 else if(IS("java/util/ArrayList","add")){o->data=strdup(ok((obj*)v[0],n)->data);r=1;}
 else if(IS("android/provider/MediaStore","createDeleteRequest")){if(sdk<30)DIE("createDeleteRequest");ok((obj*)v[0],n);obj*k=make("android/app/PendingIntent");k->data=strdup(ok((obj*)v[1],n)->data);r=(J)k;}
 else if(IS(ACT,"startIntentSenderForResult")){if((int)v[1]!=29||v[2]||v[3]||v[4]||v[5])DIE("sender");printf("asks to delete %s\n",(char*)ok((obj*)v[0],n)->data);}
 else if(IS("android/content/ContentResolver","delete")){printf("deletes %s\n",(char*)ok((obj*)v[0],n)->data);r=HI(1);}
 else if(IS("android/content/ContentValues","put")){if(!o->data)o->data=calloc(1,2000);sprintf(o->data+strlen(o->data),"%s=%s ",(char*)ok((obj*)v[0],n)->data,(char*)ok((obj*)v[1],n)->data);}
 else if(IS("android/content/ContentResolver","insert")){printf("new in %s: %s\n",(char*)ok((obj*)v[0],n)->data,(char*)ok((obj*)v[1],n)->data);obj*k=make("android/net/Uri");k->data=strdup("/tmp/kept.bin");r=(J)k;}
 else if(IS("android/content/ContentResolver","update")){printf("then %s\n",(char*)ok((obj*)v[1],n)->data);r=HI(1);}
 else if(IS("android/net/Uri","fromFile")){obj*u=make("android/net/Uri");char t[900];sprintf(t,"file://%s",(char*)ok((obj*)v[0],n)->data);u->data=strdup(t);r=(J)u;}
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"setData")){strcat(o->data,ok((obj*)v[0],n)->data);r=(J)o;}
 else if(IS("android/hardware/Camera","getNumberOfCameras"))r=HI(getenv("NOCAM")?0:2);
 else if(IS("android/hardware/Camera","getCameraInfo")){obj*k=ok((obj*)v[1],n);k->a=(int)v[0];k->b=(int)v[0]?270:90;}
 else if(IS("android/hardware/Camera","open")){if(cam)DIE("the camera is in use");obj*k=make("android/hardware/Camera");k->a=(int)v[0];k->c=640;k->d=480;cam=1;printf("camera %d opens\n",(int)v[0]);r=(J)k;}
 else if(!strcmp(c,"android/hardware/Camera")){
  if(!strcmp(n,"getParameters")){obj*k=make("android/hardware/Camera$Parameters");k->c=o->c;k->d=o->d;r=(J)k;}
  else if(!strcmp(n,"setParameters")){obj*k=ok((obj*)v[0],n);if(k->c==1280&&getenv("SMALLCAM")||k->a==1&&getenv("NOFOCUS"))throw_("setParameters failed");else{o->c=k->c;o->d=k->d;cam_w=k->c;cam_h=k->d;}}
  else if(!strcmp(n,"setPreviewTexture"))ok((obj*)v[0],n);
  else if(!strcmp(n,"setPreviewCallback"))cam_wants=v[0]!=0;
  else if(!strcmp(n,"startPreview")){cam=2;puts("camera runs");}
  else if(!strcmp(n,"stopPreview"))cam=1;
  else if(!strcmp(n,"release")){cam=0;puts("camera closes");}
  else if(!strcmp(n,"takePicture")){if(cam!=2)throw_("takePicture failed");else{if(v[0]||v[1])DIE("takePicture");ok((obj*)v[2],n);cam=1;puts("takes a photo");}}
  else DIE("no %s.%s",c,n);}
 else if(!strcmp(c,"android/hardware/Camera$Parameters")){
  if(!strcmp(n,"setPreviewSize")){o->c=(int)v[0];o->d=(int)v[1];}
  else if(!strcmp(n,"getPreviewSize")){obj*k=make("android/hardware/Camera$Size");k->c=o->c;k->d=o->d;r=(J)k;}
  else if(!strcmp(n,"setRotation")){if((int)v[0]%90)DIE("rotation");}
  else if(!strcmp(n,"setFocusMode")){if(strcmp(ok((obj*)v[0],n)->data,"continuous-picture"))DIE("focus");o->a=1;}
  else if(!strcmp(n,"setFlashMode"))printf("light %s\n",(char*)ok((obj*)v[0],n)->data);
  else if(!strcmp(n,"getSupportedPictureSizes")){obj*k=make("java/util/List");k->n=3;r=(J)k;}
  else if(!strcmp(n,"setPictureSize")){if((int)v[0]!=4000)DIE("picture size");}
  else DIE("no %s.%s",c,n);}
 else if(IS("java/util/List","size"))r=HI(o->n);
 else if(IS("java/util/List","get")){obj*k=make("android/hardware/Camera$Size");int w[]={1600,4000,8000},h[]={1200,3000,6000};k->c=w[v[0]];k->d=h[v[0]];r=(J)k;}
 else if(IS("java/net/HttpURLConnection","getHeaderField")&&strstr(m->cls,"URLConnection")){net*w=o->data;char k[90];sprintf(k,"\n%s: ",(char*)ok((obj*)v[0],n)->data);char*h=w->in?strcasestr(w->in-w->headn,k):0;if(h&&h<w->in){char t[90];sscanf(h+strlen(k),"%80s",t);r=text(t);}}
 else if(!strcmp(c,"android/media/MediaPlayer")){ // a: 0 idle, 2 has a source, 3 prepared, 4 started, 5 paused, 6 completed
  if(o->a==4&&!o->c&&at(o)>=o->n/1000.0){o->pos=o->n/1000.0;o->a=6;}
  #define NEED(x) if(!(x)){throw_(n);}else
  if(!strcmp(n,"reset")){o->a=0;o->c=0;o->pos=0;}
  else if(!strcmp(n,"setAudioSessionId"))NEED(o->a==0){if((int)v[0]!=77)DIE("session");}
  else if(!strcmp(n,"release")){if(o->a==4)puts("a player stops");o->a=-1;}
  else if(!strcmp(n,"setOnPreparedListener")||!strcmp(n,"setOnErrorListener"))ok((obj*)v[0],n);
  else if(!strcmp(n,"prepareAsync"))NEED(o->a==2){o->a=9;tuning=o;}
  else if(!strcmp(n,"setPlaybackParams")){obj*k=ok((obj*)v[0],n);if(o->a!=4)DIE("speed while not playing");printf("speed %g pitch %g\n",k->t0,k->pos);}
  else if(!strcmp(n,"setAudioStreamType")){if((int)v[0]!=3)DIE("stream");}
  else if(!strcmp(n,"setDataSource"))NEED(o->a==0){if(strstr(m->sig,"String;)")){printf("tunes in to %s\n",(char*)ok((obj*)v[0],n)->data);o->n=1L<<40;}else if(strstr(m->sig,"Uri")){ok((obj*)v[0],n);const char*u=ok((obj*)v[1],n)->data;long id;if(sscanf(u,"content://media/external/video/media/%ld",&id)==1)id+=5000000000;else if(sscanf(u,"content://media/external/audio/media/%ld",&id)!=1||id<5000000000){throw_("IOException");return 0;}o->n=id==5000000002?1200:180000+(id-5000000000)*7000;printf("plays %ld\n",id);songs++;}else{ok((obj*)v[0],n);if(v[1]!=1000||v[2]!=2500)DIE("offsets");o->n=2000;puts("plays a packed file");}o->a=2;}
  else if(!strcmp(n,"prepare"))NEED(o->a==2){if(getenv("SLOW"))usleep(atoi(getenv("SLOW"))*1000);o->a=3;}
  else if(!strcmp(n,"start"))NEED(o->a>=3){if(o->a==6)o->pos=0;if(o->a!=4)o->t0=now();o->a=4;}
  else if(!strcmp(n,"pause"))NEED(o->a>=4){o->pos=at(o);o->a=5;}
  else if(!strcmp(n,"setVolume")){if(F(v[0])<0||F(v[0])>1||F(v[1])<0||F(v[1])>1)DIE("volume");if(getenv("LEVELS"))printf("level %.2f %.2f of %d\n",F(v[0]),F(v[1]),(int)((J)o>>4&0xfff));}
  else if(!strcmp(n,"setLooping"))o->c=v[0]&255;
  else if(!strcmp(n,"seekTo"))NEED(o->a>=3){o->pos=(int)v[0]/1000.0;o->t0=now();}
  else if(!strcmp(n,"isPlaying")&&++asked_player)r=0x100|(o->a==4);
  else if(!strcmp(n,"getCurrentPosition")&&++asked_player)r=HI(at(o)*1000);
  else if(!strcmp(n,"getDuration"))r=HI(o->a>=3?o->n:-1);
  else DIE("MediaPlayer.%s",n);}
 else if(!strcmp(c,"android/media/AudioTrack")){
  if(o->c){ // music that comes as it plays: c bytes a second, d how many came, a 1 playing 2 paused
   if(!strcmp(n,"write")){obj*b=ok((obj*)v[0],n);int k=(int)v[2];if(k>b->n)DIE("write size");
    FILE*w=fopen("/tmp/live.raw","ab");fwrite(b->data,1,k,w);fclose(w);int put=0;
    while(put<k){double played=0;if(o->a==3)DIE("write to a released track");if(o->a==2)break;if(o->a==1&&!o->t0&&o->d>=(o->b?o->b:o->n))o->t0=now();
     played=o->t0?(now()-o->t0)*o->c:0;if(o->t0&&played>o->d){printf("ran dry\n");o->t0=0;played=0;o->d=0;}long room=o->n-(o->d-(long)played);if(room<=0){usleep(5000);continue;}int g=k-put<room?k-put:room;put+=g;o->d+=g;}
    r=HI(put);}
   else if(!strcmp(n,"getState"))r=HI(1);
   else if(!strcmp(n,"setStartThresholdInFrames")){if(sdk<31)DIE("too old");o->b=(int)v[0]*(int)o->pos;r=HI(v[0]);}
   else if(!strcmp(n,"play")){o->a=1;puts("live play");}
   else if(!strcmp(n,"pause")){o->a=2;puts("live pause");}
   else if(!strcmp(n,"flush"))o->d=0,o->t0=0;
   else if(!strcmp(n,"release")){o->a=3;puts("live release");}
   else if(!strcmp(n,"setStereoVolume")){printf("live volume %g %g\n",F(v[0]),F(v[1]));if(!(F(v[0])>=0&&F(v[0])<=1&&F(v[1])>=0&&F(v[1])<=1))DIE("volume");r=HI(0);}
   else DIE("live AudioTrack.%s",n);
   SMASH();return r;}
  if(!strcmp(n,"write")){obj*d=ok((obj*)v[0],n);if((int)v[2]*2!=o->n)DIE("write size");char f[99];sprintf(f,"/tmp/tone%d.raw",tones);FILE*w=fopen(f,"wb");fwrite(d->data,2,d->n,w);fclose(w);o->a=1;r=HI(d->n);}
  else if(!strcmp(n,"play")){if(!o->a)throw_("IllegalState");else tones++;}
  else if(!strcmp(n,"stop")||!strcmp(n,"reloadStaticData")||!strcmp(n,"release"));
  else if(!strcmp(n,"setVolume")){if(!(F(v[0])>=0&&F(v[0])<=1))DIE("volume");}
  else DIE("AudioTrack.%s",n);}
 else if(IS("android/media/SoundPool","load")){ok((obj*)v[0],n);o->a=5;r=HI(++o->b);}
 else if(IS("android/media/SoundPool","play")){if(F(v[5])!=1||(int)v[0]<1||(int)v[0]>o->b)DIE("effect");if(o->a-->0)r=HI(0);else{effects++;r=HI(7);}}
 else if(IS("android/media/MediaMetadataRetriever","setDataSource")){ok((obj*)v[0],n);const char*u=ok((obj*)v[1],n)->data;o->n=atol(strrchr(u,'/')+1);}
 else if(IS("android/media/MediaMetadataRetriever","getFrameAtTime")){obj*i=make("android/graphics/Bitmap");i->a=400;i->b=300;r=(J)i;}
 else if(IS("android/media/MediaMetadataRetriever","getEmbeddedPicture")){if(o->n%4!=3){int s=900;obj*b=(obj*)arr("[B",20+s*s*3,1);int h=sprintf(b->data,"P6 %d %d 255\n",s,s);unsigned char*p=(unsigned char*)b->data+h;for(int y=0;y<s;y++)for(int x=0;x<s;x++){double d=hypot(x-s/2,y-s/2),k=atan2(y-s/2,x-s/2);*p++=120+90*sin(d/40+o->n);*p++=60+50*sin(k*5);*p++=170+80*cos(d/70+k*2);}r=(J)b;}}
 else if(IS("android/media/MediaMetadataRetriever","release"));
 else if(IS("android/graphics/BitmapFactory","decodeFile")){printf("opens the picture %s\n",(char*)ok((obj*)v[0],n)->data);FILE*f=fopen(ok((obj*)v[0],n)->data,"rb");if(f){fclose(f);r=(J)make("android/graphics/Bitmap");}}
 else if(IS("android/graphics/BitmapFactory","decodeByteArray")){obj*b=ok((obj*)v[0],n),*q=ok((obj*)v[3],n);int w,h,off;if(strncmp(b->data,"P6",2)&&b->n>99){char c[200];int me=(int)(J)pthread_self();FILE*f;sprintf(c,"/tmp/pic%d",me);f=fopen(c,"wb");fwrite(b->data,1,b->n,f);fclose(f);sprintf(c,"convert /tmp/pic%d -depth 8 ppm:/tmp/pic%d.ppm",me,me);system(c);sprintf(c,"/tmp/pic%d.ppm",me);f=fopen(c,"rb");if(f){fseek(f,0,2);long z=ftell(f);rewind(f);b->data=malloc(z+1);b->n=fread(b->data,1,z,f);fclose(f);remove(c);}}if(sscanf(b->data,"P6 %d %d 255%n",&w,&h,&off)!=2){q->c=q->d=-1;}else{int s=q->b?q->b:1;q->c=w/s;q->d=h/s;if(!q->a){obj*i=make("android/graphics/Bitmap");i->a=w/s;i->b=h/s;uint32_t*d=i->data=malloc(4L*i->a*i->b);unsigned char*p=(unsigned char*)b->data+off+1;for(int y=0;y<i->b;y++)for(int x=0;x<i->a;x++){unsigned char*z=p+((long)y*s*w+x*s)*3;uint32_t al=z[0]==255&&z[1]==0&&z[2]==255?0:255;d[y*i->a+x]=al<<24|z[0]<<16|z[1]<<8|z[2];}r=(J)i;}}}
 else if(IS("android/graphics/Bitmap","getWidth"))r=HI(o->a); else if(IS("android/graphics/Bitmap","getHeight"))r=HI(o->b);
 else if(IS("android/graphics/Bitmap","getPixels")){obj*t=ok((obj*)v[0],n);if(t->n<o->a*o->b||(int)v[2]!=o->a||(int)v[5]!=o->a||(int)v[6]!=o->b)DIE("getPixels");memcpy(t->data,o->data,4L*o->a*o->b);}
 else if(IS("android/graphics/Bitmap","recycle"))free(o->data);
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getData")){obj*u=make("android/net/Uri");u->data=strdup(o->data);r=(J)u;}
 else if(IS("android/content/Intent","createChooser")){obj*k=make("android/content/Intent");char t[9000];sprintf(t,"a choice for %s",(char*)ok((obj*)v[0],n)->data);k->data=strdup(t);r=(J)k;}
 else if(!strcmp(n,"addCustomAction")&&strncmp(m->sig,"(Ljava/lang/String;Ljava/lang/String;I)",39))DIE("addCustomAction")
 else if(is_in(c,makers)&&strcmp(n,"build")&&strncmp(n,"get",3)){if(!strcmp(n,"putBitmap"))ok((obj*)v[1],n);note_down(o,n,strchr(m->sig,'('),v);r=(J)make(c);((obj*)r)->n=99;}
 else if(is_in(c,makers)&&!strcmp(n,"build")){char k[80];strcpy(k,c);*strrchr(k,'$')=0;obj*b=make(k);b->data=strdup(o->data);r=(J)b;}
 else if(IS(ACT,"getClassLoader"))r=(J)make("dalvik/system/PathClassLoader");
 else if(IS("dalvik/system/PathClassLoader","loadClass")){const char*w=ok((obj*)v[0],n)->data;if(has_classes<0){char p[800];sprintf(p,"%s/../classes.dex",apk_files);has_classes=!access(p,0);}int i=0;for(;i<16&&strcmp(w,ours[i]);i++);if(i==16||!has_classes)throw_("ClassNotFound");else{obj*k=make("java/lang/Class");char*q=k->data=strdup(w);for(;*q;q++)if(*q=='.')*q='/';r=(J)k;}}
 else if(IS(ACT,"addContentView")){if(!pthread_equal(pthread_self(),main_thread))DIE("a view on the wrong thread");ok((obj*)v[0],n);ok((obj*)v[1],n);}
 // How the app gets along with the phone: dark signs at the edges, and going back.
 else if(IS(ACT,"getWindow"))r=(J)make("android/view/Window");
 else if(IS("android/view/Window","getDecorView"))r=(J)make("android/view/View");
 else if(IS(ACT,"getOnBackInvokedDispatcher")){if(sdk<33)DIE("no way back");r=(J)make("android/window/OnBackInvokedDispatcher");}
 else if(IS("android/window/OnBackInvokedDispatcher","registerOnBackInvokedCallback")){ok((obj*)v[1],n);if((int)v[0]||back_heard)DIE("back");back_heard=1;puts("hears back");}
 else if(IS("android/window/OnBackInvokedDispatcher","unregisterOnBackInvokedCallback")){ok((obj*)v[0],n);if(!back_heard)DIE("back");back_heard=0;puts("leaves back to Android");}
 else if(IS("android/view/View","setFocusable")||IS("android/view/View","setFocusableInTouchMode"));
 else if(IS("android/view/View","requestFocus"))r=1; else if(IS("android/view/View","getWindowToken"))r=(J)make("android/os/BinderProxy");
 else if(IS("android/view/inputmethod/InputMethodManager","showSoftInput")){ok((obj*)v[0],n);kb_shown=1;puts("keyboard comes");r=1;}
 else if(IS("android/view/inputmethod/InputMethodManager","hideSoftInputFromWindow")){ok((obj*)v[0],n);kb_shown=0;puts("keyboard goes");r=1;}
 else if(IS("java/lang/String","toString"))r=text(o->data);
 else if(IS("android/view/KeyEvent","getAction"))r=HI(o->a); else if(IS("android/view/KeyEvent","getKeyCode"))r=HI(o->b); else if(IS("android/view/KeyEvent","getUnicodeChar"))r=HI(o->c);
 else if(IS("android/view/KeyCharacterMap","load"))r=(J)make("android/view/KeyCharacterMap");
 else if(IS("android/view/KeyCharacterMap","get")){int k=v[0];r=HI(k>=29&&k<=54?k+68-((int)v[1]&1?32:0):k>=7&&k<=16?k+41:0);}
 else if(IS("android/content/ClipData","newPlainText")){obj*k=make("android/content/ClipData");k->data=strdup(ok((obj*)v[1],n)->data);r=(J)k;}
 else if(IS("android/content/ClipboardManager","setPrimaryClip"))strcpy(clip,ok((obj*)v[0],n)->data);
 else if(IS("android/content/ClipboardManager","getPrimaryClip")){if(*clip){obj*k=make("android/content/ClipData");k->data=strdup(clip);r=(J)k;}}
 else if(IS("android/content/ClipData","getItemAt")){obj*k=make("android/content/ClipData$Item");k->data=strdup(o->data);r=(J)k;}
 else if(IS("android/content/ClipData$Item","coerceToText"))r=text(o->data);
 else if(IS(ACT,"getApplicationInfo"))r=(J)make("android/content/pm/ApplicationInfo");
 else if(IS("android/content/pm/PackageManager","getPackageInstaller"))r=(J)make("android/content/pm/PackageInstaller");
 else if(IS("android/content/pm/PackageInstaller","createSession")){ok((obj*)v[0],n);r=HI(7);}
 else if(IS("android/content/pm/PackageInstaller","openSession")){if((int)v[0]!=7)DIE("session");r=(J)make("android/content/pm/PackageInstaller$Session");}
 else if(IS("android/content/pm/PackageInstaller$Session","openWrite")){obj*k=make("java/io/OutputStream");net*w=k->data=calloc(1,sizeof(net));w->out=malloc(1);w->want=v[2];o->data=k->data;r=(J)k;}
 else if(IS("android/content/pm/PackageInstaller$Session","commit")){net*w=o->data;if(w->outn!=w->want||!w->want)DIE("not all of it");FILE*f=fopen("/tmp/installed.apk","wb");fwrite(w->out,1,w->outn,f);fclose(f);printf("installs %ld bytes, %.2s, then %s\n",w->outn,w->out,(char*)ok((obj*)v[0],n)->data);installs++;}
 else if(IS("android/content/pm/PackageInstaller$Session","close"));
 else if(IS("android/app/PendingIntent","getIntentSender")){obj*k=make("android/content/IntentSender");k->data=strdup(o->data);r=(J)k;}
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getIntExtra")){char*p=strstr(o->data,"|do=");r=HI(atoi(p?p+4:o->data));}
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getParcelableExtra")){obj*k=make("android/content/Intent");k->data=strdup("may I install this?");r=(J)k;}
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getStringExtra")){if(strcmp(ok((obj*)v[0],n)->data,"look"))r=text("INSTALL_FAILED_TEST");else if(getenv("LOOK"))r=text(getenv("LOOK"));}
 else if(IS(ACT,"getIntent")){obj*k=make("android/content/Intent");k->data=getenv("ASKED")?strdup(getenv("ASKED")):"";k->b=77;r=(J)k;}
 else if(IS(ACT,"finishActivity")){if((int)v[0]!=34)DIE("finishActivity");puts("page goes");}
 else if(IS("android/webkit/CookieManager","getInstance"))r=(J)make("android/webkit/CookieManager");
 else if(IS("android/webkit/CookieManager","getCookie")){if(strstr(ok((obj*)v[0],n)->data,"youtube"))r=text("SAPISID=abc; LOGIN_INFO=x=y");}
 else if(IS("android/webkit/CookieManager","removeAllCookies")){if(v[0])DIE("callback");puts("forgets cookies");}
 else if(IS("android/webkit/CookieManager","flush"));
 else if(IS("android/webkit/WebStorage","getInstance"))r=(J)make("android/webkit/WebStorage");
 else if(IS("android/webkit/WebStorage","deleteAllData"))throw_("wrong thread");
 // The safe place for keys keeps nothing here: a name with "old" exists already.
 else if(IS("java/security/KeyStore","getInstance")){if(strcmp(ok((obj*)v[0],n)->data,"AndroidKeyStore"))DIE("store");r=(J)make("java/security/KeyStore");}
 else if(IS("java/security/KeyStore","load"))o->a=1;
 else if(IS("java/security/KeyStore","getKey")){if(!o->a||v[1])DIE("getKey");if(have_key||strstr(ok((obj*)v[0],n)->data,"old"))r=(J)make("java/security/Key");}
 else if(IS("javax/crypto/KeyGenerator","getInstance")){if(strcmp(ok((obj*)v[0],n)->data,"AES")||strcmp(ok((obj*)v[1],n)->data,"AndroidKeyStore"))DIE("maker");r=(J)make("javax/crypto/KeyGenerator");}
 else if(!strcmp(c,"android/security/keystore/KeyGenParameterSpec$Builder")){if(!strcmp(n,"build"))r=(J)make("android/security/keystore/KeyGenParameterSpec");else{if(!strcmp(n,"setKeySize")?(int)v[0]!=256:ok((obj*)v[0],n)->n!=1)DIE("%s",n);r=(J)o;}}
 else if(IS("javax/crypto/KeyGenerator","init"))ok((obj*)v[0],n);
 else if(IS("javax/crypto/KeyGenerator","generateKey")){have_key=1;puts("makes a key");r=(J)make("java/security/Key");}
 else if(IS("javax/crypto/Cipher","getInstance"))r=(J)make("javax/crypto/Cipher");
 else if(IS("javax/crypto/Cipher","init")){o->a=(int)v[0];ok((obj*)v[1],n);if(o->a==2)ok((obj*)v[2],n);}
 else if(IS("javax/crypto/Cipher","getIV")){obj*x=(obj*)arr("[B",12,1);memset(x->data,5,12);r=(J)x;}
 else if(IS("javax/crypto/Cipher","doFinal")){obj*q=ok((obj*)v[0],n);if(o->a==2&&(q->n<16||((char*)q->data)[q->n-1]!=9))throw_("AEADBadTag");else{int k=o->a==1?q->n+16:q->n-16;obj*x=(obj*)arr("[B",k,1);memset(x->data,9,k);for(int i=0;i<(k<q->n?k:q->n);i++)((char*)x->data)[i]=((char*)q->data)[i]^77;r=(J)x;}}
 else if(IS("android/media/AudioManager","registerAudioDeviceCallback")){if(strcmp(ok((obj*)v[0],n)->cls,"app/perigree/Plug"))DIE("plug");ok((obj*)v[1],n);puts("hears plugs");}
 else if(IS("android/media/AudioDeviceInfo","getType"))r=HI(o->a); else if(IS("android/media/AudioDeviceInfo","isSink"))r=0x100|(o->a!=15); else if(IS("android/media/AudioDeviceInfo","getProductName"))r=text("Car Kit");
 else if(!strcmp(c,"android/app/PictureInPictureParams$Builder")){if(!strcmp(n,"build")){obj*k=make("android/app/PictureInPictureParams");k->a=o->a;r=(J)k;}else{o->a=ok((obj*)v[0],n)->a;r=(J)o;}}
 else if(IS(ACT,"enterPictureInPictureMode")){if((sdk<26)!=!strcmp(m->sig,"()V"))DIE("small window for another version");if(sdk>=26)printf("small window %ld\n",ok((obj*)v[0],n)->a);r=1;}
 else if(!strcmp(c,"android/media/audiofx/DynamicsProcessing$Config$Builder"))r=(J)make("android/media/audiofx/DynamicsProcessing$Config");
 else if(!strcmp(c,"android/media/audiofx/DynamicsProcessing$MbcBand")||!strcmp(c,"android/media/audiofx/DynamicsProcessing$Limiter")){if(!strcmp(n,"setEnabled"))printf("even");else printf(" %s %g",n+3,F(v[0]));}
 else if(!strcmp(c,"android/media/audiofx/DynamicsProcessing")&&strcmp(n,"setEnabled")){if(sdk<28)DIE("too new");if(!strncmp(n,"get",3))r=(J)make(strstr(n,"Mbc")?"android/media/audiofx/DynamicsProcessing$MbcBand":"android/media/audiofx/DynamicsProcessing$Limiter");else puts("");}
 else if(IS("android/media/audiofx/Visualizer","setCaptureSize")){if((int)v[0]!=1024||o->c)DIE("capture");r=HI(0);}
 else if(IS("android/media/audiofx/Visualizer","getFft")){obj*x=ok((obj*)v[0],n);if(x->n!=1024)DIE("fft");memset(x->data,0,1024);((char*)x->data)[46]=-100;((char*)x->data)[47]=40;r=HI(0);}
 else if(IS("android/media/audiofx/Visualizer","release"))puts("stops listening");
 // What another app asks is kept as ACTION|name=value|name=value.
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getAction")){char t[300];sscanf(*(char*)o->data?o->data:"-","%299[^|]",t);if(*t!='-')r=text(t);}
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getFlags"))r=HI(getenv("AGAIN")?0x10100000:0x10000000);
 else if(!strcmp(c,"android/content/Intent")&&!strcmp(n,"getExtras")){if(strchr(o->data,'|')){obj*k=make("android/os/Bundle");k->data=o->data;r=(J)k;}}
 else if(IS("android/os/Bundle","keySet")){obj*k=make("java/util/HashMap$KeySet");k->data=o->data;r=(J)k;}
 else if(IS("java/util/HashMap$KeySet","toArray")){int k=0;for(char*p=o->data;*p;p++)k+=*p=='|';obj*x=make("[Ljava/lang/Object;");x->n=k;x->data=calloc(k,8);char*p=o->data;for(int i=0;i<k;i++){p=strchr(p,'|')+1;char t[300];sscanf(p,"%299[^=]",t);((J*)x->data)[i]=text(t);}r=(J)x;}
 else if(IS("android/os/Bundle","get")){char t[400];sprintf(t,"|%s=",(char*)ok((obj*)v[0],n)->data);char*p=strstr(o->data,t);if(!p)DIE("extra");p+=strlen(t);char z[9000]="";sscanf(p,"%8999[^|]",z);for(char*q=z;*q;q++)if(*q==1)*q=124;if(!strcmp(z,"BAD"))throw_("BadParcelable");else if(strcmp(z,"NULL"))r=text(z);}
 else if(IS("android/content/pm/PackageManager","getPackageInfo")){if(strcmp(ok((obj*)v[0],n)->data,"com.stellarhub.hubconnects"))throw_("NameNotFound");else r=(J)make("android/content/pm/PackageInfo");}
 else if(IS(ACT,"sendBroadcast"))printf("tells %s\n",(char*)ok((obj*)v[0],n)->data);
 else if(IS("android/appwidget/AppWidgetManager","getInstance")){if(v[0]!=(J)the_window)DIE("widgets");r=(J)make("android/appwidget/AppWidgetManager");}
 else if(IS("android/appwidget/AppWidgetManager","getAppWidgetIds")){ok((obj*)v[0],n);int k=getenv("NOWIDGET")?0:1;obj*x=(obj*)arr("[I",k,4);*(int*)x->data=31;r=(J)x;}
 else if(IS("android/appwidget/AppWidgetManager","getAppWidgetOptions")){if((int)v[0]!=31)DIE("widget number");r=(J)make("android/os/Bundle");}
 else if(IS("android/os/Bundle","getInt")){int w=300,h=110;if(getenv("WIDGET"))sscanf(getenv("WIDGET"),"%d,%d",&w,&h);r=HI(strstr(ok((obj*)v[0],n)->data,"Width")?w:h);}
 else if(IS("android/appwidget/AppWidgetManager","updateAppWidget")){obj*k=ok((obj*)v[1],n);ok((obj*)v[0],n);printf("widget of %ld parts, touching the last: %s\n",k->n,(char*)k->data);obj*i=(obj*)k->a;FILE*f=fopen("/tmp/widget.pam","wb");fprintf(f,"P7\nWIDTH %ld\nHEIGHT %ld\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",i->a,i->b);for(int q=0;q<i->a*i->b;q++){uint32_t z=((uint32_t*)i->data)[q];fputc(z>>16,f);fputc(z>>8,f);fputc(z,f);fputc(z>>24,f);}fclose(f);}
 else if(!strcmp(c,"android/widget/RemoteViews")){
  if(!strcmp(n,"setImageViewBitmap")){if((int)v[0]!=0x01020006||o->b!=0x7f030000)DIE("widget picture");o->a=(J)ok((obj*)v[1],n);}
  else if(!strcmp(n,"setOnClickPendingIntent")){if((int)v[0]!=0x01020002||o->b!=0x7f030002)DIE("widget part");o->n=1;o->data=ok((obj*)v[1],n)->data;}
  else if(!strcmp(n,"addView")){obj*k=ok((obj*)v[1],n);if((int)v[0]!=0x01020002||k->b!=o->b+1)DIE("widget nesting");o->n+=k->n;o->data=k->data;}
  else DIE("RemoteViews.%s",n);}
 else if(IS("java/io/File","getPath"))r=text(o->data);
 else if(IS("java/io/File","createNewFile")){fclose(fopen(o->data,"ab"));printf("makes %s\n",(char*)o->data);r=1;}
 else if(IS(ACT,"getNoBackupFilesDir")){obj*k=make("java/io/File");k->data=strdup("/tmp");r=(J)k;}
 else if(IS("android/graphics/Bitmap","compress")){ok((obj*)v[0],n);printf("keeps the picture in %s\n",(char*)ok((obj*)v[2],n)->data);r=1;}
 else if(IS("java/io/FileOutputStream","close"));
 else if(IS(ACT,"setResult"))printf("result %d\n",(int)v[0]);
 else if(IS(ACT,"getPackageManager"))r=(J)make("android/content/pm/PackageManager");
 else if(IS(ACT,"getPackageName"))r=text("com.example.app");
 else if(IS("android/content/pm/PackageManager","getLaunchIntentForPackage")){obj*k=make("android/content/Intent");k->data=calloc(1,20000);strcpy(k->data,"open the app ");r=(J)k;}
 else if(!strcmp(c,"android/app/PendingIntent")){if(v[0]!=(J)the_window||((int)v[3]!=201326592&&!((int)v[3]==(sdk>=31?167772160:134217728)&&strstr(((obj*)v[2])->data,"Answer"))))DIE("PendingIntent");obj*k=make("android/app/PendingIntent");char t[900];snprintf(t,900,"%s %d: %.700s",n+3,(int)v[1],(char*)ok((obj*)v[2],n)->data);k->data=strdup(t);r=(J)k;}
 else if(IS("android/app/NotificationManager","createNotificationChannel")){if(sdk<26)DIE("channel");ok((obj*)v[0],n);}
 else if(IS("android/app/NotificationManager","notify")){if(sdk>=33&&!may_notify&&(int)v[0]!=1)DIE("notifies without permission");printf("notifies %d: %s\n",(int)v[0],(char*)ok((obj*)v[1],n)->data);notes++;}
 else if(IS("android/app/NotificationManager","cancel"))printf("takes back %d\n",(int)v[0]);
 else if(IS("android/app/AlarmManager","setAndAllowWhileIdle")){if((int)v[0])DIE("alarm");printf("reminds at %ld: %s\n",(long)v[1],(char*)ok((obj*)v[2],n)->data);}
 else if(IS("android/app/AlarmManager","cancel")){ok((obj*)v[0],n);puts("cancels a reminder");}
 else if(IS("android/os/PowerManager","newWakeLock")){if((int)v[0]!=1)DIE("wake lock");ok((obj*)v[1],n);r=(J)make("android/os/PowerManager$WakeLock");}
 else if(!strcmp(c,"android/os/PowerManager$WakeLock")){if(!strcmp(n,"acquire"))awake=1;else if(!strcmp(n,"release"))awake=0;else if(strcmp(n,"setReferenceCounted"))DIE("%s",n);}
 else if(IS(ACT,"startForegroundService")||IS(ACT,"startService")){if((sdk>=26)!=(strlen(n)>12))DIE("wrong way to start for this version");const char*w=ok((obj*)v[0],n)->data;if(!strstr(w,"putExtra(n,Notification"))DIE("no notification: %s",w);printf("goes on: %.300s\n",w);serves=1;r=(J)make("android/content/ComponentName");}
 else if(IS(ACT,"stopService")){puts("no longer goes on");serves=0;r=0x101;}
 else if(IS(ACT,"isFinishing"))r=finishing;
 else if(IS(ACT,"getApplicationContext"))r=(J)the_window;
 else if(IS(ACT,"moveTaskToBack")){puts("hides");r=0x101;}
 else if(IS(ACT,"registerReceiver")){if(strcmp(ok((obj*)v[0],n)->cls,"app/perigree/Bell"))DIE("receiver");ok((obj*)v[1],n);r=0;}
 else if(IS(ACT,"startActivityForResult")&&(int)v[1]==34)printf("page %s\n",(char*)ok((obj*)v[0],n)->data); else if(IS(ACT,"startActivityForResult")){printf("asks %d: %s\n",(int)v[1],(char*)ok((obj*)v[0],n)->data);}
 else if(IS("android/os/Looper","getMainLooper"))r=(J)make("android/os/Looper");
 else if(!strcmp(c,"android/media/session/MediaSession")){if(!strcmp(n,"setCallback")){if(strcmp(ok((obj*)v[0],n)->cls,"app/perigree/Buttons")||ok((obj*)v[0],n)->local!=2)DIE("callback");ok((obj*)v[1],n);}
  else if(!strcmp(n,"setPlaybackState")||!strcmp(n,"setMetadata"))printf("others see %s\n",(char*)ok((obj*)v[0],n)->data);
  else if(!strcmp(n,"getSessionToken"))r=(J)make("android/media/session/MediaSession$Token");
  else if(strcmp(n,"setFlags")&&strcmp(n,"setActive")&&strcmp(n,"release"))DIE("session %s",n);}
 else if(IS("android/graphics/Bitmap","createBitmap")){if(ok((obj*)v[0],n)->n!=v[1]*v[2]||!v[3])DIE("createBitmap");obj*i=make("android/graphics/Bitmap");i->a=(int)v[1];i->b=(int)v[2];i->data=malloc(4*i->a*i->b);memcpy(i->data,((obj*)v[0])->data,4*i->a*i->b);FILE*f=fopen("/tmp/small.pgm","wb");fprintf(f,"P5 %ld %ld 255\n",i->a,i->b);for(int k=0;k<i->a*i->b;k++)fputc(((uint32_t*)i->data)[k]>>24,f);fclose(f);r=(J)i;}
 else if(IS("android/graphics/drawable/Icon","createWithBitmap")){ok((obj*)v[0],n);r=(J)make("android/graphics/drawable/Icon");}
 else if(IS("android/content/ContentResolver","openFileDescriptor")){const char*u=ok((obj*)v[0],n)->data,*how=ok((obj*)v[1],n)->data;int f=!strcmp(how,"r")?open(u,0):open(u,O_WRONLY|O_CREAT|O_TRUNC,0644);if(f<0)throw_("FileNotFound");else{obj*k=make("android/os/ParcelFileDescriptor");k->n=f;r=(J)k;}}
 else if(IS("android/os/ParcelFileDescriptor","detachFd"))r=HI(o->n);
 else if(IS("java/lang/Throwable","getMessage"))r=text(o->data);
 else if(IS("java/net/URL","openConnection")){obj*k=make("java/net/HttpURLConnection");net*w=k->data=calloc(1,sizeof*w);strcpy(w->url,o->data);strcpy(w->method,"GET");w->out=malloc(1);r=(J)k;asked++;}
 else if(!strcmp(c,"java/net/HttpURLConnection")){net*w=o->data;
  if(!strcmp(n,"setConnectTimeout")||!strcmp(n,"setReadTimeout")){if((int)v[0]<1000)DIE("timeout");}
  else if(!strcmp(n,"setRequestMethod")){char*k=ok((obj*)v[0],n)->data;if(!strstr("GET POST PUT DELETE HEAD OPTIONS TRACE",k))throw_("Invalid HTTP method");else strcpy(w->method,k);}
  else if(!strcmp(n,"setRequestProperty")){char*k=ok((obj*)v[0],n)->data,*x=ok((obj*)v[1],n)->data;if(strchr(x,'\n')){throw_("Unexpected char in header");return 0;}char t[500];sprintf(t,"%s: ",k);char*was=strstr(w->headers,t);if(was){char*z=strstr(was,"\r\n")+2;memmove(was,z,strlen(z)+1);}sprintf(w->headers+strlen(w->headers),"%s: %s\r\n",k,x);}
  else if(!strcmp(n,"setDoOutput")){if((v[0]&255)!=1)DIE("output");}
  else if(!strcmp(n,"getOutputStream")){obj*k=make("java/io/OutputStream");k->data=w;r=(J)k;}
  else if(!strcmp(n,"getResponseCode")){if(!visit(w))throw_("failed to connect to the pretend site");else r=HI(w->code);}
  else if(!strcmp(n,"getInputStream")){if(w->code>=400)throw_("FileNotFound");else{obj*k=make("java/io/InputStream");k->data=w;r=(J)k;}}
  else if(!strcmp(n,"getErrorStream")){if(w->inn){obj*k=make("java/io/InputStream");k->data=w;r=(J)k;}}
  else if(!strcmp(n,"disconnect"));
  else DIE("HttpURLConnection.%s",n);}
 else if(IS("java/io/OutputStream","write")){net*w=o->data;obj*d=ok((obj*)v[0],n);w->out=realloc(w->out,w->outn+d->n+1);memcpy(w->out+w->outn,d->data,d->n);w->outn+=d->n;}
 else if(IS("java/io/OutputStream","close"));
 else if(IS("java/io/InputStream","read")){net*w=o->data;obj*d=ok((obj*)v[0],n);long k=w->inn-w->at;if(k>d->n)k=d->n;if(k>7000)k=7000;if(k==0&&w->live){static __thread char t[20000];k=read(w->live-1,t,d->n<20000?d->n:20000);if(k<=0){close(w->live-1);w->live=0;r=HI(-1);}else{memcpy(d->data,t,k);r=HI(k);}}else if(k==0){if(w->inn<w->want)throw_("unexpected end of stream");else r=HI(-1);}else{memcpy(d->data,w->in+w->at,k);w->at+=k;r=HI(k);}}
 else if(IS("java/util/TimeZone","getDefault"))r=(J)make("java/util/TimeZone");
 else if(IS("java/util/TimeZone","getOffset")){if(v[0]<1700000000000)DIE("time");r=HI(-3600000*5-1800000);}
 else if(IS(ACT,"startActivity"))printf("opens %s\n",(char*)ok((obj*)v[0],n)->data);
 else DIE("no %s.%s %s here",c,n,m->sig);
 SMASH();return r;}
static J NewObject(void*e,obj*c,mid*m,J*v){calm("new");if(strcmp(ok(c,"new")->data,m->cls)||strcmp(m->name,"<init>"))DIE("new");obj*o=make(m->cls);
 if(!strcmp(m->cls,"android/media/AudioTrack")){if(!strcmp(m->sig,"(IIIIIII)V")){if((int)v[0]!=3||(int)v[3]!=2||(int)v[5]!=1||(int)v[6]!=77)DIE("live AudioTrack");o->c=(int)v[1]*((int)v[2]==12?4:2);o->pos=(int)v[2]==12?4:2;o->n=(int)v[4];printf("live sound: %d a second, %d bytes\n",(int)v[1],(int)v[4]);}else{if((int)v[0]!=3||(int)v[1]!=44100||(int)v[2]!=4||(int)v[3]!=2||(int)v[5])DIE("AudioTrack");o->n=(int)v[4];}}
 if(!strncmp(m->cls,"android/media/audiofx/",22)){int k=!strcmp(m->cls+22,"LoudnessEnhancer")||!strcmp(m->cls+22,"Visualizer")?0:1;if(strstr(m->cls,"Builder")?memcmp((int[]){v[0],v[1],v[2],v[3],v[4],v[5],v[6],v[7],v[8]},(int[]){0,2,0,0,1,1,0,0,1},36):(int)v[k]!=77)DIE("session");if(getenv("NOFX")){throw_("no such effect");return 0;}}
 if(!strcmp(m->cls,"java/io/File")){char t[900];sprintf(t,"%s/%s",(char*)ok((obj*)v[0],"File")->data,(char*)ok((obj*)v[1],"File")->data);o->data=strdup(t);}
 if(!strcmp(m->cls,"java/io/FileOutputStream"))o->data=ok((obj*)v[0],"out")->data;
 if(!strcmp(m->cls,"android/widget/RemoteViews")){if(strcmp(ok((obj*)v[0],"views")->data,"com.example.app"))DIE("views");o->b=(int)v[1];}
 if(!strcmp(m->cls,"android/widget/FrameLayout$LayoutParams")){o->a=(int)v[0];o->b=(int)v[1];if((int)v[2]!=17)DIE("gravity");}
 if(!strcmp(m->cls,"android/text/StaticLayout"))o->data=strdup(ok((obj*)v[0],"words")->data);
 if(!strcmp(m->cls,"android/util/Rational"))o->a=(int)v[0]*1000L/(int)v[1];
 if(!strcmp(m->cls,"android/util/Size")){o->a=(int)v[0];if(v[0]!=v[1])DIE("size");}
 if(!strcmp(m->cls,"java/net/URL")){char*u=ok((obj*)v[0],"URL")->data;if(strncmp(u,"http",4)){throw_("no protocol");return 0;}o->data=strdup(u);}
 if(!strcmp(m->cls,"android/content/Intent")&&!strstr(m->sig,"Uri")){o->data=calloc(1,20000);if(strstr(m->sig,"Context")){if(v[0]!=(J)the_window||!strstr(ok((obj*)v[1],"Intent")->data,"app/perigree/"))DIE("Intent");sprintf(o->data,"%s ",strrchr(((obj*)v[1])->data,'/')+1);}else sprintf(o->data,"%s ",(char*)ok((obj*)v[0],"Intent")->data);SMASH();return(J)o;}
 if(!strcmp(m->cls,"android/app/Notification$Action$Builder"))note_down(o,"action",m->sig,v);
 if(!strcmp(m->cls,"android/app/Notification$Builder")){if((sdk>=26)!=!!strstr(m->sig,"String"))DIE("builder for another version");if(strstr(m->sig,"String"))ok((obj*)v[1],"Builder");}
 if(!strcmp(m->cls,"android/media/session/MediaSession")){ok((obj*)v[1],"MediaSession");}
 if(!strcmp(m->cls,"android/content/Intent")){if(strcmp(ok((obj*)v[0],"Intent")->data,"android.intent.action.VIEW"))DIE("Intent");o->data=strdup(ok((obj*)v[1],"Intent")->data);}
 SMASH();return(J)o;}
static J GetStaticObjectField(void*e,obj*c,mid*m){calm("static field");if(!strstr("ARGB_8888 PNG CENTER LEFT END CLAMP ALIGN_CENTER",m->name))DIE("static field");obj*o=make(m->cls);o->data=strdup(m->name);SMASH();return(J)o;}
static J GetObjectField(void*e,obj*o,mid*m){calm("object field");if(strcmp(ok(o,"field")->cls,m->cls)||strcmp(m->name,"nativeLibraryDir"))DIE("object field");char p[800];sprintf(p,"%s/../lib/arm64-v8a",apk_files);J r=text(p);SMASH();return r;}
static J SetStaticBoolean(void*e,obj*c,mid*m,int v){calm("ready");if(strcmp(m->name,"ready")||strcmp(m->cls,"app/perigree/Main"))DIE("ready");ready=v&255;SMASH();return 0;}
static J RegisterNatives(void*e,obj*c,void**t,int n){calm("natives");if(n!=1||strcmp(ok(c,"natives")->data,"app/perigree/Main")||strcmp(t[0],"tell")||strcmp(t[1],"(IJLjava/lang/Object;)V"))DIE("natives");tellfn=(J)t[2];SMASH();return HI(0);}
static void*DirectAddress(void*e,obj*o){return ok(o,"direct")->data;} static J DirectSize(void*e,obj*o){return ok(o,"direct")->n;}
static J GetObjectArrayElement(void*e,obj*a,int i){if(((obj*)a)->c==77&&!strcmp(((obj*)a)->cls,"[Landroid/media/Image$Plane;")){obj*k=make("android/media/Image$Plane");k->a=((obj*)a)->a;k->b=((obj*)a)->b;k->c=i;return (void*)k;}calm("item");if(i>=ok(a,"item")->n)DIE("index");J r=((J*)a->data)[i];SMASH();return r;}
static J GetStaticInt(void*e,obj*c,mid*m){calm("static number");if(strcmp(m->cls,"android/os/Build$VERSION")||strcmp(m->name,"SDK_INT")||strcmp(m->sig,"I"))DIE("static number");SMASH();return HI(sdk);}
static J ReleaseChars(void*e,obj*s,void*p){on();if(p!=ok(s,"chars")->data)DIE("chars");SMASH();return 0;}
static J GetVM(void*e,void**to);
static J none(){DIE("a Java function this test doesn't have");}
static void*env[240]; static void*vm[8]; static void**vmp=vm; void*the_vm=&vmp; static obj win={LIVE,"android/app/NativeActivity",2}; void*the_window=&win;
// What Android would do with one of the app's own classes; see dex.rs.
void java_tell(int what,J value,void*thing){if(!ready){puts("(nobody listens)");return;}((J(*)(void*,void*,J,J,void*))tellfn)(&mine,&main_class,HI(what),value,thing);}

static J GetVM(void*e,void**to){on();*to=the_vm;SMASH();return HI(0);}
static J Attach(void*v,void**e,void*x){if(v!=&vmp||attached)DIE("attach");attached=1;__sync_fetch_and_add(&threads,1);mine=env;*e=&mine;SMASH();return HI(0);}
static J Detach(void*v){on();if(nf||pending)DIE("left something behind");attached=0;__sync_fetch_and_add(&threads,-1);SMASH();return 0;}
__attribute__((constructor))static void fill(){if(getenv("GRANTED"))granted=may_notify=1;for(int i=0;i<240;i++)env[i]=none;for(int i=0;i<8;i++)vm[i]=none;vm[4]=Attach;vm[5]=Detach;env[15]=ExceptionOccurred;
 env[150]=GetStaticInt;env[170]=ReleaseChars;env[219]=GetVM;env[6]=FindClass;env[17]=ExceptionClear;env[19]=Push;env[20]=Pop;env[21]=NewGlobalRef;env[22]=DeleteGlobalRef;env[23]=DeleteLocalRef;env[30]=NewObject;env[31]=GetObjectClass;env[33]=GetMethodID;env[36]=env[39]=env[51]=env[54]=env[63]=env[116]=call;env[94]=env[144]=GetFieldID;env[145]=GetStaticObjectField;env[95]=GetObjectField;env[155]=SetStaticBoolean;env[215]=RegisterNatives;env[211]=put;env[100]=GetIntField;env[105]=env[109]=SetField;env[113]=GetStaticMethodID;env[164]=GetStringLength;env[167]=NewStringUTF;env[169]=GetStringUTFChars;env[24]=IsSameObject;env[143]=env[131]=env[116];env[48]=env[51];env[171]=GetArrayLength;env[172]=NewObjectArray;env[173]=GetObjectArrayElement;env[230]=DirectAddress;env[231]=DirectSize;env[174]=SetObjectArrayElement;env[176]=NewByteArray;env[178]=NewShortArray;env[179]=NewIntArray;env[200]=env[202]=env[203]=get;env[208]=env[210]=put;env[220]=GetStringRegion;env[228]=ExceptionCheck;}
void java_report(){printf("songs %d, tones %d, effects %d, buzzes %d, most things %d, threads %d, web %d, notes %d, awake %d, goes on %d\n",songs,tones,effects,buzzes,most,threads,asked,notes,awake,serves);}
void*java_env(){attached=1;mine=env;main_thread=pthread_self();return&mine;}
// The phone's keyboard types: 10 a text, 11 a word that isn't finished yet, 13 takes
// letters away, 14 a key by its number.
void java_types(int what,const char*s){nf=1;if(what==10||what==11){J t=text(s);((obj*)t)->local=2;java_tell(what,0,(void*)t);}else if(what==13)java_tell(13,atoi(s),0);else if(what==12)java_tell(12,0,0);else for(int up=0;up<2;up++){obj*k=make("android/view/KeyEvent");k->local=2;k->a=up;k->b=atoi(s);java_tell(14,0,k);}}
void java_news(int status){nf=1;obj*o=make("android/content/Intent");o->data=calloc(1,20);sprintf(o->data,"%d",status);java_tell(22,-1,o);}
// Someone picked a file, or didn't.
void java_radio(int well){obj*p=tuning;if(!p||p->a!=9){puts("(nothing tunes)");return;}p->a=well?3:-2;java_tell(well?24:25,-1,p);}
// What happens on the screen for a video: see the names below.
void java_stage(const char*what){attached=1;mine=env;nf=1;int a=0,b=0,c=0;char w[20]="",*k=strchr(what,':');snprintf(w,sizeof w,"%.*s",(int)(k?k-what:19),what);if(k)sscanf(k+1,"%d,%d,%d",&a,&b,&c);
 if(!strcmp(w,"open")){if(a){stage_w=a;stage_h=b;}theater=make("app/perigree/Theater");theater->local=2;java_tell(63,0,theater);java_tell(68,0,theater);}
 else if(!strcmp(w,"size")){stage_w=a;stage_h=b;}
 else if(!strcmp(w,"ready")){obj*p=make("android/media/MediaPlayer");p->a=a;p->b=b;p->n=4242;video_len=c;video_ready=1;video_at=now();java_tell(64,0,p);}
 else if(!strcmp(w,"end")){video_on=0;java_tell(65,0,theater);}
 else if(!strcmp(w,"fails"))java_tell(66,0,theater);
 else if(!strcmp(w,"hide"))java_tell(67,0,theater);
 else if(!strcmp(w,"show"))java_tell(68,0,theater);
 else if(!strcmp(w,"home"))java_tell(69,0,theater);
 else if(!strcmp(w,"small"))java_tell(70,a,theater);
 else if(!strcmp(w,"gone")){java_tell(71,0,theater);java_tell(26,0,0);}
 else if(!strcmp(w,"down")||!strcmp(w,"move")||!strcmp(w,"up")){obj*e=make("android/view/MotionEvent");e->a=w[0]=='d'?0:w[0]=='m'?2:1;java_tell(60,a,e);java_tell(61,b,e);}
 else if(!strcmp(w,"draw")){drawn=k?fopen(k+1,"w"):0;if(drawn)fprintf(drawn,"size\t%d\t%d\n",stage_w,stage_h);java_tell(62,0,make("android/graphics/Canvas"));if(drawn)fclose(drawn);drawn=0;}
 else DIE("no such thing: %s",what);}
// What the camera sees: a PGM picture, sideways as cameras are built in.
void java_sees(const char*path){FILE*f=fopen(path,"rb");int w,h;if(!f||fscanf(f,"P5 %d %d 255",&w,&h)!=2)DIE("no picture %s",path);fgetc(f);attached=1;mine=env;nf=1;if(w!=cam_w||h!=cam_h)DIE("camera size %d %d",cam_w,cam_h);obj*o=(obj*)arr("[B",w*h*3/2,1);fread(o->data,1,w*h,f);fclose(f);unsigned char*c=(unsigned char*)o->data+w*h;for(int y=0;y<h/2;y++)for(int x=0;x<w;x+=2){*c++=128+x*60/w;*c++=128-y*120/h;}if(cam!=2||!cam_wants)puts("(camera is off)");else java_tell(27,0,o);}
void java_snapped(){attached=1;mine=env;nf=1;obj*o=(obj*)arr("[B",1000,1);memset(o->data,7,1000);java_tell(28,-1,o);}
// Something was plugged in: its kind, as Android counts them.
void java_plugs(int kind){attached=1;mine=env;nf=1;obj*o=make("[Landroid/media/AudioDeviceInfo;");o->n=2;o->data=calloc(2,8);obj*a=make("android/media/AudioDeviceInfo"),*b=make("android/media/AudioDeviceInfo");a->a=15;b->a=kind;((obj**)o->data)[0]=a;((obj**)o->data)[1]=b;a->local=b->local=2;java_tell(35,-1,o);}
// Another app wants something: 30, or 32 the widget. 31 is a button for music.
void java_asks(int what,const char*t){attached=1;mine=env;nf=1;obj*o=what!=30&&what!=32?(obj*)text(t):make("android/content/Intent");if(what==30||what==32)o->data=strdup(t);java_tell(what,-1,o);}
// Android calls the class Face, and that calls the program: without a screen, and maybe before it runs.
void java_wakes(void*f,const char*t){attached=1;mine=env;nf=1;obj*o=make("android/content/Intent");o->data=strdup(t);((void(*)(void*,void*,void*,void*))f)(&mine,&main_class,the_window,o);}
void java_looked(int r){java_tell(23,r,0);}
void java_picked(int what,const char*path){attached=1;mine=env;nf=1;obj*o=0;if(path){o=make("android/content/Intent");o->data=strdup(path);}java_tell(what,path?-1:0,o);if(o&&o->local==1)DIE("the picked file wasn't kept");}
// ---- packed files, and the app's window, for native code ----
typedef struct{char*d;long n;}file;
J AAssetManager_open(void*m,const char*n,int how){if(m!=(void*)0x1234||how!=3)DIE("assets");char p[800];sprintf(p,"%s/%s",apk_files,n);FILE*f=fopen(p,"rb");if(!f){SMASH();return 0;}file*a=malloc(sizeof*a);fseek(f,0,2);a->n=ftell(f);rewind(f);a->d=malloc(a->n+1);fread(a->d,1,a->n,f);fclose(f);SMASH();return(J)a;}
J AAsset_getLength(file*a){J n=a->n;SMASH();return n;} J AAsset_getBuffer(file*a){J d=(J)a->d;SMASH();return d;} void AAsset_close(file*a){free(a->d);free(a);SMASH();}
void ANativeActivity_setWindowFlags(void*a,unsigned on_,unsigned off){printf("awake %s\n",on_==128&&!off?"on":off==128&&!on_?"off":"?");SMASH();}
void ANativeActivity_finish(void*a){puts("closes");SMASH();}
