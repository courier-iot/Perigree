// A whole Uno at a pretend port, with the loader that real ones have. It runs as fast as a real one.
// board loader.hex linkname [silent]
#include <simavr/sim_avr.h>
#include <simavr/sim_hex.h>
#include <simavr/avr_uart.h>
#include <simavr/avr_ioport.h>
#include <pty.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <termios.h>
#include <time.h>
static avr_t*a; static int fd; static unsigned char in[65536]; static int ih,it,go=1;
static int dead;static double now(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec/1e9;}
static void out(avr_irq_t*i,uint32_t v,void*p){unsigned char c=v;if(getenv("LOG"))fprintf(stderr,"out %x at pc %x cyc %ld\n",v,a->pc,(long)a->cycle);if(write(fd,&c,1)<0){}}
static void xon(avr_irq_t*i,uint32_t v,void*p){go=1;}
static void xoff(avr_irq_t*i,uint32_t v,void*p){go=0;}
int main(int n,char**v){ char name[99]; int s; struct termios t; openpty(&fd,&s,name,0,0); tcgetattr(s,&t); cfmakeraw(&t); tcsetattr(s,0,&t); fcntl(fd,F_SETFL,O_NONBLOCK); unlink(v[2]); if(symlink(name,v[2])){}
  a=avr_make_mcu_by_name("atmega328p"); avr_init(a); a->frequency=16000000; a->log=0; memset(a->flash,0xff,32768);
  uint32_t z,b; uint8_t*h=read_ihex_file(v[1],&z,&b); memcpy(a->flash+b,h,z); a->codeend=a->flashend; a->reset_pc=0x7e00; a->pc=0x7e00;
  uint32_t f=0; avr_ioctl(a,AVR_IOCTL_UART_GET_FLAGS('0'),&f); f&=~(AVR_UART_FLAG_STDIO|AVR_UART_FLAG_POLL_SLEEP); avr_ioctl(a,AVR_IOCTL_UART_SET_FLAGS('0'),&f);
  avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUTPUT),out,0);
  avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUT_XON),xon,0); avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUT_XOFF),xoff,0);
  avr_irq_t*rx=avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_INPUT); double t0=now(),last=0; uint64_t c0=a->cycle,nextb=0;
  for(;;){ double w=now(); unsigned char q[4096]; int k=read(fd,q,sizeof q);
    if(k>0){ // Restart, as the wire does when someone begins to talk
      if((dead||a->pc<0x7e00)&&k>=2&&q[0]==0x30&&q[1]==0x20&&w-last>.05){avr_reset(a);a->pc=0x7e00;a->data[0x54]=2;ih=it=0;k=0;dead=0;go=1;nextb=0;c0=a->cycle;t0=now();fprintf(stderr,"reset\n");}
      last=w; if(n<4)for(int i=0;i<k;i++)in[ih++&65535]=q[i]; }
    uint64_t goal=c0+(w-t0)*16e6; while(!dead&&a->cycle<goal){ if(it!=ih&&go&&a->cycle>=nextb){if(getenv("LOG"))fprintf(stderr,"in %x pc %x cyc %ld\n",in[it&65535],a->pc,(long)a->cycle);avr_raise_irq(rx,in[it++&65535]);nextb=a->cycle+1389;} int st=avr_run(a); if(st==cpu_Crashed||st==cpu_Done){dead=1;break;} if(st==cpu_Sleeping)break; }
    usleep(300); } }
