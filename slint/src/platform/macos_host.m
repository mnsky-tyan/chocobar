// macos_host.m - thin Objective-C AppKit bridge for Slint's MinimalSoftwareWindow.
//
// Keeps Objective-C message sends cleanly type-checked by clang (-fobjc-arc) while
// Rust owns all rendering, UI state, timers, and layout.
// Panel flags match the verified macOS probe (macos/probe/probe.m):
//   - NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
//   - NSStatusWindowLevel + CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle
//   - opaque = NO, clearColor, hasShadow = NO, hidesOnDeactivate = NO

#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <QuartzCore/QuartzCore.h>

#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

enum {
    CB_EV_EXPOSE = 1,
    CB_EV_CLOSE = 2,
    CB_EV_BTN_PRESS = 3,
    CB_EV_BTN_RELEASE = 4,
    CB_EV_MOTION = 5,
    CB_EV_LEAVE = 6,
    CB_EV_KEY = 7,
    CB_EV_RESIZE = 8,
};

typedef struct {
    void *win;
    int kind;
    int button;
    int x;
    int y;
    int x_root;
    int y_root;
    int w;
    int h;
    unsigned int keysym;
} CbMacEvent;

#define CB_EV_CAP 256
static CbMacEvent g_evQ[CB_EV_CAP];
static int g_evHead = 0, g_evTail = 0;

static void pushEv(void *win, int kind, int button, int x, int y,
                   int xr, int yr, int w, int h, unsigned int ks) {
    int next = (g_evTail + 1) % CB_EV_CAP;
    if (next == g_evHead) return;
    CbMacEvent *e = &g_evQ[g_evTail];
    e->win = win; e->kind = kind; e->button = button;
    e->x = x; e->y = y; e->x_root = xr; e->y_root = yr;
    e->w = w; e->h = h; e->keysym = ks;
    g_evTail = next;
}

static void eventCoords(NSView *view, NSEvent *ev, int *outX, int *outY, int *outXr, int *outYr) {
    NSWindow *w = view.window;
    CGFloat s = w ? w.backingScaleFactor : 1.0;
    NSPoint lp = [view convertPoint:ev.locationInWindow fromView:nil];
    // Flip AppKit bottom-left Y to top-left CSS/device Y expected by Slint.
    CGFloat vh = NSHeight(view.bounds);
    *outX = (int)(lp.x * s + 0.5);
    *outY = (int)((vh - lp.y) * s + 0.5);
    NSPoint sp = w ? [w convertPointToScreen:ev.locationInWindow] : NSEvent.mouseLocation;
    NSScreen *main = [NSScreen screens].firstObject;
    CGFloat mainH = main ? NSHeight(main.frame) : 0.0;
    *outXr = (int)(sp.x + 0.5);
    *outYr = (int)((mainH - sp.y) + 0.5);
}

@interface CbHostView : NSView
@property(nonatomic, assign) void *hostWinTag;
@property(nonatomic, assign) BOOL useHandCursor;
@property(nonatomic, strong) NSTrackingArea *trackArea;
@end

@implementation CbHostView
- (BOOL)isOpaque { return NO; }
- (BOOL)acceptsFirstMouse:(NSEvent *)e { (void)e; return YES; }

- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (self.trackArea) [self removeTrackingArea:self.trackArea];
    NSTrackingAreaOptions opts = NSTrackingMouseEnteredAndExited |
                                 NSTrackingMouseMoved |
                                 NSTrackingActiveAlways |
                                 NSTrackingInVisibleRect;
    self.trackArea = [[NSTrackingArea alloc] initWithRect:self.bounds options:opts owner:self userInfo:nil];
    [self addTrackingArea:self.trackArea];
}

- (void)resetCursorRects {
    [super resetCursorRects];
    [self addCursorRect:self.bounds cursor:(self.useHandCursor ? [NSCursor pointingHandCursor] : [NSCursor arrowCursor])];
}

- (void)mouseMoved:(NSEvent *)ev {
    int x, y, xr, yr;
    eventCoords(self, ev, &x, &y, &xr, &yr);
    pushEv(self.hostWinTag, CB_EV_MOTION, 0, x, y, xr, yr, 0, 0, 0);
}

- (void)mouseDragged:(NSEvent *)ev { [self mouseMoved:ev]; }

