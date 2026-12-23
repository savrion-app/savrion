// Says what really happens when somebody drags a window: only for ui/test/e2e/mac-drag.mjs on a machine of GitHub. No build of Savrion
// has it. It goes into the program with mac-drive.m, and into the plain window of mac-hand.m, and changes nothing of what they do.
//   clang -fobjc-arc -dynamiclib -framework WebKit -framework AppKit -o drive.dylib ui/test/window/mac-drive.m ui/test/window/mac-watch.m
// With SAVRION_WATCH=<file> each of these is a line of JSON, with the time in milliseconds since 1970:
//   press, release   the program got the mouse from macOS: which view is there, and whether the program and the window were in front
//   web              the page of WebKit was given the press
//   order            somebody asked macOS to drag the window (performWindowDragWithEvent:), and with which event
//   put              the program itself gave the window another place
//   at               the window is in another place now
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <fcntl.h>
#import <objc/runtime.h>
#import <sys/time.h>
#import <unistd.h>

static int file = -1;

static double now(void) {
  struct timeval t;
  gettimeofday(&t, NULL);
  return (double)t.tv_sec * 1000.0 + (double)t.tv_usec / 1000.0;
}

static void say(NSString *what, NSDictionary *more) {
  NSMutableDictionary *all = [more mutableCopy];
  all[@"what"] = what;
  all[@"t"] = @(now());
  NSMutableData *line = [[NSJSONSerialization dataWithJSONObject:all options:0 error:nil] mutableCopy];
  [line appendBytes:"\n" length:1];
  (void)!write(file, line.bytes, line.length);
}

/// Another body for a method of this class itself. Gives the one from before.
static IMP hook(Class of, SEL name, IMP body) {
  Method m = class_getInstanceMethod(of, name);
  if (m == NULL) return NULL;
  IMP was = method_getImplementation(m);
  if (class_addMethod(of, name, body, method_getTypeEncoding(m))) return was;
  return method_setImplementation(m, body);
}

/// The place as the screen counts it: from the top left corner.
static NSArray *place(NSWindow *w) {
  NSRect f = w.frame;
  CGFloat high = NSScreen.screens.firstObject.frame.size.height;
  return @[ @(f.origin.x), @(high - f.origin.y - f.size.height), @(f.size.width), @(f.size.height) ];
}

static NSString *views(NSWindow *w, NSEvent *e) {
  NSView *top = w.contentView.superview ?: w.contentView;
  NSView *hit = [top hitTest:[top.superview ?: top convertPoint:e.locationInWindow fromView:nil]];
  NSMutableArray *names = [NSMutableArray array];
  for (NSView *v = hit; v != nil && names.count < 4; v = v.superview) [names addObject:NSStringFromClass(v.class)];
  return [names componentsJoinedByString:@" < "];
}

static void (*sendWas)(id, SEL, NSEvent *);
static void sendNow(NSApplication *app, SEL name, NSEvent *e) {
  if (e.type == NSEventTypeLeftMouseDown || e.type == NSEventTypeLeftMouseUp) {
    NSWindow *w = e.window;
    say(e.type == NSEventTypeLeftMouseDown ? @"press" : @"release", @{
      @"late" : @((NSProcessInfo.processInfo.systemUptime - e.timestamp) * 1000.0),
      @"active" : @(app.active),
      @"key" : @(w.keyWindow),
      @"clicks" : @(e.clickCount),
      @"view" : w != nil ? views(w, e) : @"no window",
    });
  }
  sendWas(app, name, e);
}

static void (*webWas)(id, SEL, NSEvent *);
static void webNow(WKWebView *page, SEL name, NSEvent *e) {
  say(@"web", @{});
  webWas(page, name, e);
}

static void (*orderWas)(id, SEL, NSEvent *);
static void orderNow(NSWindow *w, SEL name, NSEvent *e) {
  say(@"order", @{ @"event" : @(e.type), @"held" : @((NSEvent.pressedMouseButtons & 1) == 1), @"place" : place(w) });
  orderWas(w, name, e);
}

static void (*putWas)(id, SEL, NSPoint);
static void putNow(NSWindow *w, SEL name, NSPoint to) {
  putWas(w, name, to);
  say(@"put", @{ @"place" : place(w) });
}

__attribute__((constructor)) static void load(void) {
  @autoreleasepool {
    const char *to = getenv("SAVRION_WATCH");
    if (to == NULL) return;
    // The engine and other programs that this one starts don't write in it.
    unsetenv("SAVRION_WATCH");
    file = open(to, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (file < 0) return perror("watch");
    sendWas = (void (*)(id, SEL, NSEvent *))hook(NSApplication.class, @selector(sendEvent:), (IMP)sendNow);
    webWas = (void (*)(id, SEL, NSEvent *))hook(WKWebView.class, @selector(mouseDown:), (IMP)webNow);
    orderWas = (void (*)(id, SEL, NSEvent *))hook(NSWindow.class, @selector(performWindowDragWithEvent:), (IMP)orderNow);
    putWas = (void (*)(id, SEL, NSPoint))hook(NSWindow.class, @selector(setFrameOrigin:), (IMP)putNow);
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidMoveNotification
                                                    object:nil
                                                     queue:nil
                                                usingBlock:^(NSNotification *n) { say(@"at", @{ @"place" : place(n.object) }); }];
  }
}
