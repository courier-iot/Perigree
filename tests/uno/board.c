// dtr.c lets a pretend port have the wire that restarts it: LD_PRELOAD=./dtr.so. HAND, START, LOSE,
// DROP and HOLE make it harder: restarts by hand every so many seconds, a slow start, 1 letter in so many
// lost on the way in or on the way out, and 32 at once.
// A whole Uno at a pretend port, with the loader that real ones have. It runs as fast as a real one.
// board loader.hex linkname [silent]
#include <simavr/sim_avr.h>
#include <simavr/sim_hex.h>
#include <simavr/avr_uart.h>
#include <simavr/avr_ioport.h>
#include <pty.h>
#include <sys/stat.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <termios.h>
#include <time.h>
static avr_t*a; static int fd; static unsigned char in[65536]; static int ih,it,go=1;
static int dead,lost;static long seen;static double now(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec/1e9;}
static void out(avr_irq_t*i,uint32_t v,void*p){if(getenv("DROP")&&rand()%atoi(getenv("DROP"))==0)return;unsigned char c=v;if(getenv("LOG"))fprintf(stderr,"out %x at pc %x cyc %ld\n",v,a->pc,(long)a->cycle);if(write(fd,&c,1)<0){}}
static void xon(avr_irq_t*i,uint32_t v,void*p){go=1;}
static void xoff(avr_irq_t*i,uint32_t v,void*p){go=0;}
int main(int n,char**v){ srand(getenv("SEED")?atoi(getenv("SEED")):1); char name[99]; int s; struct termios t; openpty(&fd,&s,name,0,0); tcgetattr(s,&t); cfmakeraw(&t); tcsetattr(s,0,&t); fcntl(fd,F_SETFL,O_NONBLOCK); unlink(v[2]); if(symlink(name,v[2])){}
  a=avr_make_mcu_by_name("atmega328p"); avr_init(a); a->frequency=16000000; a->log=0; memset(a->flash,0xff,32768);
  uint32_t z,b; uint8_t*h=read_ihex_file(v[1],&z,&b); memcpy(a->flash+b,h,z); a->codeend=a->flashend; a->reset_pc=0x7e00; a->pc=0x7e00;
  uint32_t f=0; avr_ioctl(a,AVR_IOCTL_UART_GET_FLAGS('0'),&f); f&=~(AVR_UART_FLAG_STDIO|AVR_UART_FLAG_POLL_SLEEP); avr_ioctl(a,AVR_IOCTL_UART_SET_FLAGS('0'),&f);
  avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUTPUT),out,0);
  avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUT_XON),xon,0); avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUT_XOFF),xoff,0);
  avr_uart_t*u=0; for(avr_io_t*p=a->io_port;p;p=p->next)if(!strcmp(p->kind,"uart"))u=(avr_uart_t*)p;
  avr_irq_t*rx=avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_INPUT); double t0=now(),last=0; uint64_t c0=a->cycle,nextb=0;
  for(;;){ double w=now(); unsigned char q[4096]; int k=read(fd,q,sizeof q);
    { static double hand;struct stat q2; if(getenv("HAND")&&w-hand>atof(getenv("HAND"))){hand=w;seen=-1;} long size=stat("/tmp/uno/dtr",&q2)?0:q2.st_size; if(getenv("HAND")&&seen!=-1)size=seen; if(size!=seen){seen=size;fprintf(stderr,"reset\n");avr_reset(a);a->pc=0x7e00;a->data[0x54]=2;ih=it=0;dead=0;nextb=0;c0=a->cycle;t0=w+(getenv("START")?atof(getenv("START")):.065);} }
    if(k>0&&getenv("HOLE")&&rand()%atoi(getenv("HOLE"))==0)k=k>32?k-32:0; for(int i=0;i<k;i++)if(!getenv("LOSE")||rand()%atoi(getenv("LOSE")))in[ih++&65535]=q[i];
    uint64_t goal=w<t0?0:c0+(w-t0)*16e6; if(w<t0)it=ih; while(!dead&&a->cycle<goal){ if(it!=ih&&a->cycle>=nextb){ if(!(a->data[0xc1]&16)||((u->input.write-u->input.read)&63)>=3){it++;lost++;nextb=a->cycle+1389;continue;}if(getenv("LOG"))fprintf(stderr,"in %x pc %x cyc %ld\n",in[it&65535],a->pc,(long)a->cycle);avr_raise_irq(rx,in[it++&65535]);nextb=a->cycle+1389;} int st=avr_run(a); if(st==cpu_Crashed||st==cpu_Done){dead=1;break;} if(st==cpu_Sleeping)break; }
    usleep(300); } }
