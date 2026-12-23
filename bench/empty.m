// The zero line on a Mac: a window with nothing of Savrion in it, only WebKit and one page. It is called savrion too, so that meter.m finds it.
//   METER_SIZE=<width>x<height>  METER_HTML=<file>
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>

int main(void) {
  @autoreleasepool {
    int wide = 0, high = 0;
    const char *size = getenv("METER_SIZE"), *html = getenv("METER_HTML");
    if (size == NULL || html == NULL || sscanf(size, "%dx%d", &wide, &high) != 2) return 2;
    NSString *page = [NSString stringWithContentsOfFile:@(html) encoding:NSUTF8StringEncoding error:nil];
    if (page == nil) return 3;
    NSApplication *app = NSApplication.sharedApplication;
    app.activationPolicy = NSApplicationActivationPolicyRegular;
    NSRect box = NSMakeRect(0, 40, wide, high);
    NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable | NSWindowStyleMaskFullSizeContentView;
    NSWindow *window = [[NSWindow alloc] initWithContentRect:box styleMask:style backing:NSBackingStoreBuffered defer:NO];
    window.titlebarAppearsTransparent = YES;
    window.titleVisibility = NSWindowTitleHidden;
    window.backgroundColor = [NSColor colorWithSRGBRed:0x13 / 255.0 green:0x14 / 255.0 blue:0x16 / 255.0 alpha:1];
    WKWebViewConfiguration *how = [WKWebViewConfiguration new];
    how.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    WKWebView *view = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, wide, high) configuration:how];
    window.contentView = view;
    [view loadHTMLString:page baseURL:nil];
    [window makeKeyAndOrderFront:nil];
    [app run];
  }
  return 0;
}
