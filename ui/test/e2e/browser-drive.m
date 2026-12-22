// For the flows of the browser tab on a Mac of GitHub (browser.mjs), beside ui/test/window/mac-drive.m and in one library with it.
// It isn't part of Savrion and no build of Savrion has it. It finds the page in the browser tab, which is a view of its own above the
// interface, and does with it what a hand would do. It listens on the socket SAVRION_DRIVE_WEB, that only this user can reach: a line
// {"id":1,"do":"look"} for each question and a line back for each answer.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <objc/message.h>
#import <signal.h>
#import <sys/socket.h>
#import <sys/stat.h>
#import <sys/un.h>
#import <unistd.h>

/// Every page there ever was, for as long as something still holds it.
static NSHashTable<WKWebView *> *all = nil;

static void find(NSView *in, BOOL ours, NSMutableArray<WKWebView *> *found) {
  Class page = NSClassFromString(@"SavrionPage");
  if ([in isKindOfClass:WKWebView.class] && (page != nil && [in isKindOfClass:page]) == ours) [found addObject:(WKWebView *)in];
  for (NSView *one in in.subviews) find(one, ours, found);
}
static WKWebView *view(BOOL ours) {
  NSMutableArray<WKWebView *> *found = [NSMutableArray array];
  for (NSWindow *window in NSApp.windows) find(window.contentView, ours, found);
  if (ours) for (WKWebView *one in found) [all addObject:one];
  // The one that the user sees, when there are more.
  for (WKWebView *one in found) if (!one.hidden && one.frame.origin.x > -1000) return one;
  return found.lastObject;
}

static void answer(int to, NSNumber *number, id value, NSString *wrong) {
  NSMutableDictionary *said = [NSMutableDictionary dictionaryWithObject:number ?: @0 forKey:@"id"];
  if (value != nil) said[@"value"] = value;
  if (wrong != nil) said[@"wrong"] = wrong;
  NSMutableData *line = [[NSJSONSerialization dataWithJSONObject:said options:0 error:nil] mutableCopy];
  [line appendBytes:"\n" length:1];
  const char *at = line.bytes;
  for (size_t left = line.length; left > 0;) {
    ssize_t went = write(to, at, left);
    if (went <= 0) return;
    at += went;
    left -= (size_t)went;
  }
}

/// Where the page stands and what WebKit was told about it. Points, from the top left of the interface.
static NSDictionary *look(void) {
  WKWebView *page = view(YES), *app = view(NO);
  NSUInteger alive = all.allObjects.count;
  if (page == nil) return @{@"there": @NO, @"alive": @(alive)};
  NSRect at = [page.superview convertRect:page.frame toView:app];
  WKWebViewConfiguration *how = page.configuration;
  NSMutableArray *knows = [NSMutableArray array];
  for (NSString *scheme in @[@"ipc", @"tauri", @"pic", @"doc", @"savrion-file"]) if ([how urlSchemeHandlerForURLScheme:scheme] != nil) [knows addObject:scheme];
  NSUUID *store = nil, *main = nil;
  if (@available(macOS 14.0, *)) { store = how.websiteDataStore.identifier; main = app.configuration.websiteDataStore.identifier; }
  return @{
    @"there": @YES, @"alive": @(alive), @"hidden": @(page.hidden), @"above": @(page.superview.subviews.lastObject == page),
    @"x": @(at.origin.x), @"y": @(app.isFlipped ? at.origin.y : app.bounds.size.height - NSMaxY(at)), @"width": @(at.size.width), @"height": @(at.size.height), @"whole": @(app.bounds.size.width),
    @"knows": knows, @"stays": @(how.websiteDataStore.isPersistent), @"store": store.UUIDString ?: @"", @"main": main.UUIDString ?: @"",
    @"same": @(how.websiteDataStore == app.configuration.websiteDataStore), @"content": @(how.userContentController == app.configuration.userContentController),
    @"scripts": @(how.userContentController.userScripts.count),
  };
}

static NSEvent *mouse(WKWebView *page, NSEventType type, NSPoint at) {
  return [NSEvent mouseEventWithType:type location:at modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:page.window.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1];
}

