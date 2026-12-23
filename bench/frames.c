// Counts from outside how often something new is drawn on the screen of Xvfb, where only the window that is measured draws.
//   frames <seconds>   gives {"events": n, "frames": n, "first_gaps_ms": [...], "areas": {"wide x high": n}}
// The X server says it itself (DAMAGE). What comes within 5 ms counts as one frame.
#include <X11/Xlib.h>
#include <X11/extensions/Xdamage.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }
enum { KINDS = 40, GAPS = 60 };

int main(int argc, char **argv) {
  double end = now() + (argc > 1 ? atof(argv[1]) : 10) * 1e3, last = -1e9, gaps[GAPS];
  Display *x = XOpenDisplay(NULL);
  int first, error, events = 0, frames = 0, kinds = 0, noted = 0, wide[KINDS], high[KINDS], times[KINDS], more = 0;
  if (!x || !XDamageQueryExtension(x, &first, &error)) { fprintf(stderr, "no screen, or it can't tell what is drawn\n"); return 1; }
  XDamageCreate(x, DefaultRootWindow(x), XDamageReportRawRectangles);
  XSync(x, False);
  for (;;) {
    while (XPending(x)) {
      XEvent e; XNextEvent(x, &e);
      if (e.type != first + XDamageNotify) continue;
      XDamageNotifyEvent *d = (XDamageNotifyEvent *)&e; double t = now(); int i = 0;
      events++;
      if (t - last > 5) { if (frames && noted < GAPS) gaps[noted++] = t - last; frames++; }
      last = t;
      while (i < kinds && (wide[i] != d->area.width || high[i] != d->area.height)) i++;
      if (i < kinds) times[i]++; else if (kinds < KINDS) { wide[i] = d->area.width; high[i] = d->area.height; times[i] = 1; kinds++; } else more++;
    }
    double left = end - now(); if (left <= 0) break;
    struct pollfd p = { ConnectionNumber(x), POLLIN, 0 }; poll(&p, 1, (int)left + 1);
  }
  printf("{\"events\":%d,\"frames\":%d,\"first_gaps_ms\":[", events, frames);
  for (int i = 0; i < noted; i++) printf("%s%.0f", i ? "," : "", gaps[i]);
  printf("],\"areas\":{");
  for (int i = 0; i < kinds; i++) printf("%s\"%dx%d\":%d", i ? "," : "", wide[i], high[i], times[i]);
  printf("},\"other_areas\":%d}\n", more);
  return 0;
}