- (void)mouseExited:(NSEvent *)ev {
    (void)ev;
    pushEv(self.hostWinTag, CB_EV_LEAVE, 0, 0, 0, 0, 0, 0, 0, 0);
}

- (void)mouseDown:(NSEvent *)ev {
    int x, y, xr, yr;
    eventCoords(self, ev, &x, &y, &xr, &yr);
    pushEv(self.hostWinTag, CB_EV_BTN_PRESS, 1, x, y, xr, yr, 0, 0, 0);
}

- (void)mouseUp:(NSEvent *)ev {
    int x, y, xr, yr;
    eventCoords(self, ev, &x, &y, &xr, &yr);
    pushEv(self.hostWinTag, CB_EV_BTN_RELEASE, 1, x, y, xr, yr, 0, 0, 0);
}

- (void)rightMouseDown:(NSEvent *)ev {
    int x, y, xr, yr;
    eventCoords(self, ev, &x, &y, &xr, &yr);
    pushEv(self.hostWinTag, CB_EV_BTN_PRESS, 3, x, y, xr, yr, 0, 0, 0);
}

- (void)rightMouseUp:(NSEvent *)ev {
    int x, y, xr, yr;
    eventCoords(self, ev, &x, &y, &xr, &yr);
    pushEv(self.hostWinTag, CB_EV_BTN_RELEASE, 3, x, y, xr, yr, 0, 0, 0);
}
@end

@interface CbBarPanel : NSPanel
@end
@implementation CbBarPanel
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
@end

@interface CbKeyPanel : NSPanel <NSWindowDelegate>
@end
@implementation CbKeyPanel
- (BOOL)canBecomeKeyWindow { return YES; }
- (BOOL)canBecomeMainWindow { return YES; }
- (void)keyDown:(NSEvent *)ev {
    unsigned short kc = ev.keyCode;
    unsigned int ks = 0;
    if (kc == 53) ks = 0xff1b;       // Escape
    else if (kc == 36) ks = 0xff0d;  // Return
    else if (kc == 126) ks = 0xff52; // Up
    else if (kc == 125) ks = 0xff54; // Down
    else if ([ev.charactersIgnoringModifiers isEqualToString:@"q"]) ks = 0x71;
    if (ks) pushEv((__bridge void *)self, CB_EV_KEY, 0, 0, 0, 0, 0, 0, 0, ks);
}
- (BOOL)windowShouldClose:(NSWindow *)sender {
    pushEv((__bridge void *)sender, CB_EV_CLOSE, 0, 0, 0, 0, 0, 0, 0, 0);
    return NO;
}
@end

static BOOL g_appReady = NO;

void macHostInitApp(void) {
    if (g_appReady) return;
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [app finishLaunching];
        g_appReady = YES;
    }
}

double macHostScale(void) {
    @autoreleasepool {
        NSScreen *s = [NSScreen mainScreen];
        double f = s ? s.backingScaleFactor : 1.0;
        return f > 0.5 ? f : 1.0;
    }
}

int macHostScreenWidth(void) {
    @autoreleasepool {
        NSScreen *s = [NSScreen mainScreen];
        return s ? (int)(NSWidth(s.frame) + 0.5) : 1280;
    }
}

int macHostScreenHeight(void) {
    @autoreleasepool {
        NSScreen *s = [NSScreen mainScreen];
        return s ? (int)(NSHeight(s.frame) + 0.5) : 800;
    }
}

int macHostVisibleTopY(void) {
    @autoreleasepool {
        NSScreen *s = [NSScreen mainScreen];
        if (!s) return 0;
        return (int)(NSHeight(s.frame) - NSMaxY(s.visibleFrame) + 0.5);
    }
}

static void configureTransparent(NSWindow *w, NSWindowLevel lvl, BOOL ignoresMouse) {
    w.level = lvl;
    w.opaque = NO;
    w.backgroundColor = [NSColor clearColor];
    w.hasShadow = NO;
    w.releasedWhenClosed = NO;
    w.hidesOnDeactivate = NO;
    w.ignoresMouseEvents = ignoresMouse;
    w.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
                           NSWindowCollectionBehaviorFullScreenAuxiliary |
                           NSWindowCollectionBehaviorStationary |
                           NSWindowCollectionBehaviorIgnoresCycle;
    CbHostView *v = [[CbHostView alloc] initWithFrame:w.contentView.bounds];
    v.wantsLayer = YES;
    v.layer.opaque = NO;
    v.layer.contentsGravity = kCAGravityResize;
    v.hostWinTag = (__bridge void *)w;
    w.contentView = v;
}

