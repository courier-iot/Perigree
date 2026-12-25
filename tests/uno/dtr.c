// Lets a pretend port have the wire that restarts a board: notes each time it goes down.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdarg.h>
#include <stdio.h>
int ioctl(int fd,unsigned long what,...){va_list l;va_start(l,what);void*p=va_arg(l,void*);va_end(l);
  if(what==0x5418){static int old=1;int now=(*(int*)p&2)!=0;if(now&&!old){FILE*f=fopen("/tmp/uno/dtr","a");fputc('x',f);fclose(f);}old=now;return 0;}
  static int(*real)(int,unsigned long,void*);if(!real)real=dlsym(RTLD_NEXT,"ioctl");return real(fd,what,p);}