static void does(int to, NSDictionary *asked) {
  NSNumber *number = asked[@"id"];
  NSString *what = asked[@"do"];
  if ([what isEqual:@"look"]) return answer(to, number, look(), nil);
  WKWebView *page = view(YES);
  if (page == nil) return answer(to, number, nil, @"there is no page in the tab");
  if ([what isEqual:@"click"]) {
    // A real click for WebKit: it gets the same event as from a hand. `x` and `y` are those of the page.
    NSPoint at = NSMakePoint([asked[@"x"] doubleValue] * page.pageZoom, [asked[@"y"] doubleValue] * page.pageZoom);
    if (!page.isFlipped) at.y = page.bounds.size.height - at.y;
    at = [page convertPoint:at toView:nil];
    [page.window makeFirstResponder:page];
    [page mouseDown:mouse(page, NSEventTypeLeftMouseDown, at)];
    [page mouseUp:mouse(page, NSEventTypeLeftMouseUp, at)];
    return answer(to, number, @YES, nil);
  }
  if ([what isEqual:@"key"]) {
    // Cmd with a letter, as the window gives it to what has the keyboard.
    NSString *key = asked[@"key"];
    [page.window makeFirstResponder:page];
    NSEvent *event = [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:NSEventModifierFlagCommand timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:page.window.windowNumber context:nil characters:key charactersIgnoringModifiers:key isARepeat:NO keyCode:[asked[@"code"] unsignedShortValue]];
    return answer(to, number, @([page performKeyEquivalent:event]), nil);
  }
  if ([what isEqual:@"kill"]) {
    // As when the page crashes: its own process ends at once.
    SEL name = NSSelectorFromString(@"_webProcessIdentifier");
    pid_t pid = [page respondsToSelector:name] ? ((pid_t (*)(id, SEL))objc_msgSend)(page, name) : 0;
    if (pid <= 0) return answer(to, number, nil, @"WebKit doesn't say which process the page has");
    return kill(pid, SIGKILL) == 0 ? answer(to, number, @(pid), nil) : answer(to, number, nil, @"the process of the page can't be ended");
  }
  if ([what isEqual:@"pretend"]) {
    // A camera and a microphone of WebKit itself, made for tests. The real ones are never asked for.
    SEL name = NSSelectorFromString(@"_setMockCaptureDevicesEnabled:");
    WKPreferences *how = page.configuration.preferences;
    if (![how respondsToSelector:name]) return answer(to, number, nil, @"WebKit has no pretend camera");
    ((void (*)(id, SEL, BOOL))objc_msgSend)(how, name, YES);
    return answer(to, number, @YES, nil);
  }
  answer(to, number, nil, [@"nobody knows how to " stringByAppendingString:what ?: @"?"]);
}

static void hear(int from) {
  NSMutableData *rest = [NSMutableData data];
  char part[4096];
  for (ssize_t came; (came = read(from, part, sizeof part)) > 0;) {
    [rest appendBytes:part length:(NSUInteger)came];
    for (NSRange end; (end = [rest rangeOfData:[NSData dataWithBytes:"\n" length:1] options:0 range:NSMakeRange(0, rest.length)]).location != NSNotFound;) {
      NSDictionary *asked = [NSJSONSerialization JSONObjectWithData:[rest subdataWithRange:NSMakeRange(0, end.location)] options:0 error:nil];
      [rest replaceBytesInRange:NSMakeRange(0, end.location + 1) withBytes:NULL length:0];
      if ([asked isKindOfClass:NSDictionary.class]) dispatch_async(dispatch_get_main_queue(), ^{ does(from, asked); });
    }
  }
  close(from);
}

__attribute__((constructor)) static void load(void) {
  @autoreleasepool {
    const char *place = getenv("SAVRION_DRIVE_WEB");
    if (place == NULL || strcmp(getprogname(), "savrion") != 0) return;
    struct sockaddr_un at = {.sun_family = AF_UNIX};
    if (strlcpy(at.sun_path, place, sizeof at.sun_path) >= sizeof at.sun_path) {
      fprintf(stderr, "browser-drive: the name of the socket is too long\n");
      return;
    }
    unsetenv("SAVRION_DRIVE_WEB");
    all = [NSHashTable weakObjectsHashTable];
    int door = socket(AF_UNIX, SOCK_STREAM, 0);
    mode_t was = umask(0077);
    int bound = bind(door, (struct sockaddr *)&at, sizeof at);
    umask(was);
    if (bound != 0 || listen(door, 4) != 0) {
      perror("browser-drive");
      return;
    }
    [NSThread detachNewThreadWithBlock:^{
      for (int one; (one = accept(door, NULL, NULL)) >= 0;) {
        int yes = 1;
        setsockopt(one, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes);
        [NSThread detachNewThreadWithBlock:^{ hear(one); }];
      }
    }];
  }
}
