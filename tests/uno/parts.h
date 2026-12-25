// Pretend parts at the pins of a simulated Uno, as strict as the papers of the real ones: they pull a wire
// down or let it go, look at how long everything takes, and complain on the error output.
//   -s display@18,19  an SSD1306; sh1106@18,19 the other kind; its picture shows at the end as text
//   -s motion@18,19   an MPU6050    -s ds3231@18,19  a clock      -s ds1302@7,6,5  the one with three wires
//   -s air@7=23.4,45  a DHT11; big@7=-3.4,45.6 a DHT22             -s probe@7=-10.5  a DS18B20
//   -s echo@7,8=123   an HC-SR04 that is so many centimeters from something
//   -r 11=69@1.5      a button of a remote control at 1.5 seconds; -r 11=again@1.6 while it is held
#include <math.h>
typedef struct part { char kind[12]; int pin[3]; double a,b; uint64_t since[3],edge[3]; int was[3];
  int state,bit,byte,out,reg,num,n,more,told; uint8_t mem[160]; uint64_t until; uint64_t wave[140]; int waves,wat; } part;
static part parts[8]; static int nparts; static uint8_t pulled[20], ram[8][132], lights, turned, mode, pend; static int page, col, orders[3], norder;
static uint8_t seen_port[6]={255,255,255,255,255,255}; static struct{int pin,button;double at;int done;}rc[16]; static int nrc;
static uint64_t us(double n){return (uint64_t)(n*16);}
static void complain(const char*w,double n){static int c;if(c++<20)fprintf(stderr,"PART: %s (%.1f)\n",w,n);}
static int place(int pin){return pin<8?0x29:pin<14?0x23:0x26;}
static int bitof(int pin){return pin<8?pin:pin<14?pin-8:pin-14;}
static int sends(int p){return a->data[place(p)+1]>>bitof(p)&1;}
static int port(int p){return a->data[place(p)+2]>>bitof(p)&1;}
static int level(int p){if(sends(p)){if(port(p)&&pulled[p])complain("both push against each other at pin",p);if(port(p))return 1;return 0;}return !pulled[p];}
static void settle(int p){int l=level(p);if(!sends(p)){uint8_t*d=a->data+place(p);*d=(*d&~(1<<bitof(p)))|l<<bitof(p);}}
static void pull(int p,int down){pulled[p]=down;settle(p);}

static void order(uint8_t b,int sh){ // what a display is told
  if(pend){ pend=0; return; }
  if(b>=0xB0&&b<=0xB7)page=b&7; else if(b<16)col=(col&0xF0)|b; else if(b<32)col=(col&15)|(b&15)<<4;
  else if(b==0xAE)lights=0; else if(b==0xAF)lights=1; else if(b==0xA0||b==0xA1)turned=(turned&2)|(b&1); else if(b==0xC0||b==0xC8)turned=(turned&1)|(b==0xC8)*2;
  else if(b==0xA4||b==0xA6||(b==0x2E&&!sh)||(b>=0x40&&b<0x80)||(sh&&b>=0x30&&b<0x34)){}
  else if(strchr("\x81\xD5\xA8\xD3\xDA\xD9\xDB\x20\x8D\xAD",b)){ if(b==0x8D&&sh)complain("an SH1106 has no such order",b); pend=b; }
  else complain("the display doesn't know order",b); }
static int number_of(part*p){return !strcmp(p->kind,"display")||!strcmp(p->kind,"sh1106")?0x3C:0x68;}
static void takes(part*p,int first){int shows=number_of(p)==0x3C,sh=*p->kind=='s';
  if(first){ if(shows)mode=p->byte; else p->reg=p->byte; return; }
  if(shows){ if(mode==0)order(p->byte,sh); else if(mode==0x40){ if(col<132)ram[page][col]=p->byte; col++; if(!sh&&col>127)col=0; } else complain("no such way to begin",mode); }
  else p->mem[p->reg++&127]=p->byte; }
