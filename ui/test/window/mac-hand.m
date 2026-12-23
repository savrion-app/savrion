// A real mouse for ui/test/e2e/mac-drag.mjs on a Mac of GitHub, and a plain window to compare with. Never on the computer of a person: it
// takes the mouse.
//   clang -fobjc-arc -framework AppKit -framework WebKit -o hand ui/test/window/mac-hand.m ui/test/window/mac-watch.m
//   hand plain <title> <x> <y> <width> <height>   an empty window of AppKit with its own title bar, until it's ended
//   hand drags <file.json>                        what the file says; a line of JSON for each drag
//   hand click <x> <y>                            one click there
//   hand where <pid>                              where its window is: x, y, width, height, and whether it's the front one
// The mouse goes into the system where the one of a person does (kCGHIDEventTap), so every program gets it the same way.
#import <AppKit/AppKit.h>
#import <sys/time.h>
#import <unistd.h>

static double now(void) {
  struct timeval t;
  gettimeofday(&t, NULL);
  return (double)t.tv_sec * 1000.0 + (double)t.tv_usec / 1000.0;
}
static void rest(double ms) {
  if (ms > 0) usleep((useconds_t)(ms * 1000.0));
}

static void mouse(CGEventType what, CGPoint at) {
  CGEventRef e = CGEventCreateMouseEvent(NULL, what, at, kCGMouseButtonLeft);
  CGEventSetIntegerValueField(e, kCGMouseEventClickState, 1);
  CGEventPost(kCGHIDEventTap, e);
  CFRelease(e);
}

/// The ordinary windows on the screen, the front one first.
static NSArray<NSDictionary *> *windows(void) {
  NSArray *all = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
  return [all filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSDictionary *w, id _) {
                return [w[(__bridge id)kCGWindowLayer] intValue] == 0 && [w[(__bridge id)kCGWindowBounds][@"Height"] intValue] > 60;
              }]];
}
static BOOL placeOf(int pid, CGRect *to) {
  for (NSDictionary *w in windows())
    if ([w[(__bridge id)kCGWindowOwnerPID] intValue] == pid) return CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)w[(__bridge id)kCGWindowBounds], to);
  return NO;
}
static int inFront(void) { return [windows().firstObject[(__bridge id)kCGWindowOwnerPID] intValue]; }

static void click(CGPoint at) {
  mouse(kCGEventMouseMoved, at);
  rest(60);
  mouse(kCGEventLeftMouseDown, at);
  rest(40);
  mouse(kCGEventLeftMouseUp, at);
}

/// With a click, as a person does it. Somewhere quiet in the window: `calm`, from its top left corner.
static BOOL bring(int pid, NSArray *calm) {
  for (int i = 0; i < 4; i++) {
    CGRect r;
    if (inFront() == pid && i > 0) return YES;
    if (!placeOf(pid, &r)) return NO;
    click(CGPointMake(r.origin.x + [calm[0] doubleValue], r.origin.y + [calm[1] doubleValue]));
    for (double t = now(); now() - t < 1000 && inFront() != pid;) rest(20);
    // Longer than a double click takes, so that the drag is never a second click.
    rest(600);
  }
  return inFront() == pid;
}

