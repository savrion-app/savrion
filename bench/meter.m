// Says when the window of Savrion on a Mac shows and what its page tells, for speed.mjs. Only on a machine of GitHub: it isn't part of
// Savrion, and goes into our own unsigned copy of the program with DYLD_INSERT_LIBRARIES, as ui/test/window/mac-drive.m does.
//   SAVRION_METER=<file for the lines>  SAVRION_METER_PAGE=<script for the page>  SAVRION_METER_FRONT=<ms until it gets the focus>
//   SAVRION_METER_STORE=<UUID of what the page keeps>
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <objc/message.h>
#import <objc/runtime.h>
#import <string.h>
#import <time.h>

static FILE *out = NULL;
static NSString *script = nil;
static double front_after = 0;

static double now(void) {
  struct timespec t;
  clock_gettime(CLOCK_REALTIME, &t);
  return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}
static void put(NSString *line) {
  fprintf(out, "%s\n", line.UTF8String);
  fflush(out);
}

@interface SavrionMeter : NSObject <WKScriptMessageHandler>
@end
@implementation SavrionMeter
- (void)userContentController:(WKUserContentController *)from didReceiveScriptMessage:(WKScriptMessage *)message {
  if ([message.body isKindOfClass:NSString.class]) put(message.body);
}
@end

static int number(id of, NSString *name) {
  SEL ask = NSSelectorFromString(name);
  return of != nil && [of respondsToSelector:ask] ? ((int (*)(id, SEL))objc_msgSend)(of, ask) : 0;
}
static BOOL yes(id window, SEL name) { return YES; }

/// The ids of the parts of WebKit that draw this page, as WebKit itself says them, to check what speed.mjs finds from outside.
static void parts(WKWebView *page) {
  id store = page.configuration.websiteDataStore, pool = page.configuration.processPool;
  int net = number(store, @"_networkProcessIdentifier");
  put([NSString stringWithFormat:@"{\"parts\":{\"page\":%d,\"drawing\":%d,\"network\":%d}}", number(page, @"_webProcessIdentifier"), number(page, @"_gpuProcessIdentifier"), net ?: number(pool, @"_networkProcessIdentifier")]);
}

/// As mac-drive.m: macOS doesn't always give the focus to a program that nobody clicked on. Then only the page is told that it has it.
static void front(WKWebView *page) {
  NSWindow *window = page.window;
  [NSApp activateIgnoringOtherApps:YES];
  [window makeKeyAndOrderFront:nil];
  [window orderFrontRegardless];
  [window makeFirstResponder:page];
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 700 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
    BOOL real = window.isKeyWindow;
    if (!real) {
      Method was = class_getInstanceMethod(window.class, @selector(isKeyWindow));
      if (!class_addMethod(window.class, @selector(isKeyWindow), (IMP)yes, method_getTypeEncoding(was))) method_setImplementation(was, (IMP)yes);
      [NSNotificationCenter.defaultCenter postNotificationName:NSWindowDidBecomeKeyNotification object:window];
    }
    put([NSString stringWithFormat:@"{\"front\":\"%@\"}", real ? @"real" : @"told"]);
  });
}

typedef id (*Begin)(id, SEL, CGRect, WKWebViewConfiguration *);
static Begin begin = NULL;

static id begun(id view, SEL name, CGRect box, WKWebViewConfiguration *how) {
  static BOOL had = NO;
  if (had) return begin(view, name, box, how);
  had = YES;
  [how.userContentController addScriptMessageHandler:[SavrionMeter new] name:@"savrionMeter"];
  [how.userContentController addUserScript:[[WKUserScript alloc] initWithSource:script injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES]];
  // What a page keeps doesn't stand in the data folder on a Mac. Without this the old and the new version would read each other's.
  const char *store = getenv("SAVRION_METER_STORE");
  if (store != NULL) how.websiteDataStore = [WKWebsiteDataStore dataStoreForIdentifier:[[NSUUID alloc] initWithUUIDString:@(store)]];
  put([NSString stringWithFormat:@"{\"view\":%.1f}", now()]);
  WKWebView *page = begin(view, name, box, how);
  SEL covered = NSSelectorFromString(@"_setWindowOcclusionDetectionEnabled:");
  if ([page respondsToSelector:covered]) ((void (*)(id, SEL, BOOL))objc_msgSend)(page, covered, NO);
  __weak WKWebView *kept = page;
  NSTimer *timer = [NSTimer timerWithTimeInterval:0.004 repeats:YES block:^(NSTimer *t) {
    WKWebView *there = kept;
    if (there == nil || !there.window.isVisible) return;
    [t invalidate];
    put([NSString stringWithFormat:@"{\"shown\":%.1f}", now()]);
    if (front_after > 0) dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(front_after * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{ if (kept != nil) front(kept); });
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ if (kept != nil) parts(kept); });
  }];
  [NSRunLoop.mainRunLoop addTimer:timer forMode:NSRunLoopCommonModes];
  return page;
}

__attribute__((constructor)) static void load(void) {
  @autoreleasepool {
    const char *file = getenv("SAVRION_METER"), *page = getenv("SAVRION_METER_PAGE"), *wait = getenv("SAVRION_METER_FRONT");
    unsetenv("DYLD_INSERT_LIBRARIES");
    if (file == NULL || page == NULL || strcmp(getprogname(), "savrion") != 0) return;
    out = fopen(file, "a");
    script = [NSString stringWithContentsOfFile:@(page) encoding:NSUTF8StringEncoding error:nil];
    if (out == NULL || script == nil) return;
    front_after = wait != NULL ? atof(wait) : 0;
    put([NSString stringWithFormat:@"{\"loaded\":%.1f}", now()]);
    Method m = class_getInstanceMethod(WKWebView.class, @selector(initWithFrame:configuration:));
    begin = (Begin)method_getImplementation(m);
    method_setImplementation(m, (IMP)begun);
  }
}