void *macHostCreateBar(int wPts, int hPts) {
    @autoreleasepool {
        CbBarPanel *p = [[CbBarPanel alloc]
            initWithContentRect:NSMakeRect(0, 0, wPts, hPts)
                      styleMask:(NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel)
                        backing:NSBackingStoreBuffered
                          defer:NO];
        configureTransparent(p, NSStatusWindowLevel, NO);
        p.title = @"Chocobar";
        return (__bridge_retained void *)p;
    }
}

void *macHostCreateBoard(const char *title, int xPts, int yPts, int wPts, int hPts) {
    @autoreleasepool {
        CGFloat mainH = macHostScreenHeight();
        NSRect rect = NSMakeRect(xPts, mainH - yPts - hPts, wPts, hPts);
        CbKeyPanel *p = [[CbKeyPanel alloc]
            initWithContentRect:rect
                      styleMask:NSWindowStyleMaskBorderless
                        backing:NSBackingStoreBuffered
                          defer:NO];
        configureTransparent(p, NSFloatingWindowLevel, NO);
        p.delegate = p;
        p.title = title ? [NSString stringWithUTF8String:title] : @"Chocobar";
        p.acceptsMouseMovedEvents = YES;
        return (__bridge_retained void *)p;
    }
}

void *macHostCreatePopup(int xPts, int yPts, int wPts, int hPts, int ignoresMouse) {
    @autoreleasepool {
        CGFloat mainH = macHostScreenHeight();
        NSRect rect = NSMakeRect(xPts, mainH - yPts - hPts, wPts, hPts);
        CbKeyPanel *p = [[CbKeyPanel alloc]
            initWithContentRect:rect
                      styleMask:(NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel)
                        backing:NSBackingStoreBuffered
                          defer:NO];
        configureTransparent(p, NSPopUpMenuWindowLevel, ignoresMouse != 0);
        p.acceptsMouseMovedEvents = !ignoresMouse;
        return (__bridge_retained void *)p;
    }
}

void macHostSetFrame(void *winPtr, int xPts, int yPts, int wPts, int hPts) {
    if (!winPtr) return;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)winPtr;
        CGFloat mainH = macHostScreenHeight();
        NSRect rect = NSMakeRect(xPts, mainH - yPts - hPts, wPts, hPts);
        [w setFrame:rect display:NO];
    }
}

void macHostShow(void *winPtr, int makeKey) {
    if (!winPtr) return;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)winPtr;
        if (makeKey) {
            [w makeKeyAndOrderFront:nil];
        } else {
            [w orderFrontRegardless];
        }
    }
}

void macHostHide(void *winPtr) {
    if (!winPtr) return;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)winPtr;
        [w orderOut:nil];
    }
}

void macHostSetCursorHand(void *winPtr, int hand) {
    if (!winPtr) return;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)winPtr;
        if ([w.contentView isKindOfClass:[CbHostView class]]) {
            CbHostView *v = (CbHostView *)w.contentView;
            v.useHandCursor = hand != 0;
            [w invalidateCursorRectsForView:v];
        }
    }
}