static int gives(part*p){ if(number_of(p)==0x3C)return (*p->kind=='s'?8:3)|(lights?0:64); return p->mem[p->reg++&127]; }

static void two_wires(part*p){ int d=level(p->pin[0]),c=level(p->pin[1]); uint64_t t=a->cycle;
  int dw=p->was[0],cw=p->was[1]; p->was[0]=d;p->was[1]=c; double low=number_of(p)==0x3C?1.3:4.7,high=number_of(p)==0x3C?0.6:4.0; if(*p->kind=='m')low=1.3,high=0.6;
  if(cw&&c&&d!=dw){ if(!d){p->state=1;p->bit=0;p->n=-1;p->out=0;p->told=0;}else{p->state=0;} pull(p->pin[0],0); return; }
  if(c&&!cw){ double w=(t-p->edge[1])/16.0; if(p->state&&w<low)complain("the beat is low too shortly",w); p->edge[1]=t;
    if(p->state==1&&p->bit<8){p->byte=(p->byte<<1|d)&255;p->bit++;} else if(p->state==2){if(p->bit==8)p->more=!d;p->bit++;} return; }
  if(c||!cw)return;
  double w=(t-p->edge[1])/16.0; if(p->state&&p->edge[1]&&w<high)complain("the beat is high too shortly",w); p->edge[1]=t;
  if(p->state==1){
    if(p->told){p->told=0;p->bit=0;pull(p->pin[0],0);if(p->out){p->state=2;p->byte=gives(p);pull(p->pin[0],!(p->byte>>7&1));}}
    else if(p->bit==8){ if(p->n<0){if(p->byte>>1!=number_of(p)){p->state=0;return;}p->out=p->byte&1;}else takes(p,p->n==0); p->n++; p->told=1; pull(p->pin[0],1); } }
  else if(p->state==2){
    if(p->bit<8)pull(p->pin[0],!(p->byte>>(7-p->bit)&1)); else if(p->bit==8)pull(p->pin[0],0);
    else {p->bit=0;if(p->more){p->byte=gives(p);pull(p->pin[0],!(p->byte>>7&1));}else p->state=0;} }
}
static void wave(part*p,double*w,int n){uint64_t t=a->cycle;p->waves=n;p->wat=0;for(int i=0;i<n;i++)p->wave[i]=t+=us(w[i]);}
static void airy(part*p){ int l=sends(p->pin[0])&&!port(p->pin[0]); if(l==p->was[0])return; p->was[0]=l; if(l){p->edge[0]=a->cycle;return;}
  double ms=(a->cycle-p->edge[0])/16e3; if(ms<18||ms>30){complain("the air sensor needs 18 to 30 ms to wake",ms);return;}
  if(p->since[1]&&a->cycle-p->since[1]<(*p->kind=='b'?32000000u:16000000u))complain("asked again too soon",0); p->since[1]=a->cycle;
  int v[5]; if(*p->kind=='b'){int h=lround(p->b*10),c=lround(fabs(p->a)*10);v[0]=h>>8;v[1]=h&255;v[2]=c>>8|(p->a<0?128:0);v[3]=c&255;}else{v[0]=p->b;v[1]=0;v[2]=fabs(p->a);v[3]=(int)lround(fabs(p->a)*10)%10|(p->a<0?128:0);}
  v[4]=(v[0]+v[1]+v[2]+v[3])&255; double w[90];int n=0; w[n++]=30;w[n++]=80;w[n++]=80; for(int i=0;i<40;i++){w[n++]=50+i%3*4;w[n++]=v[i/8]>>(7-i%8)&1?70+i%2*4:24+i%5;} w[n++]=50; wave(p,w,n); }
