// For the tests of the real window on a machine of GitHub (webkit.mjs). It isn't part of Savrion and no build of Savrion has it.
// WKWebView can't be driven from outside, so the test starts its own unsigned copy of the program with this library in it:
//   clang -fobjc-arc -dynamiclib -framework WebKit -framework AppKit -o drive.dylib ui/test/window/mac-drive.m
//   DYLD_INSERT_LIBRARIES=drive.dylib SAVRION_DRIVE=<socket> savrion --fake
// It listens on a socket that only this user can reach. A line {"id":1,"do":"run","code":"return 1","frame":"doc:"} runs in the page,
// or in the frame whose address has these words, {"id":2,"do":"shot","file":"a.png"} draws the page, and {"id":3,"do":"front"} gives
// the window the focus. {"id":4,"do":"press","text":"x"} is that key as the window gets it from a keyboard. Each gets a line back.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <objc/message.h>
#import <objc/runtime.h>
#import <sys/socket.h>
#import <sys/stat.h>
#import <sys/un.h>
#import <string.h>
#import <unistd.h>

static __weak WKWebView *page = nil;
static NSMutableArray<WKFrameInfo *> *frames = nil;

/// Every frame says that it's there, from a world of its own: no page can see or change that.
@interface SavrionTestFrames : NSObject <WKScriptMessageHandler>
@end
@implementation SavrionTestFrames
- (void)userContentController:(WKUserContentController *)from didReceiveScriptMessage:(WKScriptMessage *)message {
  if (page != nil && message.webView == page && !message.frameInfo.isMainFrame) [frames addObject:message.frameInfo];
}
@end