void macHostPresentBgra(void *winPtr, const uint8_t *bgra, int wPx, int hPx, double scale) {
    if (!winPtr || !bgra || wPx <= 0 || hPx <= 0) return;
    @autoreleasepool {
        NSWindow *w = (__bridge NSWindow *)winPtr;
        size_t bytes = (size_t)wPx * (size_t)hPx * 4;
        NSData *copy = [NSData dataWithBytes:bgra length:bytes];
        CGDataProviderRef dp = CGDataProviderCreateWithCFData((__bridge CFDataRef)copy);
        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGBitmapInfo info = (CGBitmapInfo)(kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
        CGImageRef img = CGImageCreate((size_t)wPx, (size_t)hPx, 8, 32, (size_t)wPx * 4,
                                       cs, info, dp, NULL, false, kCGRenderingIntentDefault);
        if (img) {
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            w.contentView.layer.contentsScale = scale > 0.5 ? scale : 1.0;
            w.contentView.layer.contents = (__bridge id)img;
            [CATransaction commit];
            CGImageRelease(img);
        }
        CGColorSpaceRelease(cs);
        CGDataProviderRelease(dp);
    }
}

void macHostDestroy(void *winPtr) {
    if (!winPtr) return;
    @autoreleasepool {
        NSWindow *w = (__bridge_transfer NSWindow *)winPtr;
        [w orderOut:nil];
        [w close];
    }
}

void macHostPumpEvents(int timeoutMs) {
    @autoreleasepool {
        NSDate *until = timeoutMs > 0
            ? [NSDate dateWithTimeIntervalSinceNow:timeoutMs / 1000.0]
            : [NSDate distantPast];
        NSEvent *ev = [NSApp nextEventMatchingMask:NSEventMaskAny
                                         untilDate:until
                                            inMode:NSDefaultRunLoopMode
                                           dequeue:YES];
        if (ev) {
            [NSApp sendEvent:ev];
            while ((ev = [NSApp nextEventMatchingMask:NSEventMaskAny
                                            untilDate:[NSDate distantPast]
                                               inMode:NSDefaultRunLoopMode
                                              dequeue:YES])) {
                [NSApp sendEvent:ev];
            }
            [NSApp updateWindows];
        }
    }
}

int macHostPopEvent(CbMacEvent *out) {
    if (g_evHead == g_evTail) return 0;
    *out = g_evQ[g_evHead];
    g_evHead = (g_evHead + 1) % CB_EV_CAP;
    return 1;
}

static BOOL appMatchesSpec(NSRunningApplication *app, NSString *spec) {
    if (!spec.length) return YES;
    if (!app) return NO;
    NSString *name = app.localizedName ?: @"";
    NSString *bid = app.bundleIdentifier ?: @"";
    for (NSString *raw in [spec componentsSeparatedByString:@","]) {
        NSString *tok = [raw stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
        if (!tok.length) continue;
        if ([name caseInsensitiveCompare:tok] == NSOrderedSame ||
            [bid caseInsensitiveCompare:tok] == NSOrderedSame) return YES;
    }
    return NO;
}

int macHostFindTarget(const char *clsSpec, const char *titleSpec, int *outX, int *outY, int *outW) {
    @autoreleasepool {
        NSString *cf = clsSpec ? [NSString stringWithUTF8String:clsSpec] : @"";
        NSString *tf = titleSpec ? [NSString stringWithUTF8String:titleSpec] : @"";
        NSRunningApplication *app = [NSWorkspace sharedWorkspace].frontmostApplication;
        pid_t fm = app ? app.processIdentifier : 0;
        if (!fm || fm == getpid() || !appMatchesSpec(app, cf)) return 0;
        CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID);
        if (!list) return 0;
        double bestArea = 0;
        CGRect best = CGRectZero;
        CFIndex n = CFArrayGetCount(list);
        for (CFIndex i = 0; i < n; i++) {
            CFDictionaryRef info = (CFDictionaryRef)CFArrayGetValueAtIndex(list, i);
            CFNumberRef owner = (CFNumberRef)CFDictionaryGetValue(info, kCGWindowOwnerPID);
            int opid = 0;
            if (!owner || !CFNumberGetValue(owner, kCFNumberIntType, &opid) || opid != fm) continue;
            CFNumberRef layer = (CFNumberRef)CFDictionaryGetValue(info, kCGWindowLayer);
            int lno = 0;
            if (layer && CFNumberGetValue(layer, kCFNumberIntType, &lno) && lno != 0) continue;
            if (tf.length) {
                CFStringRef wname = (CFStringRef)CFDictionaryGetValue(info, kCGWindowName);
                NSString *title = wname ? (__bridge NSString *)wname : @"";
                if ([title rangeOfString:tf options:NSCaseInsensitiveSearch].location == NSNotFound) continue;
            }
            CFDictionaryRef b = (CFDictionaryRef)CFDictionaryGetValue(info, kCGWindowBounds);
            CGRect r;
            if (!b || !CGRectMakeWithDictionaryRepresentation(b, &r)) continue;
            if (r.size.width < 200 || r.size.height < 120) continue;
            double area = r.size.width * r.size.height;
            if (area > bestArea) { bestArea = area; best = r; }
        }
        CFRelease(list);
        if (bestArea <= 0) return 0;
        if (outX) *outX = (int)(best.origin.x + 0.5);
        if (outY) *outY = (int)(best.origin.y + 0.5);
        if (outW) *outW = (int)(best.size.width + 0.5);
        return 1;
    }
}