static int crc8(uint8_t*b,int n){int c=0;for(int i=0;i<n;i++)for(int k=0;k<8;k++){int m=(c^b[i]>>k)&1;c>>=1;if(m)c^=0x8C;}return c;}
static void probe(part*p){ int l=sends(p->pin[0])&&!port(p->pin[0]); uint64_t t=a->cycle; if(l==p->was[0])return; p->was[0]=l;
  if(l){ if(p->edge[0]&&t-p->since[0]<us(1))complain("no pause between two bits",(t-p->since[0])/16.0); p->edge[0]=t; if(p->state==2){int b=p->mem[p->bit/8]>>(p->bit%8)&1;p->bit++;if(!b){pull(p->pin[0],1);double w[]={28};p->was[1]=1;wave(p,w,1);}if(p->bit==72)p->state=0;}
    else if(p->state==3&&t<p->until){pull(p->pin[0],1);double w[]={28};p->was[1]=1;wave(p,w,1);} return; }
  double w=(t-p->edge[0])/16.0; p->since[0]=t;
  if(w>=480){double v[]={30,120};p->was[1]=0;wave(p,v,2);p->state=1;p->bit=0;p->byte=0;return;}
  if(w>15&&w<60||w>120)complain("neither a short nor a long bit",w);
  if(p->state==1){p->byte|=(w<=15)<<p->bit++; if(p->bit==8){p->bit=0;int b=p->byte;p->byte=0; if(b==0x44){p->state=3;p->until=t+us(600000);} else if(b==0xBE){int v=lround(p->a*16);p->mem[0]=v;p->mem[1]=v>>8;p->mem[2]=75;p->mem[3]=70;p->mem[4]=127;p->mem[5]=255;p->mem[6]=12;p->mem[7]=16;p->mem[8]=crc8(p->mem,8);p->state=2;} else if(b!=0xCC)complain("the thermometer doesn't know order",b);}} }
static void echoes(part*p){int l=sends(p->pin[0])&&port(p->pin[0]);if(l==p->was[0])return;p->was[0]=l;if(l){p->edge[0]=a->cycle;return;}double w=(a->cycle-p->edge[0])/16.0;if(w<10){if(w>0)complain("the ping is too short",w);return;}if(p->a>400)return;double v[]={450,p->a/0.0343*2/2*2};wave(p,v,2);}
static int two(int n){return n/10<<4|n%10;}
static void three(part*p){int c=level(p->pin[1]),r=sends(p->pin[2])&&port(p->pin[2]);int cw=p->was[1],rw=p->was[2];p->was[1]=c;p->was[2]=r;
  if(!r){if(rw){pulled[p->pin[0]]=0;settle(p->pin[0]);}p->state=0;p->bit=0;p->byte=0;p->n=-1;return;} if(!rw&&c)complain("the beat has to be low first",0);
  if(c&&!cw&&p->state==0){p->byte|=level(p->pin[0])<<p->bit++;if(p->bit==8){p->bit=0;if(p->n<0){p->reg=p->byte;p->n=0;if(p->byte&1){p->state=1;p->byte=p->mem[p->n++];}else p->byte=0;}
      else{if(p->reg==0xBE){if(!(p->mem[7]&128))p->mem[p->n]=p->byte;}else if(p->reg==0x8E)p->mem[7]=p->byte;p->n++;p->byte=0;}}}
  else if(!c&&cw&&p->state==1){if(sends(p->pin[0]))complain("the data wire isn't free",0);pull(p->pin[0],!(p->byte>>p->bit&1));if(++p->bit==8){p->bit=0;p->byte=p->mem[p->n++&7];}} }

