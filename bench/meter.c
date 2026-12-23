// Says when the window of Savrion on Linux shows and what its page tells, for speed.mjs. Only on a machine of GitHub: it isn't part of
// Savrion, and goes before the libraries of our own copy of the program with LD_PRELOAD. The functions of GTK and WebKit are asked for by
// their names, so this needs none of their headers.
//   SAVRION_METER=<file for the lines>  SAVRION_METER_PAGE=<script for the page>
#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static FILE *out = NULL;
static char *script = NULL;

static double now(void) {
  struct timespec t;
  clock_gettime(CLOCK_REALTIME, &t);
  return (double)t.tv_sec * 1e3 + (double)t.tv_nsec / 1e6;
}
static void *named(const char *name) {
  void *at = dlsym(RTLD_DEFAULT, name);
  if (at == NULL) fprintf(stderr, "meter: there is no %s\n", name);
  return at;
}

// The first time that something happened on the thread of the window.
static void once(const char *what, int *had) {
  if (*had || out == NULL) return;
  *had = 1;
  fprintf(out, "{\"%s\":%.1f}\n", what, now());
  fflush(out);
}
// How long each part of Savrion ran until now, and how long it was ready to run but had to wait for a processor. In ms, all threads together.
static void used(void) {
  static const char *names[] = {"savrion", "savrion-engine", "WebKitWebProces", "WebKitNetworkPr"}, *said[] = {"window", "engine", "page", "network"};
  double ran[4] = {0}, waited[4] = {0};
  DIR *all = opendir("/proc");
  for (struct dirent *one; all != NULL && (one = readdir(all)) != NULL;) {
    char path[600], name[64] = "";
    if (one->d_name[0] < '0' || one->d_name[0] > '9') continue;
    snprintf(path, sizeof path, "/proc/%.20s/comm", one->d_name);
    FILE *f = fopen(path, "r");
    if (f == NULL) continue;
    if (fgets(name, sizeof name, f) == NULL) name[0] = 0;
    fclose(f);
    name[strcspn(name, "\n")] = 0;
    int which = 0;
    while (which < 4 && strcmp(name, names[which]) != 0) which++;
    if (which == 4 && strncmp(name, "savrion-engine", 14) == 0) which = 1;
    if (which == 4) continue;
    snprintf(path, sizeof path, "/proc/%.20s/task", one->d_name);
    DIR *threads = opendir(path);
    for (struct dirent *t; threads != NULL && (t = readdir(threads)) != NULL;) {
      double a = 0, b = 0;
      if (t->d_name[0] == '.') continue;
      snprintf(path, sizeof path, "/proc/%.20s/task/%.20s/schedstat", one->d_name, t->d_name);
      f = fopen(path, "r");
      if (f == NULL) continue;
      if (fscanf(f, "%lf %lf", &a, &b) == 2) ran[which] += a / 1e6, waited[which] += b / 1e6;
      fclose(f);
    }
    if (threads != NULL) closedir(threads);
  }
  if (all != NULL) closedir(all);
  if (out == NULL) return;
  fprintf(out, "{\"used\":{");
  for (int i = 0; i < 4; i++) fprintf(out, "%s\"%s\":[%.2f,%.2f]", i ? "," : "", said[i], ran[i], waited[i]);
  fprintf(out, "}}\n");
  fflush(out);
}
// The window asks for the page, and gives it.
void webkit_web_view_load_uri(void *view, const char *uri) {
  static int had = 0;
  void (*own)(void *, const char *) = dlsym(RTLD_NEXT, "webkit_web_view_load_uri");
  once("asked", &had);
  if (own != NULL) own(view, uri);
}
void webkit_uri_scheme_request_finish_with_response(void *request, void *response) {
  static int had = 0;
  void (*own)(void *, void *) = dlsym(RTLD_NEXT, "webkit_uri_scheme_request_finish_with_response");
  if (!had && getenv("SAVRION_METER_LATE") != NULL) used();
  once("given", &had);
  if (own != NULL) own(request, response);
}
// How long the thread of the window was busy at a stretch: this wants to run every 2 ms, before all else. It's told once, after 3 seconds.
static double late[24][2], last = 0, began = 0;
static int lates = 0;
static int beat(void *data) {
  (void)data;
  double t = now();
  if (last > 0 && t - last > 6 && lates < 24) {
    late[lates][0] = last;
    late[lates++][1] = t - last;
  }
  last = t;
  if (began == 0) began = t;
  if (t - began < 3000) return 1;
  fprintf(out, "{\"late\":[");
  for (int i = 0; i < lates; i++) fprintf(out, "%s[%.1f,%.1f]", i ? "," : "", late[i][0], late[i][1]);
  fprintf(out, "]}\n");
  fflush(out);
  return 0;
}