static int drags(NSString *path) {
  NSDictionary *how = [NSJSONSerialization JSONObjectWithData:[NSData dataWithContentsOfFile:path] options:0 error:nil];
  int pid = [how[@"pid"] intValue], other = [how[@"other"] intValue];
  NSArray *calm = how[@"calm"], *otherCalm = how[@"otherCalm"];
  for (NSDictionary *one in how[@"drags"]) {
    @autoreleasepool {
      BOOL front = [one[@"front"] boolValue];
      BOOL ready = bring(front ? pid : other, front ? calm : otherCalm);
      CGRect from, to;
      if (!placeOf(pid, &from)) {
        fprintf(stderr, "hand: the window is gone\n");
        return 1;
      }
      // There and back, so that it stays on the screen. Never up against the menu bar.
      double dx = from.origin.x <= 70 ? 80 : -80, dy = from.origin.y <= 50 ? 40 : -40;
      CGPoint at = CGPointMake(from.origin.x + [one[@"at"][0] doubleValue], from.origin.y + [one[@"at"][1] doubleValue]);
      int steps = [one[@"steps"] intValue];
      double hold = [one[@"hold"] doubleValue], each = [one[@"each"] doubleValue];
      mouse(kCGEventMouseMoved, at);
      rest(120);
      BOOL wasFront = inFront() == pid;
      double down = now();
      mouse(kCGEventLeftMouseDown, at);
      rest(hold);
      for (int i = 1; i <= steps; i++) {
        mouse(kCGEventLeftMouseDragged, CGPointMake(at.x + dx * i / steps, at.y + dy * i / steps));
        rest(each);
      }
      rest(hold);
      mouse(kCGEventLeftMouseUp, CGPointMake(at.x + dx, at.y + dy));
      double up = now();
      // Until it stays where it is.
      rest(500);
      placeOf(pid, &to);
      for (CGRect last = CGRectNull; !CGRectEqualToRect(last, to) && now() - up < 3000;) {
        last = to;
        rest(100);
        placeOf(pid, &to);
      }
      NSDictionary *said = @{
        @"id" : one[@"id"], @"ready" : @(ready), @"front" : @(wasFront), @"frontAfter" : @(inFront() == pid), @"down" : @(down), @"up" : @(up),
        @"from" : @[ @(from.origin.x), @(from.origin.y) ], @"to" : @[ @(to.origin.x), @(to.origin.y) ], @"mouse" : @[ @(dx), @(dy) ],
        @"size" : @[ @(from.size.width), @(from.size.height), @(to.size.width), @(to.size.height) ],
      };
      NSData *line = [NSJSONSerialization dataWithJSONObject:said options:0 error:nil];
      printf("%.*s\n", (int)line.length, (const char *)line.bytes);
      fflush(stdout);
    }
  }
  return 0;
}

static int plain(NSString *title, CGFloat x, CGFloat y, CGFloat wide, CGFloat high) {
  NSApplication *app = NSApplication.sharedApplication;
  [app setActivationPolicy:NSApplicationActivationPolicyRegular];
  CGFloat screen = NSScreen.screens.firstObject.frame.size.height;
  static NSWindow *w;
  w = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, wide, high)
                                  styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                    backing:NSBackingStoreBuffered
                                      defer:NO];
  w.title = title;
  [w setFrameTopLeftPoint:NSMakePoint(x, screen - y)];
  [w makeKeyAndOrderFront:nil];
  [app activateIgnoringOtherApps:YES];
  [app run];
  return 0;
}

int main(int count, char **said) {
  @autoreleasepool {
    NSArray<NSString *> *all = NSProcessInfo.processInfo.arguments;
    NSString *what = count > 1 ? all[1] : @"";
    if ([what isEqual:@"plain"] && count == 7) return plain(all[2], all[3].doubleValue, all[4].doubleValue, all[5].doubleValue, all[6].doubleValue);
    if (!CGPreflightPostEventAccess()) fprintf(stderr, "hand: macOS says that this program may not move the mouse\n");
    if ([what isEqual:@"drags"] && count == 3) return drags(all[2]);
    if ([what isEqual:@"click"] && count == 4) {
      click(CGPointMake(all[2].doubleValue, all[3].doubleValue));
      return 0;
    }
    if ([what isEqual:@"where"] && count == 3) {
      CGRect r;
      if (!placeOf(all[2].intValue, &r)) return 1;
      printf("[%g,%g,%g,%g,%s]\n", r.origin.x, r.origin.y, r.size.width, r.size.height, inFront() == all[2].intValue ? "true" : "false");
      return 0;
    }
    fprintf(stderr, "hand plain <title> <x> <y> <width> <height> | drags <file.json> | click <x> <y> | where <pid>\n");
    return 2;
  }
}