static void add_part(char*s){part*p=&parts[nparts++];sscanf(s,"%11[a-z0-9]@%d,%d,%d",p->kind,p->pin,p->pin+1,p->pin+2);char*v=strchr(s,'=');if(v)sscanf(v+1,"%lf,%lf",&p->a,&p->b);p->was[0]=p->was[1]=!strcmp(p->kind,"display")||!strcmp(p->kind,"sh1106")||!strcmp(p->kind,"motion")||!strcmp(p->kind,"ds3231");
  if(!strcmp(p->kind,"motion")){p->mem[107]=64;int v[]={8192,-16384,16384,0,1310,-131,13100};for(int i=0;i<7;i++){p->mem[59+i*2]=v[i]>>8;p->mem[60+i*2]=v[i];}}
  int now[]={two(57),two(59),two(23),4,two(31),two(12),two(26)}; if(!strcmp(p->kind,"ds3231"))for(int i=0;i<7;i++)p->mem[i]=now[i]; if(!strcmp(p->kind,"ds1302")){int o[]={0,1,2,4,5,3,6};for(int i=0;i<7;i++)p->mem[i]=now[o[i]];p->mem[7]=128;} if(!strcmp(p->kind,"echo"))pulled[p->pin[1]]=1; memset(ram,0xA5,sizeof ram); }
static void add_button(char*s){char b[20];sscanf(s,"%d=%19[a-z0-9]@%lf",&rc[nrc].pin,b,&rc[nrc].at);rc[nrc].button=*b=='a'?-1:atoi(b);nrc++;}
static void look_parts(void){ static int began; if(!nparts&&!nrc)return; if(!began){began=1;for(int p=0;p<20;p++)settle(p);}
  uint8_t now[6]={a->data[0x24],a->data[0x25],a->data[0x27],a->data[0x28],a->data[0x2a],a->data[0x2b]}; int moved=memcmp(now,seen_port,6); memcpy(seen_port,now,6);
  if(moved)for(int p=2;p<20;p++)settle(p);
  for(int i=0;i<nparts;i++){part*p=parts+i; if(p->wat<p->waves&&a->cycle>=p->wave[p->wat]){ int e=!strcmp(p->kind,"echo"); int w=p->pin[e]; if(e)pull(w,p->wat==1); else if(!strcmp(p->kind,"probe"))pull(w,!p->was[1]&&p->wat==0); else pull(w,p->wat%2==(0)); p->wat++; }
    if(!moved)continue; switch(*p->kind){case'a':case'b':airy(p);break;case'p':probe(p);break;case'e':echoes(p);break;case'd':if(!strcmp(p->kind,"ds1302")){three(p);break;} default:two_wires(p);} }
  static part ir; for(int i=0;i<nrc;i++)if(!rc[i].done&&a->cycle>=rc[i].at*16e6){rc[i].done=1;double w[70];int n=0;w[n++]=0;w[n++]=9000;if(rc[i].button<0)w[n++]=2250;else{w[n++]=4500;int b=rc[i].button;uint32_t c=b>255?(uint32_t)b<<16|0xFF00:0xFF00u|(uint32_t)b<<16|(uint32_t)(255-b)<<24;for(int k=0;k<32;k++){w[n++]=560;w[n++]=c>>k&1?1690:560;}}w[n++]=560;ir.pin[0]=rc[i].pin;wave(&ir,w,n);}
  if(ir.wat<ir.waves&&a->cycle>=ir.wave[ir.wat]){pull(ir.pin[0],ir.wat%2==0);ir.wat++;} }
static void show_parts(void){for(int i=0;i<nparts;i++)if(number_of(parts+i)==0x3C&&parts[i].kind[0]!='a'){int off=*parts[i].kind=='s'?2:0;printf("[display %s]\n",lights?"on":"off");for(int y=0;y<64;y+=2){char l[129];for(int x=0;x<128;x++){int up=0,dn=0;for(int k=0;k<2;k++){int yy=y+k,xx=x;int v=ram[yy/8][xx+off]>>(yy%8)&1;if(k)dn=v;else up=v;}l[x]=up&&dn?'#':up?'"':dn?'.':' ';}int n=128;while(n&&l[n-1]==' ')n--;printf("%.*s\n",n,l);}}}
