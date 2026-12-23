// Every process of a Mac, one on a line, for speed.mjs: id, parent, who asked for it, footprint in bytes, processor time in ns, bytes read
// from the disk, times it woke the processor, and its program. With sudo it also says those of the system, such as WindowServer.
// The parts of WebKit are started by the system, so their parent is 1. Who asked for them isn't in the headers of Apple.
#include <dlfcn.h>
#include <libproc.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/proc_info.h>
#include <sys/resource.h>

int main(void) {
  mach_timebase_info_data_t base;
  mach_timebase_info(&base);
  int (*asked)(int) = (int (*)(int))dlsym(RTLD_DEFAULT, "responsibility_get_pid_responsible_for_pid");
  static int ids[20000];
  int n = proc_listallpids(ids, sizeof ids);
  for (int i = 0; i < n; i++) {
    struct proc_bsdinfo it;
    struct rusage_info_v2 used = {0};
    char path[PROC_PIDPATHINFO_MAXSIZE] = "";
    if (ids[i] <= 0 || proc_pidinfo(ids[i], PROC_PIDTBSDINFO, 0, &it, sizeof it) != (int)sizeof it) continue;
    if (proc_pid_rusage(ids[i], RUSAGE_INFO_V2, (rusage_info_t *)&used) != 0) continue;
    if (proc_pidpath(ids[i], path, sizeof path) <= 0) snprintf(path, sizeof path, "%s", it.pbi_name[0] ? it.pbi_name : it.pbi_comm);
    unsigned long long cpu = (unsigned long long)((__uint128_t)(used.ri_user_time + used.ri_system_time) * base.numer / base.denom);
    printf("%d\t%u\t%d\t%llu\t%llu\t%llu\t%llu\t%s\n", ids[i], it.pbi_ppid, asked ? asked(ids[i]) : 0, used.ri_phys_footprint, cpu, used.ri_diskio_bytesread,
           used.ri_pkg_idle_wkups + used.ri_interrupt_wkups, path);
  }
  return 0;
}