// Savrion lets the page use the microphone with this setting. With SAVRION_METER_NO_MIC it stays off, to see what it costs at the start.
void webkit_settings_set_enable_media_stream(void *settings, int on) {
  static int had = 0;
  void (*own)(void *, int) = dlsym(RTLD_NEXT, "webkit_settings_set_enable_media_stream");
  once("mic", &had);
  if (getenv("SAVRION_METER_NO_MIC") != NULL) {
    fprintf(stderr, "meter: the microphone stays off\n");
    return;
  }
  if (own != NULL) own(settings, on);
}

static void heard(void *manager, void *result, void *data) {
  (void)manager;
  (void)data;
  void *(*value)(void *) = named("webkit_javascript_result_get_js_value");
  char *(*text)(void *) = named("jsc_value_to_string");
  if (value == NULL || text == NULL) return;
  char *line = text(value(result));
  fprintf(out, "%s\n", line);
  fflush(out);
  free(line);
}

struct list {
  void *data;
  struct list *next;
  struct list *prev;
};
static int look(void *data) {
  (void)data;
  struct list *(*all)(void) = named("gtk_window_list_toplevels");
  int (*mapped)(void *) = named("gtk_widget_get_mapped");
  void (*clear)(struct list *) = named("g_list_free");
  if (all == NULL || mapped == NULL || clear == NULL) return 0;
  struct list *first = all();
  int shown = 0;
  for (struct list *one = first; one != NULL; one = one->next) shown |= mapped(one->data);
  clear(first);
  if (!shown) return 1;
  fprintf(out, "{\"shown\":%.1f}\n", now());
  fflush(out);
  return 0;
}

void *webkit_user_content_manager_new(void) {
  static int had = 0;
  void *(*real)(void) = dlsym(RTLD_NEXT, "webkit_user_content_manager_new");
  if (real == NULL) {
    fprintf(stderr, "meter: WebKit has no manager\n");
    abort();
  }
  void *manager = real();
  if (out == NULL || script == NULL || had) return manager;
  had = 1;
  int (*hears)(void *, const char *) = named("webkit_user_content_manager_register_script_message_handler");
  unsigned long (*on)(void *, const char *, void (*)(void *, void *, void *), void *, void *, int) = named("g_signal_connect_data");
  void *(*makes)(const char *, int, int, const char *const *, const char *const *) = named("webkit_user_script_new");
  void (*add)(void *, void *) = named("webkit_user_content_manager_add_script");
  unsigned (*every)(unsigned, int (*)(void *), void *) = named("g_timeout_add");
  if (hears == NULL || on == NULL || makes == NULL || add == NULL || every == NULL) return manager;
  on(manager, "script-message-received::savrionMeter", heard, NULL, NULL, 0);
  hears(manager, "savrionMeter");
  // Only the top frame, at the start of the document.
  add(manager, makes(script, 1, 0, NULL, NULL));
  every(4, look, NULL);
  if (getenv("SAVRION_METER_LATE") != NULL) {
    unsigned (*first)(int, unsigned, int (*)(void *), void *, void *) = named("g_timeout_add_full");
    if (first != NULL) first(-100, 2, beat, NULL, NULL);
  }
  fprintf(out, "{\"view\":%.1f}\n", now());
  fflush(out);
  return manager;
}

__attribute__((constructor)) static void load(void) {
  const char *file = getenv("SAVRION_METER"), *page = getenv("SAVRION_METER_PAGE");
  unsetenv("LD_PRELOAD");
  if (file == NULL || page == NULL || strcmp(program_invocation_short_name, "savrion") != 0) return;
  FILE *from = fopen(page, "r");
  if (from == NULL) return;
  fseek(from, 0, SEEK_END);
  long size = ftell(from);
  rewind(from);
  script = calloc(1, (size_t)size + 1);
  if (script == NULL || fread(script, 1, (size_t)size, from) != (size_t)size) return;
  fclose(from);
  out = fopen(file, "a");
  if (out == NULL) return;
  fprintf(out, "{\"loaded\":%.1f}\n", now());
  fflush(out);
}
