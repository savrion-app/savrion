// Says when the window of Savrion on Linux shows and what its page tells, for speed.mjs. Only on a machine of GitHub: it isn't part of
// Savrion, and goes before the libraries of our own copy of the program with LD_PRELOAD. The functions of GTK and WebKit are asked for by
// their names, so this needs none of their headers.
//   SAVRION_METER=<file for the lines>  SAVRION_METER_PAGE=<script for the page>
#define _GNU_SOURCE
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

// Savrion lets the page use the microphone with this setting. With SAVRION_METER_NO_MIC it stays off, to see what it costs at the start.
void webkit_settings_set_enable_media_stream(void *settings, int on) {
  void (*own)(void *, int) = dlsym(RTLD_NEXT, "webkit_settings_set_enable_media_stream");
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
