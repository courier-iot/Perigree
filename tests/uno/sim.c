// Runs a program for an Uno in simavr: shows what it says, and with -v what its pins do.
// uno.hex [-t seconds] [-v] [-p pin=0/1@time ...] [-a channel=millivolts], and parts as parts.h says
#include <simavr/sim_avr.h>
#include <simavr/sim_hex.h>
#include <simavr/avr_ioport.h>
#include <simavr/avr_uart.h>
#include <simavr/avr_adc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static avr_t*a; static int verbose;
#include "parts.h"
static void say(avr_irq_t*i,uint32_t v,void*p){putchar(v);if(v=='\n')fflush(stdout);}
static void pin(avr_irq_t*i,uint32_t v,void*p){if(verbose)printf("<%.4f ms: pin %ld %s>\n",a->cycle/16000.0,(long)p,v?"high":"low");}
int main(int n,char**v){
  double most=60; struct{int pin,on;double at;int done;}ev[64]; int ne=0; int keep=0;
  a=avr_make_mcu_by_name("atmega328p"); avr_init(a); a->frequency=16000000; a->avcc=a->vcc=a->aref=5000; a->log=0;
  uint32_t size,start; uint8_t*b=read_ihex_file(v[1],&size,&start); memcpy(a->flash+start,b,size); a->codeend=a->flashend;
  for(int i=0;i<20;i++){int port=i<8?'D':i<14?'B':'C',k=i<8?i:i<14?i-8:i-14;avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_IOPORT_GETIRQ(port),k),pin,(void*)(long)i);}
  uint32_t f=0; avr_ioctl(a,AVR_IOCTL_UART_GET_FLAGS('0'),&f); f&=~AVR_UART_FLAG_STDIO; f&=~AVR_UART_FLAG_POLL_SLEEP; avr_ioctl(a,AVR_IOCTL_UART_SET_FLAGS('0'),&f);
  avr_irq_register_notify(avr_io_getirq(a,AVR_IOCTL_UART_GETIRQ('0'),UART_IRQ_OUTPUT),say,0);
  for(int i=2;i<n;i++){ if(!strcmp(v[i],"-t"))most=atof(v[++i]); else if(!strcmp(v[i],"-v"))verbose=1; else if(!strcmp(v[i],"-k"))keep=1; else if(!strcmp(v[i],"-s"))add_part(v[++i]); else if(!strcmp(v[i],"-r"))add_button(v[++i]);
    else if(!strcmp(v[i],"-p")){sscanf(v[++i],"%d=%d@%lf",&ev[ne].pin,&ev[ne].on,&ev[ne].at);ev[ne++].done=0;}
    else if(!strcmp(v[i],"-a")){int c,mv;sscanf(v[++i],"%d=%d",&c,&mv);avr_raise_irq(avr_io_getirq(a,AVR_IOCTL_ADC_GETIRQ,c),mv);} }
  uint64_t end=most*16e6; int st;
  static char*names[65536]; if(getenv("TRACE")){FILE*f=fopen(getenv("TRACE"),"r");char q[200];unsigned p;while(fscanf(f,"%x %199[^\n]",&p,q)==2)names[p]=strdup(q);}
  while(a->cycle<end){ if(names[a->pc]){int sp=a->data[0x5d]|a->data[0x5e]<<8;fprintf(stderr,"%s sp=%x X=%02x%02x A=",names[a->pc],sp,a->data[27],a->data[26]);for(int j=25;j>17;j--)fprintf(stderr,"%02x",a->data[j]);fprintf(stderr,"\n");}
    for(int i=0;i<ne;i++)if(!ev[i].done&&a->cycle>=ev[i].at*16e6){ev[i].done=1;int q=ev[i].pin;avr_raise_irq(avr_io_getirq(a,AVR_IOCTL_IOPORT_GETIRQ(q<8?'D':q<14?'B':'C'),q<8?q:q<14?q-8:q-14),ev[i].on);}
    st=avr_run(a); look_parts();
    if(st==cpu_Crashed){printf("CRASHED at %#x\n",a->pc);return 3;}
    if(st==cpu_Done)break;
    if(st==cpu_Sleeping&&!keep)break;
  }
  show_parts(); fflush(stdout); fprintf(stderr,"[%.3f s, stack %#x]\n",a->cycle/16e6,a->data[0x5d]|a->data[0x5e]<<8); return 0; }