static void answer(int to, NSNumber *number, NSString *value, NSString *wrong) {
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

static NSString *words(NSError *error) {
  NSString *said = error.userInfo[@"WKJavaScriptExceptionMessage"];
  return said ?: error.localizedDescription ?: @"it didn't work";
}

static void run(int to, NSNumber *number, NSDictionary *asked) {
  WKFrameInfo *in = nil;
  NSString *frame = asked[@"frame"];
  if (frame != nil) {
    for (WKFrameInfo *one in frames.reverseObjectEnumerator) {
      if ([one.request.URL.absoluteString containsString:frame]) {
        in = one;
        break;
      }
    }
    if (in == nil) return answer(to, number, nil, [@"no frame at " stringByAppendingString:frame]);
  }
  [page callAsyncJavaScript:asked[@"code"] ?: @"" arguments:@{} inFrame:in inContentWorld:WKContentWorld.pageWorld
          completionHandler:^(id value, NSError *error) {
            if (error != nil) return answer(to, number, nil, words(error));
            answer(to, number, [value isKindOfClass:NSString.class] ? value : nil, nil);
          }];
}

static void draw(int to, NSNumber *number, NSString *file) {
  [page takeSnapshotWithConfiguration:nil
                    completionHandler:^(NSImage *image, NSError *error) {
                      if (image == nil) return answer(to, number, nil, words(error));
                      NSBitmapImageRep *drawn = [NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
                      // The colours as the page names them, and not those of this screen.
                      drawn = [drawn bitmapImageRepByConvertingToColorSpace:NSColorSpace.sRGBColorSpace renderingIntent:NSColorRenderingIntentDefault] ?: drawn;
                      NSData *png = [drawn representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                      BOOL there = [png writeToFile:file atomically:YES];
                      answer(to, number, there ? file : nil, there ? nil : @"the picture can't be written");
                    }];
}

static BOOL yes(id window, SEL name) { return YES; }

/// The window as it is for a user who works in it. A program that nobody clicked on doesn't always get the focus from macOS. Then only
/// the page is told that it has it, because WebKit asks the window for that.
static void front(int to, NSNumber *number) {
  NSWindow *window = page.window;
  if (window == nil) return answer(to, number, nil, @"the page has no window");
  // Nothing of the runner that comes to stand over it may stop the page from drawing.
  SEL covered = NSSelectorFromString(@"_setWindowOcclusionDetectionEnabled:");
  if ([page respondsToSelector:covered]) ((void (*)(id, SEL, BOOL))objc_msgSend)(page, covered, NO);
  [NSApp activateIgnoringOtherApps:YES];
  [window makeKeyAndOrderFront:nil];
  [window orderFrontRegardless];
  [window makeFirstResponder:page];
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 700 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
    if (window.isKeyWindow) return answer(to, number, @"real", nil);
    Method was = class_getInstanceMethod(window.class, @selector(isKeyWindow));
    if (!class_addMethod(window.class, @selector(isKeyWindow), (IMP)yes, method_getTypeEncoding(was))) method_setImplementation(was, (IMP)yes);
    [NSNotificationCenter.defaultCenter postNotificationName:NSWindowDidBecomeKeyNotification object:window];
    answer(to, number, @"told", nil);
  });
}

/// One key, down and up, the way a real one comes in: through the window, the text system of macOS and WebKit.
static void press(int to, NSNumber *number, NSString *text) {
  NSWindow *window = page.window;
  if (window == nil || text.length == 0) return answer(to, number, nil, @"there is nothing to press");
  if (window.firstResponder != page) [window makeFirstResponder:page];
  for (NSNumber *type in @[ @(NSEventTypeKeyDown), @(NSEventTypeKeyUp) ]) {
    [window sendEvent:[NSEvent keyEventWithType:type.unsignedIntegerValue location:NSZeroPoint modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime
                                   windowNumber:window.windowNumber context:nil characters:text charactersIgnoringModifiers:text isARepeat:NO keyCode:7]];
  }
  answer(to, number, @"pressed", nil);
}

static void hear(int from) {
  NSMutableData *rest = [NSMutableData data];
  char part[65536];
  for (ssize_t came; (came = read(from, part, sizeof part)) > 0;) {
    [rest appendBytes:part length:(NSUInteger)came];
    for (NSRange end; (end = [rest rangeOfData:[NSData dataWithBytes:"\n" length:1] options:0 range:NSMakeRange(0, rest.length)]).location != NSNotFound;) {
      NSDictionary *asked = [NSJSONSerialization JSONObjectWithData:[rest subdataWithRange:NSMakeRange(0, end.location)] options:0 error:nil];
      [rest replaceBytesInRange:NSMakeRange(0, end.location + 1) withBytes:NULL length:0];
      if (![asked isKindOfClass:NSDictionary.class]) continue;
      dispatch_async(dispatch_get_main_queue(), ^{
        if (page == nil) return answer(from, asked[@"id"], nil, @"there is no page");
        if ([asked[@"do"] isEqual:@"shot"]) return draw(from, asked[@"id"], asked[@"file"]);
        if ([asked[@"do"] isEqual:@"front"]) return front(from, asked[@"id"]);
        if ([asked[@"do"] isEqual:@"press"]) return press(from, asked[@"id"], asked[@"text"]);
        run(from, asked[@"id"], asked);
      });
    }
  }
  close(from);
}

static void listenAt(NSString *place) {
  struct sockaddr_un at = {.sun_family = AF_UNIX};
  if (strlcpy(at.sun_path, place.fileSystemRepresentation, sizeof at.sun_path) >= sizeof at.sun_path) {
    fprintf(stderr, "drive: the name of the socket is too long\n");
    return;
  }
  int door = socket(AF_UNIX, SOCK_STREAM, 0);
  mode_t was = umask(0077);
  int bound = bind(door, (struct sockaddr *)&at, sizeof at);
  umask(was);
  if (bound != 0 || listen(door, 4) != 0) {
    perror("drive");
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

typedef id (*Begin)(id, SEL, CGRect, WKWebViewConfiguration *);
static Begin begin = NULL;

/// Only of the first page, the main window.
static id begun(id view, SEL name, CGRect box, WKWebViewConfiguration *how) {
  static BOOL had = NO;
  if (had) return begin(view, name, box, how);
  had = YES;
  WKContentWorld *own = [WKContentWorld worldWithName:@"savrion-test"];
  [how.userContentController addScriptMessageHandler:[SavrionTestFrames new] contentWorld:own name:@"savrionTest"];
  [how.userContentController addUserScript:[[WKUserScript alloc] initWithSource:@"webkit.messageHandlers.savrionTest.postMessage(1)"
                                                                  injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                                               forMainFrameOnly:NO
                                                                 inContentWorld:own]];
  // On a Mac what a page keeps doesn't stand in the data folder of the app, so without this every test would see the drafts of
  // the one before.
  const char *store = getenv("SAVRION_DRIVE_STORE");
  if (store != NULL) how.websiteDataStore = [WKWebsiteDataStore dataStoreForIdentifier:[[NSUUID alloc] initWithUUIDString:@(store)]];
  // A microphone of WebKit itself, made for tests. The real one is never asked for.
  SEL pretend = NSSelectorFromString(@"_setMockCaptureDevicesEnabled:");
  if (getenv("SAVRION_DRIVE_MICROPHONE") != NULL && [how.preferences respondsToSelector:pretend]) {
    ((void (*)(id, SEL, BOOL))objc_msgSend)(how.preferences, pretend, YES);
  }
  WKWebView *made = begin(view, name, box, how);
  page = made;
  NSString *place = NSProcessInfo.processInfo.environment[@"SAVRION_DRIVE_AT"];
  listenAt(place);
  return made;
}

__attribute__((constructor)) static void load(void) {
  @autoreleasepool {
    const char *place = getenv("SAVRION_DRIVE");
    // What this program starts, such as the engine, has nothing to do with it.
    unsetenv("DYLD_INSERT_LIBRARIES");
    if (place == NULL || strcmp(getprogname(), "savrion") != 0) return;
    setenv("SAVRION_DRIVE_AT", place, 1);
    unsetenv("SAVRION_DRIVE");
    frames = [NSMutableArray array];
    Method m = class_getInstanceMethod(WKWebView.class, @selector(initWithFrame:configuration:));
    begin = (Begin)method_getImplementation(m);
    method_setImplementation(m, (IMP)begun);
  }
}
