// The zero line on Linux: a window with nothing of Savrion in it, only WebKitGTK with the settings that Tauri gives it (wry 0.58) and one
// page. It is called savrion too, so that meter.c finds it. speed.sh makes it without the headers of GTK and WebKit.
//   SAVRION_DATA=<folder>  METER_SIZE=<width>x<height>  METER_HTML=<file>
#include <stdio.h>
#include <stdlib.h>

void gtk_init(int *, char ***);
void *gtk_window_new(int);
void gtk_window_set_title(void *, const char *);
void gtk_window_set_decorated(void *, int);
void gtk_window_set_default_size(void *, int, int);
void gtk_container_add(void *, void *);
void gtk_widget_show_all(void *);
void gtk_widget_grab_focus(void *);
void gtk_main(void);
void *g_object_new(unsigned long, const char *, ...);
void *webkit_user_content_manager_new(void);
void *webkit_website_data_manager_new(const char *, ...);
void *webkit_web_context_new_with_website_data_manager(void *);
unsigned long webkit_web_view_get_type(void);
void *webkit_web_view_get_settings(void *);
void webkit_settings_set_enable_webgl(void *, int);
void webkit_settings_set_enable_webaudio(void *, int);
void webkit_settings_set_enable_page_cache(void *, int);
void webkit_web_view_set_background_color(void *, const double *);
void webkit_web_view_load_html(void *, const char *, const char *);

int main(int count, char **words) {
  const char *data = getenv("SAVRION_DATA"), *size = getenv("METER_SIZE"), *html = getenv("METER_HTML");
  int wide = 0, high = 0;
  if (data == NULL || size == NULL || html == NULL || sscanf(size, "%dx%d", &wide, &high) != 2) return 2;
  static char page[20000], folder[4096];
  FILE *from = fopen(html, "r");
  if (from == NULL) return 3;
  page[fread(page, 1, sizeof page - 1, from)] = 0;
  fclose(from);
  snprintf(folder, sizeof folder, "%s/webview", data);
  gtk_init(&count, &words);
  void *kept = webkit_website_data_manager_new("base-cache-directory", folder, "base-data-directory", folder, (char *)NULL);
  void *context = webkit_web_context_new_with_website_data_manager(kept);
  void *view = g_object_new(webkit_web_view_get_type(), "user-content-manager", webkit_user_content_manager_new(), "web-context", context, (char *)NULL);
  void *settings = webkit_web_view_get_settings(view);
  webkit_settings_set_enable_webgl(settings, 1);
  webkit_settings_set_enable_webaudio(settings, 1);
  webkit_settings_set_enable_page_cache(settings, 1);
  const double dark[4] = {0x13 / 255.0, 0x14 / 255.0, 0x16 / 255.0, 1};
  webkit_web_view_set_background_color(view, dark);
  void *window = gtk_window_new(0);
  gtk_window_set_title(window, "Savrion");
  gtk_window_set_decorated(window, 0);
  gtk_window_set_default_size(window, wide, high);
  gtk_container_add(window, view);
  webkit_web_view_load_html(view, page, NULL);
  gtk_widget_show_all(window);
  gtk_widget_grab_focus(view);
  gtk_main();
  return 0;
}
