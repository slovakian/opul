// Native macOS AppKit / ServiceManagement bridge for Opul.app.
// Inspired by Blood Hex (anomalyco/hex/tree/blood):
// - NSWindowDelegate forwarding proxy for drag-and-drop (.torrent, media, magnet: links)
// - Pure-Blood declarative TSV NSStatusItem menu bar remote & speed indicator
// - NSWorkspace Finder reveal-and-select + NSFileManager Move to Trash
// - SMAppService Launch at Login (async utility queue)
// - Reduce Motion check & clean detached .app bundle relaunch

#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <AVKit/AVKit.h>
#import <CoreMedia/CoreMedia.h>
#import <Foundation/Foundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <ServiceManagement/ServiceManagement.h>
#import <objc/runtime.h>
#include <dispatch/dispatch.h>
#include <limits.h>
#include <math.h>
#include <pthread.h>
#include <spawn.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

extern void wake_pipe_signal(int32_t wfd);

// ============================================================================
// 1. Window Drag-and-Drop Forwarding Proxy (Files + magnet: URLs)
// ============================================================================

static const NSUInteger kDropMaxPerEvent = 32;
static const NSUInteger kDropMaxQueue = 64;
static const uint64_t kDropMaxItemBytes = 4096;

static pthread_mutex_t g_drop_lock = PTHREAD_MUTEX_INITIALIZER;
static NSMutableArray<NSString *> *g_drop_queue = nil;
static uint64_t g_drop_hovering = 0;
static atomic_int g_drop_wake_fd = -1;

static void drop_wake(void) {
    int32_t fd = atomic_load_explicit(&g_drop_wake_fd, memory_order_acquire);
    if (fd >= 0) wake_pipe_signal(fd);
}

static void drop_set_hover(uint64_t v) {
    BOOL changed = NO;
    pthread_mutex_lock(&g_drop_lock);
    if (g_drop_hovering != v) {
        g_drop_hovering = v;
        changed = YES;
    }
    pthread_mutex_unlock(&g_drop_lock);
    if (changed) drop_wake();
}

static NSDictionary *drop_file_url_opts(void) {
    return @{ NSPasteboardURLReadingFileURLsOnlyKey: @YES };
}

static NSString * _Nullable drop_magnet_from_pb(NSPasteboard *pb) {
    if (!pb) return nil;
    NSString *s = [pb stringForType:NSPasteboardTypeURL] ?: [pb stringForType:NSPasteboardTypeString];
    if (!s) return nil;
    NSString *trimmed = [s stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    if ([trimmed hasPrefix:@"magnet:"]) return trimmed;
    return nil;
}

static BOOL drop_pb_accepted(NSPasteboard *pb) {
    if (!pb) return NO;
    if ([pb canReadObjectForClasses:@[[NSURL class]] options:drop_file_url_opts()]) return YES;
    return drop_magnet_from_pb(pb) != nil;
}

@class BtDropDelegateProxy;
static __weak NSWindow *g_drop_win = nil;
static BtDropDelegateProxy *g_drop_proxy = nil;
static uint64_t g_drop_epoch = 0;

@interface BtDropDelegateProxy : NSObject <NSWindowDelegate, NSDraggingDestination>
@property (nonatomic, weak) id<NSWindowDelegate> inner;
@end

@implementation BtDropDelegateProxy

- (BOOL)respondsToSelector:(SEL)aSelector {
    if ([super respondsToSelector:aSelector]) return YES;
    id<NSWindowDelegate> d = self.inner;
    return d ? [d respondsToSelector:aSelector] : NO;
}

- (id)forwardingTargetForSelector:(SEL)aSelector {
    if ([super respondsToSelector:aSelector]) return self;
    id<NSWindowDelegate> d = self.inner;
    return (d && [d respondsToSelector:aSelector]) ? d : nil;
}

- (NSMethodSignature *)methodSignatureForSelector:(SEL)aSelector {
    NSMethodSignature *sig = [super methodSignatureForSelector:aSelector];
    if (sig) return sig;
    id<NSWindowDelegate> d = self.inner;
    if (d && [(NSObject *)d respondsToSelector:@selector(methodSignatureForSelector:)]) {
        sig = [(NSObject *)d methodSignatureForSelector:aSelector];
        if (sig) return sig;
    }
    Protocol *protos[2] = { @protocol(NSWindowDelegate), @protocol(NSDraggingDestination) };
    for (int i = 0; i < 2; i++) {
        struct objc_method_description md = protocol_getMethodDescription(protos[i], aSelector, NO, YES);
        if (!md.types) md = protocol_getMethodDescription(protos[i], aSelector, YES, YES);
        if (md.types) return [NSMethodSignature signatureWithObjCTypes:md.types];
    }
    return [NSMethodSignature signatureWithObjCTypes:"v@:"];
}

- (void)forwardInvocation:(NSInvocation *)anInvocation {
    id<NSWindowDelegate> d = self.inner;
    if (d && [d respondsToSelector:anInvocation.selector]) {
        [anInvocation invokeWithTarget:d];
        return;
    }
    NSUInteger retLen = anInvocation.methodSignature.methodReturnLength;
    if (retLen > 0) {
        uint8_t stackZero[64];
        if (retLen <= sizeof(stackZero)) {
            memset(stackZero, 0, retLen);
            [anInvocation setReturnValue:stackZero];
        } else {
            void *heapZero = calloc(1, retLen);
            if (heapZero) { [anInvocation setReturnValue:heapZero]; free(heapZero); }
        }
    }
}

- (void)restoreWindow:(NSWindow *)w {
    if (!w || w.delegate != self) return;
    w.delegate = self.inner;
    [w unregisterDraggedTypes];
}

- (void)windowWillClose:(NSNotification *)notification {
    id<NSWindowDelegate> d = self.inner;
    NSWindow *w = [notification.object isKindOfClass:[NSWindow class]] ? (NSWindow *)notification.object : nil;
    [self restoreWindow:w];
    if (g_drop_proxy == self) {
        g_drop_proxy = nil;
        g_drop_win = nil;
    }
    drop_set_hover(0);
    if (d && [d respondsToSelector:@selector(windowWillClose:)]) {
        [d windowWillClose:notification];
    }
}

- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    if (drop_pb_accepted([sender draggingPasteboard])) {
        drop_set_hover(1);
        return NSDragOperationCopy;
    }
    return NSDragOperationNone;
}

- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)sender {
    return [self draggingEntered:sender];
}

- (void)draggingExited:(id<NSDraggingInfo>)sender {
    (void)sender;
    drop_set_hover(0);
}

- (void)draggingEnded:(id<NSDraggingInfo>)sender {
    (void)sender;
    drop_set_hover(0);
}

- (BOOL)prepareForDragOperation:(id<NSDraggingInfo>)sender {
    return drop_pb_accepted([sender draggingPasteboard]);
}

- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    drop_set_hover(0);
    NSPasteboard *pb = [sender draggingPasteboard];
    if (!pb) return NO;

    NSUInteger added = 0;
    pthread_mutex_lock(&g_drop_lock);
    if (!g_drop_queue) g_drop_queue = [[NSMutableArray alloc] init];

    NSArray *objs = [pb readObjectsForClasses:@[[NSURL class]] options:drop_file_url_opts()];
    for (id obj in objs) {
        if (added >= kDropMaxPerEvent || g_drop_queue.count >= kDropMaxQueue) break;
        if (![obj isKindOfClass:[NSURL class]]) continue;
        NSURL *u = (NSURL *)obj;
        if (!u.isFileURL) continue;
        NSString *p = u.URLByResolvingSymlinksInPath.path ?: u.path;
        if (p.length == 0 || [p rangeOfString:@"\n"].location != NSNotFound) continue;
        const char *utf8 = p.UTF8String;
        if (!utf8 || strlen(utf8) == 0 || strlen(utf8) > kDropMaxItemBytes) continue;
        [g_drop_queue addObject:p];
        added++;
    }

    if (added == 0 && g_drop_queue.count < kDropMaxQueue) {
        NSString *mag = drop_magnet_from_pb(pb);
        if (mag && mag.length > 0) {
            const char *utf8 = mag.UTF8String;
            if (utf8 && strlen(utf8) > 0 && strlen(utf8) <= kDropMaxItemBytes) {
                [g_drop_queue addObject:mag];
                added++;
            }
        }
    }
    pthread_mutex_unlock(&g_drop_lock);

    if (added > 0) drop_wake();
    return added > 0;
}

@end

static void drop_detach_main(BOOL clear_queue) {
    NSWindow *w = g_drop_win;
    BtDropDelegateProxy *proxy = g_drop_proxy;
    if (w && proxy) [proxy restoreWindow:w];
    g_drop_proxy = nil;
    g_drop_win = nil;
    pthread_mutex_lock(&g_drop_lock);
    g_drop_hovering = 0;
    if (clear_queue && g_drop_queue) [g_drop_queue removeAllObjects];
    pthread_mutex_unlock(&g_drop_lock);
}

static uint64_t drop_attach_main(NSString *title) {
    if (!NSApp || title.length == 0) return 0;
    NSWindow *target = nil;
    NSWindow *fallback = nil;
    for (NSWindow *w in [NSApp windows]) {
        if (!w || [w isKindOfClass:[NSPanel class]]) continue;
        if (![w.title isEqualToString:title]) continue;
        if (w.isVisible) { target = w; break; }
        if (!fallback) fallback = w;
    }
    if (!target) target = fallback;
    if (!target) return 0;
    if (g_drop_win == target && g_drop_proxy && target.delegate == g_drop_proxy) return 1;
    drop_detach_main(NO);
    BtDropDelegateProxy *proxy = [[BtDropDelegateProxy alloc] init];
    id<NSWindowDelegate> cur = target.delegate;
    if (cur != proxy) proxy.inner = cur;
    g_drop_proxy = proxy;
    g_drop_win = target;
    target.delegate = proxy;
    [target registerForDraggedTypes:@[NSPasteboardTypeFileURL, NSPasteboardTypeURL, NSPasteboardTypeString]];
    return 1;
}

uint64_t bt_file_drop_attach(const uint8_t *title, uint64_t title_len, int32_t wake_wfd) {
    if (!title || title_len == 0 || title_len > 256 || memchr(title, 0, (size_t)title_len)) return 0;
    atomic_store_explicit(&g_drop_wake_fd, wake_wfd, memory_order_release);
    @autoreleasepool {
        NSString *t = [[NSString alloc] initWithBytes:title length:(NSUInteger)title_len encoding:NSUTF8StringEncoding];
        if (t.length == 0) return 0;
        pthread_mutex_lock(&g_drop_lock);
        uint64_t ep = ++g_drop_epoch;
        pthread_mutex_unlock(&g_drop_lock);
        if ([NSThread isMainThread]) return drop_attach_main(t);
        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                pthread_mutex_lock(&g_drop_lock);
                BOOL cur = (g_drop_epoch == ep);
                pthread_mutex_unlock(&g_drop_lock);
                if (cur) (void)drop_attach_main(t);
            }
        });
        return 1;
    }
}

void bt_file_drop_detach(void) {
    pthread_mutex_lock(&g_drop_lock);
    uint64_t ep = ++g_drop_epoch;
    g_drop_hovering = 0;
    if (g_drop_queue) [g_drop_queue removeAllObjects];
    pthread_mutex_unlock(&g_drop_lock);
    if ([NSThread isMainThread]) {
        @autoreleasepool { drop_detach_main(YES); }
        return;
    }
    dispatch_async(dispatch_get_main_queue(), ^{
        @autoreleasepool {
            pthread_mutex_lock(&g_drop_lock);
            BOOL cur = (g_drop_epoch == ep);
            pthread_mutex_unlock(&g_drop_lock);
            if (cur) drop_detach_main(YES);
        }
    });
}

uint64_t bt_file_drop_is_hovering(void) {
    pthread_mutex_lock(&g_drop_lock);
    uint64_t v = g_drop_hovering;
    pthread_mutex_unlock(&g_drop_lock);
    return v;
}

uint64_t bt_file_drop_poll(uint8_t *out, uint64_t cap) {
    if (!out || cap == 0) return 0;
    @autoreleasepool {
        uint64_t written = 0;
        pthread_mutex_lock(&g_drop_lock);
        while (g_drop_queue.count > 0) {
            NSString *p = g_drop_queue.firstObject;
            [g_drop_queue removeObjectAtIndex:0];
            NSData *d = [p dataUsingEncoding:NSUTF8StringEncoding];
            if (d && d.length > 0 && (uint64_t)d.length <= cap) {
                memcpy(out, d.bytes, d.length);
                written = (uint64_t)d.length;
                break;
            }
        }
        pthread_mutex_unlock(&g_drop_lock);
        return written;
    }
}

// ============================================================================
// 2. Dynamic Menu Bar Remote (`NSStatusItem`, declarative TSV from Blood)
// ============================================================================

#define BT_STATUS_RING_CAP  16u
#define BT_STATUS_RING_MASK (BT_STATUS_RING_CAP - 1u)

@interface BtStatusCtrl : NSObject <NSMenuDelegate> {
@public
    uint32_t             ring[BT_STATUS_RING_CAP];
    atomic_uint_fast32_t w;
    atomic_uint_fast32_t r;
    int32_t              wake_fd;
    uint64_t             last_mode;
}
@property (nonatomic, strong, nullable) NSStatusItem *item;
@property (nonatomic, copy) NSString *lastTitle;
@property (nonatomic, assign) BOOL menuOpen;
@property (nonatomic, strong, nullable) NSMenu *pendingMenu;
- (void)pushCmd:(uint32_t)cmd;
- (void)onMenuItem:(id)sender;
@end

@implementation BtStatusCtrl
- (void)pushCmd:(uint32_t)cmd {
    uint32_t wi = atomic_load_explicit(&w, memory_order_relaxed);
    uint32_t ri = atomic_load_explicit(&r, memory_order_acquire);
    if ((wi - ri) < BT_STATUS_RING_CAP) {
        ring[wi & BT_STATUS_RING_MASK] = cmd;
        atomic_store_explicit(&w, wi + 1u, memory_order_release);
        if (wake_fd >= 0) wake_pipe_signal(wake_fd);
    }
}
- (void)onMenuItem:(id)sender {
    if ([sender isKindOfClass:[NSMenuItem class]]) {
        NSInteger tag = [(NSMenuItem *)sender tag];
        if (tag > 0) [self pushCmd:(uint32_t)tag];
    }
}
- (void)menuWillOpen:(NSMenu *)menu { (void)menu; self.menuOpen = YES; }
- (void)menuDidClose:(NSMenu *)menu {
    (void)menu;
    self.menuOpen = NO;
    if (self.pendingMenu && self.item) {
        NSMenu *next = self.pendingMenu;
        self.pendingMenu = nil;
        self.item.menu = next;
    }
}
@end

static void bt_apply_menu_symbol(NSMenuItem *mi, NSString * _Nullable symbol, NSString * _Nullable tint) {
    if (!symbol || symbol.length == 0) { mi.image = nil; return; }
    NSImage *img = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:nil];
    if (!img) return;
    if (tint && [tint isEqualToString:@"red"]) {
        NSImageSymbolConfiguration *cfg = [NSImageSymbolConfiguration configurationWithHierarchicalColor:[NSColor systemRedColor]];
        NSImage *tinted = [img imageWithSymbolConfiguration:cfg];
        if (tinted) { tinted.template = NO; mi.image = tinted; return; }
    } else if (tint && [tint isEqualToString:@"amber"]) {
        NSImageSymbolConfiguration *cfg = [NSImageSymbolConfiguration configurationWithHierarchicalColor:[NSColor systemOrangeColor]];
        NSImage *tinted = [img imageWithSymbolConfiguration:cfg];
        if (tinted) { tinted.template = NO; mi.image = tinted; return; }
    }
    img.template = YES;
    mi.image = img;
}

static NSMenuItem *bt_make_menu_item(BtStatusCtrl *ctrl, NSString *title, NSInteger tag,
                                     NSString *keyEq, NSEventModifierFlags mods, BOOL enabled, BOOL checked) {
    NSMenuItem *mi = [[NSMenuItem alloc] initWithTitle:title
                                                action:(enabled && tag > 0 ? @selector(onMenuItem:) : nil)
                                         keyEquivalent:(keyEq ?: @"")];
    mi.tag = tag;
    if (enabled && tag > 0) mi.target = ctrl;
    mi.enabled = enabled;
    if (keyEq && keyEq.length > 0 && mods != 0) mi.keyEquivalentModifierMask = mods;
    mi.state = checked ? NSControlStateValueOn : NSControlStateValueOff;
    return mi;
}

static NSImage * _Nullable bt_menubar_symbol(NSString *name, NSString *desc) {
    NSImage *img = [NSImage imageWithSystemSymbolName:name accessibilityDescription:desc];
    if (!img) return nil;
    NSImageSymbolConfiguration *cfg = [NSImageSymbolConfiguration configurationWithPointSize:14.0 weight:NSFontWeightMedium];
    img = [img imageWithSymbolConfiguration:cfg] ?: img;
    img.template = YES;
    return img;
}

static NSImage *bt_opul_menubar_icon(void) {
    NSImage *img = [NSImage imageWithSize:NSMakeSize(16.0, 16.0) flipped:NO drawingHandler:^BOOL(NSRect dstRect) {
        (void)dstRect;
        [[NSColor blackColor] setStroke];
        [[NSColor blackColor] setFill];
        // Outer classic macOS rounded squircle bezel (Opul mark)
        NSBezierPath *frame = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(1.5, 1.5, 13.0, 13.0) xRadius:3.8 yRadius:3.8];
        frame.lineWidth = 1.5;
        [frame stroke];
        // Inner diagonal opal ribbon / stream wave
        NSBezierPath *wave = [NSBezierPath bezierPath];
        [wave moveToPoint:NSMakePoint(4.6, 5.2)];
        [wave curveToPoint:NSMakePoint(11.4, 10.8)
             controlPoint1:NSMakePoint(6.6, 10.6)
             controlPoint2:NSMakePoint(9.4, 5.4)];
        wave.lineWidth = 1.65;
        wave.lineCapStyle = NSLineCapStyleRound;
        [wave stroke];
        // Subtle gem glint dot
        NSBezierPath *dot = [NSBezierPath bezierPathWithOvalInRect:NSMakeRect(9.7, 4.3, 2.0, 2.0)];
        [dot fill];
        return YES;
    }];
    img.template = YES;
    img.accessibilityDescription = @"Opul";
    return img;
}

uint64_t bt_status_open(int32_t wake_wfd) {
    if (![NSThread isMainThread]) return 0;
    @autoreleasepool {
        BtStatusCtrl *ctrl = [[BtStatusCtrl alloc] init];
        atomic_init(&ctrl->w, 0u);
        atomic_init(&ctrl->r, 0u);
        ctrl->wake_fd = wake_wfd;
        ctrl->last_mode = UINT64_MAX;
        ctrl.lastTitle = @"";
        NSStatusItem *item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
        item.button.font = [NSFont monospacedDigitSystemFontOfSize:12.0 weight:NSFontWeightMedium];
        NSImage *sym = bt_opul_menubar_icon();
        if (sym) {
            item.button.image = sym;
            item.button.imagePosition = NSImageLeading;
        } else {
            item.button.title = @"Opul";
        }
        NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Opul"];
        menu.autoenablesItems = NO;
        menu.delegate = ctrl;
        [menu addItem:bt_make_menu_item(ctrl, @"Show Opul", 1, @"", 0, YES, NO)];
        [menu addItem:[NSMenuItem separatorItem]];
        [menu addItem:bt_make_menu_item(ctrl, @"Quit Opul", 99, @"q", NSEventModifierFlagCommand, YES, NO)];
        item.menu = menu;
        ctrl.item = item;
        return (uint64_t)(uintptr_t)CFBridgingRetain(ctrl);
    }
}

uint64_t bt_status_set_mode(uint64_t handle, uint64_t mode) {
    if (!handle || ![NSThread isMainThread]) return 0;
    BtStatusCtrl *ctrl = (__bridge BtStatusCtrl *)(void *)(uintptr_t)handle;
    if (ctrl->last_mode == mode) return 1u;
    ctrl->last_mode = mode;
    @autoreleasepool {
        NSStatusBarButton *btn = ctrl.item.button;
        if (mode == 2u) {
            NSImage *sym = bt_menubar_symbol(@"tv.fill", @"Casting");
            if (sym) btn.image = sym;
            btn.contentTintColor = [NSColor controlAccentColor];
        } else if (mode == 3u) {
            NSImage *sym = bt_menubar_symbol(@"exclamationmark.triangle.fill", @"Permission needed");
            if (sym) btn.image = sym;
            btn.contentTintColor = [NSColor systemOrangeColor];
        } else if (mode == 1u) {
            NSImage *sym = bt_menubar_symbol(@"arrow.down.circle.fill", @"Downloading");
            if (sym) btn.image = sym;
            btn.contentTintColor = nil;
        } else {
            NSImage *sym = bt_opul_menubar_icon();
            if (sym) btn.image = sym;
            btn.contentTintColor = nil;
        }
        return 1u;
    }
}

uint64_t bt_status_set_title(uint64_t handle, const uint8_t *title, uint64_t len) {
    if (!handle || (len > 0 && !title) || ![NSThread isMainThread]) return 0;
    BtStatusCtrl *ctrl = (__bridge BtStatusCtrl *)(void *)(uintptr_t)handle;
    @autoreleasepool {
        NSString *next = (len == 0) ? @"" : [[NSString alloc] initWithBytes:title length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (!next) return 0;
        if ([ctrl.lastTitle isEqualToString:next]) return 1u;
        ctrl.lastTitle = next;
        NSStatusBarButton *btn = ctrl.item.button;
        btn.title = next.length > 0 ? [@" " stringByAppendingString:next] : @"";
        return 1u;
    }
}

uint64_t bt_status_set_menu(uint64_t handle, const uint8_t *spec, uint64_t len) {
    if (!handle || !spec || len == 0 || memchr(spec, 0, (size_t)len) != NULL || ![NSThread isMainThread]) return 0;
    BtStatusCtrl *ctrl = (__bridge BtStatusCtrl *)(void *)(uintptr_t)handle;
    @autoreleasepool {
        NSString *text = [[NSString alloc] initWithBytes:spec length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (!text) return 0;
        NSMenu *root = [[NSMenu alloc] initWithTitle:@"Opul"];
        root.autoenablesItems = NO;
        root.delegate = ctrl;
        NSMenu *cur = root;

        for (NSString *line in [text componentsSeparatedByString:@"\n"]) {
            if (line.length == 0) continue;
            NSArray<NSString *> *cols = [line componentsSeparatedByString:@"\t"];
            NSString *kind = cols[0];
            if ([kind isEqualToString:@"S"]) {
                [cur addItem:[NSMenuItem separatorItem]];
            } else if ([kind isEqualToString:@"H"] && cols.count >= 2) {
                [cur addItem:bt_make_menu_item(ctrl, cols[1], 0, @"", 0, NO, NO)];
            } else if ([kind isEqualToString:@"B"] && cols.count >= 2) {
                NSMenuItem *parent = [[NSMenuItem alloc] initWithTitle:cols[1] action:nil keyEquivalent:@""];
                if (cols.count >= 3) bt_apply_menu_symbol(parent, cols[2], cols.count >= 4 ? cols[3] : nil);
                NSMenu *sub = [[NSMenu alloc] initWithTitle:cols[1]];
                sub.autoenablesItems = NO;
                parent.submenu = sub;
                [cur addItem:parent];
                cur = sub;
            } else if ([kind isEqualToString:@"E"]) {
                cur = root;
            } else if ([kind isEqualToString:@"I"] && cols.count >= 7) {
                NSInteger tag = (NSInteger)strtoll(cols[1].UTF8String, NULL, 10);
                NSEventModifierFlags mods = 0;
                if ([cols[5] containsString:@"c"]) mods |= NSEventModifierFlagCommand;
                if ([cols[5] containsString:@"o"]) mods |= NSEventModifierFlagOption;
                if ([cols[5] containsString:@"s"]) mods |= NSEventModifierFlagShift;
                NSMenuItem *mi = bt_make_menu_item(ctrl, cols[6], tag, cols[4], mods,
                                                   [cols[3] isEqualToString:@"1"],
                                                   [cols[2] isEqualToString:@"1"]);
                if (cols.count >= 8) bt_apply_menu_symbol(mi, cols[7], cols.count >= 9 ? cols[8] : nil);
                [cur addItem:mi];
            }
        }
        if (ctrl.menuOpen && ctrl.item.menu) {
            ctrl.pendingMenu = root;
        } else {
            ctrl.pendingMenu = nil;
            ctrl.item.menu = root;
        }
        return 1u;
    }
}

uint64_t bt_status_poll(uint64_t handle) {
    if (!handle) return 0;
    BtStatusCtrl *ctrl = (__bridge BtStatusCtrl *)(void *)(uintptr_t)handle;
    uint32_t ri = atomic_load_explicit(&ctrl->r, memory_order_relaxed);
    uint32_t wi = atomic_load_explicit(&ctrl->w, memory_order_acquire);
    if (ri == wi) return 0;
    uint32_t cmd = ctrl->ring[ri & BT_STATUS_RING_MASK];
    atomic_store_explicit(&ctrl->r, ri + 1u, memory_order_release);
    return (uint64_t)cmd;
}

static void bt_status_release_on_main(uint64_t handle) {
    @autoreleasepool {
        BtStatusCtrl *ctrl = (__bridge_transfer BtStatusCtrl *)(void *)(uintptr_t)handle;
        ctrl.pendingMenu = nil;
        if (ctrl.item) {
            ctrl.item.menu.delegate = nil;
            [[NSStatusBar systemStatusBar] removeStatusItem:ctrl.item];
            ctrl.item = nil;
        }
    }
}

uint64_t bt_status_close(uint64_t handle) {
    if (!handle) return 0;
    if ([NSThread isMainThread]) bt_status_release_on_main(handle);
    else dispatch_async(dispatch_get_main_queue(), ^{ bt_status_release_on_main(handle); });
    return 1;
}

void bt_activate_app(void) {
    if (![NSThread isMainThread]) {
        dispatch_async(dispatch_get_main_queue(), ^{ bt_activate_app(); });
        return;
    }
    @autoreleasepool {
        [NSApp activateIgnoringOtherApps:YES];
        for (NSWindow *w in [NSApp windows]) {
            if (!w || [w isKindOfClass:[NSPanel class]]) continue;
            if (w.isMiniaturized) [w deminiaturize:nil];
            [w makeKeyAndOrderFront:nil];
            break;
        }
    }
}

// ============================================================================
// 3. Finder Reveal-and-Select & Move to Trash
// ============================================================================

uint64_t bt_reveal_path(const uint8_t *path, uint64_t len, uint64_t select_file) {
    if (!path || len == 0 || len > 4096 || memchr(path, 0, (size_t)len)) return 0;
    @autoreleasepool {
        NSString *str = [[NSString alloc] initWithBytes:path length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (str.length == 0) return 0;
        NSURL *url = [NSURL fileURLWithPath:str];
        if (!url) return 0;
        if (select_file != 0) {
            [[NSWorkspace sharedWorkspace] activateFileViewerSelectingURLs:@[url]];
            return 1u;
        }
        return [[NSWorkspace sharedWorkspace] openURL:url] ? 1u : 0u;
    }
}

uint64_t bt_trash_path(const uint8_t *path, uint64_t len) {
    if (!path || len == 0 || len > 4096 || memchr(path, 0, (size_t)len)) return 0;
    @autoreleasepool {
        NSString *str = [[NSString alloc] initWithBytes:path length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (str.length == 0) return 0;
        NSURL *url = [NSURL fileURLWithPath:str];
        if (!url) return 0;
        NSError *err = nil;
        return [[NSFileManager defaultManager] trashItemAtURL:url resultingItemURL:nil error:&err] ? 1u : 0u;
    }
}

// ============================================================================
// 4. Launch at Login (`SMAppService`) — async utility queue
// ============================================================================

static dispatch_queue_t bt_login_queue(void) {
    static dispatch_queue_t q = nil;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        q = dispatch_queue_create("com.opul.app.login-item",
                                  dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    });
    return q;
}

static uint64_t bt_map_sm_status(SMAppServiceStatus st) {
    if (st == SMAppServiceStatusEnabled) return 1u;
    if (st == SMAppServiceStatusRequiresApproval) return 2u;
    return 0u;
}

static BOOL bt_running_in_app_bundle(void) {
    NSString *bp = [[NSBundle mainBundle] bundlePath];
    return bp && [bp hasSuffix:@".app"];
}

// Returns: 0=off, 1=enabled, 2=requires_approval, 3=unavailable
uint64_t bt_login_item_status(void) {
    @autoreleasepool {
        if (!bt_running_in_app_bundle()) return 3u;
        if (@available(macOS 13.0, *)) {
            return bt_map_sm_status([SMAppService mainAppService].status);
        }
        return 3u;
    }
}

uint64_t bt_login_item_set(uint64_t enable, int32_t wake_wfd) {
    @autoreleasepool {
        if (!bt_running_in_app_bundle()) return 0u;
        if (@available(macOS 13.0, *)) {
            dispatch_async(bt_login_queue(), ^{
                @autoreleasepool {
                    SMAppService *svc = [SMAppService mainAppService];
                    NSError *err = nil;
                    if (enable != 0) (void)[svc registerAndReturnError:&err];
                    else (void)[svc unregisterAndReturnError:&err];
                    if (wake_wfd >= 0) wake_pipe_signal(wake_wfd);
                }
            });
            return 1u;
        }
        return 0u;
    }
}

// ============================================================================
// 5. Reduce Motion & Clean Bundle Relaunch
// ============================================================================

uint64_t bt_reduce_motion(void) {
    @autoreleasepool {
        return [NSWorkspace sharedWorkspace].accessibilityDisplayShouldReduceMotion ? 1u : 0u;
    }
}

uint64_t bt_relaunch_bundle(void) {
    @autoreleasepool {
        NSString *bp = [[NSBundle mainBundle] bundlePath];
        if (!bp || ![bp hasPrefix:@"/"] || ![bp hasSuffix:@".app"]) {
            NSString *fallback = @"/Applications/Opul.app";
            if ([[NSFileManager defaultManager] fileExistsAtPath:fallback]) {
                bp = fallback;
            } else {
                return 0u;
            }
        }
        const char *cpath = bp.fileSystemRepresentation;
        if (!cpath || strlen(cpath) < 6 || strlen(cpath) >= PATH_MAX) return 0u;

        char pid_env[48];
        int pn = snprintf(pid_env, sizeof(pid_env), "BT_PID=%ld", (long)getpid());
        if (pn <= 0 || (size_t)pn >= sizeof(pid_env)) return 0u;

        char bundle_env[PATH_MAX + 16];
        int bn = snprintf(bundle_env, sizeof(bundle_env), "BT_BUNDLE=%s", cpath);
        if (bn <= 0 || (size_t)bn >= sizeof(bundle_env)) return 0u;

        char sh[] = "/bin/sh";
        char flag[] = "-c";
        char script[] = "n=0; while [ \"$n\" -lt 150 ] && kill -0 \"$BT_PID\" 2>/dev/null; do sleep 0.1; n=$((n+1)); done; exec /usr/bin/open \"$BT_BUNDLE\"";
        char *argv[] = { sh, flag, script, NULL };
        char path_env[] = "PATH=/usr/bin:/bin:/usr/sbin:/sbin";
        char *envp[] = { path_env, pid_env, bundle_env, NULL };

        posix_spawnattr_t attr;
        if (posix_spawnattr_init(&attr) != 0) return 0u;
        short flags = POSIX_SPAWN_SETSID;
#ifdef POSIX_SPAWN_CLOEXEC_DEFAULT
        flags |= POSIX_SPAWN_CLOEXEC_DEFAULT;
#endif
        (void)posix_spawnattr_setflags(&attr, flags);

        posix_spawn_file_actions_t fa;
        if (posix_spawn_file_actions_init(&fa) != 0) {
            posix_spawnattr_destroy(&attr);
            return 0u;
        }
        (void)posix_spawn_file_actions_addopen(&fa, 0, "/dev/null", O_RDONLY, 0);
        (void)posix_spawn_file_actions_addopen(&fa, 1, "/dev/null", O_WRONLY, 0);
        (void)posix_spawn_file_actions_addopen(&fa, 2, "/dev/null", O_WRONLY, 0);

        pid_t child = 0;
        int rc = posix_spawn(&child, sh, &fa, &attr, argv, envp);
        posix_spawn_file_actions_destroy(&fa);
        posix_spawnattr_destroy(&attr);
        return rc == 0 ? 1u : 0u;
    }
}

// ============================================================================
// 6. macOS Media Keys & Control Center Now Playing (`MediaPlayer.framework`)
// ============================================================================

#define BT_MK_RING_CAP  16u
#define BT_MK_RING_MASK (BT_MK_RING_CAP - 1u)

typedef struct {
    uint32_t cmd; // 1=toggle, 2=play, 3=pause, 4=back15, 5=fwd15, 6=seek, 7=next
    double   val;
} BtMediaEvt;

static BtMediaEvt g_mk_ring[BT_MK_RING_CAP];
static atomic_uint_fast32_t g_mk_w = 0;
static atomic_uint_fast32_t g_mk_r = 0;
static atomic_int g_mk_wake_fd = -1;
static BOOL g_mk_inited = NO;
static BOOL g_mk_active = NO;
static BOOL g_mk_playing = NO;
static BOOL g_mk_has_next = NO;
static double g_mk_last_elapsed = -100.0;
static double g_mk_last_dur = -1.0;
static NSString *g_mk_last_title = nil;
static NSString *g_mk_last_artist = nil;

static void bt_mk_push(uint32_t cmd, double val) {
    uint32_t wi = atomic_load_explicit(&g_mk_w, memory_order_relaxed);
    uint32_t ri = atomic_load_explicit(&g_mk_r, memory_order_acquire);
    if ((wi - ri) < BT_MK_RING_CAP) {
        g_mk_ring[wi & BT_MK_RING_MASK].cmd = cmd;
        g_mk_ring[wi & BT_MK_RING_MASK].val = val;
        atomic_store_explicit(&g_mk_w, wi + 1u, memory_order_release);
        int32_t fd = atomic_load_explicit(&g_mk_wake_fd, memory_order_acquire);
        if (fd >= 0) wake_pipe_signal(fd);
    }
}

static void bt_mk_set_commands_enabled(BOOL enabled, BOOL has_next) {
    MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
    cc.togglePlayPauseCommand.enabled = enabled;
    cc.playCommand.enabled = enabled;
    cc.pauseCommand.enabled = enabled;
    cc.skipBackwardCommand.enabled = enabled;
    cc.skipForwardCommand.enabled = enabled;
    cc.changePlaybackPositionCommand.enabled = enabled;
    cc.nextTrackCommand.enabled = (enabled && has_next);
}

static void bt_mk_init_main(void) {
    if (g_mk_inited) return;
    g_mk_inited = YES;
    MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
    cc.skipBackwardCommand.preferredIntervals = @[@15];
    cc.skipForwardCommand.preferredIntervals = @[@15];

    [cc.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        (void)event;
        bt_mk_push(1u, 0.0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [cc.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        (void)event;
        bt_mk_push(2u, 0.0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [cc.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        (void)event;
        bt_mk_push(3u, 0.0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [cc.skipBackwardCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        MPSkipIntervalCommandEvent *se = [event isKindOfClass:[MPSkipIntervalCommandEvent class]]
            ? (MPSkipIntervalCommandEvent *)event : nil;
        double iv = (se && se.interval > 0.0) ? se.interval : 15.0;
        bt_mk_push(4u, iv);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [cc.skipForwardCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        MPSkipIntervalCommandEvent *se = [event isKindOfClass:[MPSkipIntervalCommandEvent class]]
            ? (MPSkipIntervalCommandEvent *)event : nil;
        double iv = (se && se.interval > 0.0) ? se.interval : 15.0;
        bt_mk_push(5u, iv);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [cc.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        if ([event isKindOfClass:[MPChangePlaybackPositionCommandEvent class]]) {
            MPChangePlaybackPositionCommandEvent *pe = (MPChangePlaybackPositionCommandEvent *)event;
            bt_mk_push(6u, pe.positionTime);
            return MPRemoteCommandHandlerStatusSuccess;
        }
        return MPRemoteCommandHandlerStatusCommandFailed;
    }];
    [cc.nextTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
        (void)event;
        bt_mk_push(7u, 0.0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    bt_mk_set_commands_enabled(NO, NO);
}

uint64_t bt_media_keys_init(int32_t wake_wfd) {
    atomic_store_explicit(&g_mk_wake_fd, wake_wfd, memory_order_release);
    if ([NSThread isMainThread]) {
        @autoreleasepool { bt_mk_init_main(); }
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool { bt_mk_init_main(); }
        });
    }
    return 1u;
}

uint64_t bt_media_keys_update(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *artist, uint64_t artist_len,
    double duration, double elapsed,
    uint64_t playing, uint64_t active, uint64_t has_next
) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        if (!g_mk_inited) bt_mk_init_main();
        BOOL act = (active != 0u);
        if (!act) {
            if (g_mk_active) {
                g_mk_active = NO;
                g_mk_playing = NO;
                g_mk_has_next = NO;
                g_mk_last_title = nil;
                g_mk_last_artist = nil;
                g_mk_last_elapsed = -100.0;
                g_mk_last_dur = -1.0;
                bt_mk_set_commands_enabled(NO, NO);
                MPNowPlayingInfoCenter *np = [MPNowPlayingInfoCenter defaultCenter];
                np.nowPlayingInfo = nil;
                np.playbackState = MPNowPlayingPlaybackStateStopped;
            }
            return 1u;
        }
        NSString *t = (title && title_len > 0)
            ? [[NSString alloc] initWithBytes:title length:(NSUInteger)title_len encoding:NSUTF8StringEncoding]
            : @"Opul";
        NSString *a = (artist && artist_len > 0)
            ? [[NSString alloc] initWithBytes:artist length:(NSUInteger)artist_len encoding:NSUTF8StringEncoding]
            : @"TV Cast";
        BOOL pl = (playing != 0u);
        BOOL hn = (has_next != 0u);
        BOOL same = g_mk_active
            && g_mk_playing == pl
            && g_mk_has_next == hn
            && [g_mk_last_title isEqualToString:t]
            && [g_mk_last_artist isEqualToString:a]
            && fabs(duration - g_mk_last_dur) < 1.0
            && fabs(elapsed - g_mk_last_elapsed) < 1.5;
        if (same) return 1u;

        g_mk_active = YES;
        g_mk_playing = pl;
        g_mk_has_next = hn;
        g_mk_last_title = t;
        g_mk_last_artist = a;
        g_mk_last_dur = duration;
        g_mk_last_elapsed = elapsed;

        bt_mk_set_commands_enabled(YES, hn);
        NSMutableDictionary *info = [NSMutableDictionary dictionaryWithCapacity:6];
        info[MPMediaItemPropertyTitle] = t ?: @"Opul";
        info[MPMediaItemPropertyArtist] = a ?: @"TV Cast";
        if (duration > 0.0) info[MPMediaItemPropertyPlaybackDuration] = @(duration);
        if (elapsed >= 0.0) info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(elapsed);
        info[MPNowPlayingInfoPropertyPlaybackRate] = pl ? @1.0 : @0.0;
        info[MPNowPlayingInfoPropertyMediaType] = @(MPNowPlayingInfoMediaTypeVideo);

        MPNowPlayingInfoCenter *np = [MPNowPlayingInfoCenter defaultCenter];
        np.nowPlayingInfo = info;
        np.playbackState = pl ? MPNowPlayingPlaybackStatePlaying : MPNowPlayingPlaybackStatePaused;
        return 1u;
    }
}

uint64_t bt_media_keys_poll(double *out_val, uint64_t out_cap) {
    uint32_t ri = atomic_load_explicit(&g_mk_r, memory_order_relaxed);
    uint32_t wi = atomic_load_explicit(&g_mk_w, memory_order_acquire);
    if (ri == wi) return 0u;
    BtMediaEvt ev = g_mk_ring[ri & BT_MK_RING_MASK];
    atomic_store_explicit(&g_mk_r, ri + 1u, memory_order_release);
    if (out_val && out_cap >= 1u) out_val[0] = ev.val;
    return (uint64_t)ev.cmd;
}

// ============================================================================
// 7. Native macOS AirPlay 2 TV Routing (`AVPlayer` external + `AVRoutePickerView`)
// ============================================================================

static AVPlayer *g_ap_player = nil;
static AVRoutePickerView *g_ap_picker = nil;
static BOOL g_ap_active = NO;

static NSButton * _Nullable bt_find_button_in(NSView *v) {
    if (!v) return nil;
    for (NSView *sub in v.subviews) {
        if ([sub isKindOfClass:[NSButton class]]) return (NSButton *)sub;
        NSButton *nested = bt_find_button_in(sub);
        if (nested) return nested;
    }
    return nil;
}

static NSWindow * _Nullable bt_main_app_window(void) {
    if (!NSApp) return nil;
    NSWindow *fallback = nil;
    for (NSWindow *w in [NSApp windows]) {
        if (!w || [w isKindOfClass:[NSPanel class]]) continue;
        if (w.isVisible) return w;
        if (!fallback) fallback = w;
    }
    return fallback;
}

static AVPlayer *bt_ensure_airplay_player(void) {
    if (!g_ap_player) {
        g_ap_player = [[AVPlayer alloc] init];
        g_ap_player.allowsExternalPlayback = YES;
        g_ap_player.automaticallyWaitsToMinimizeStalling = YES;
    }
    return g_ap_player;
}

uint64_t bt_airplay_show_picker(double win_x, double win_y) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSWindow *w = bt_main_app_window();
        if (!w || !w.contentView) return 0u;
        AVPlayer *p = bt_ensure_airplay_player();
        if (!g_ap_picker) {
            g_ap_picker = [[AVRoutePickerView alloc] initWithFrame:NSMakeRect(0, 0, 24, 24)];
            g_ap_picker.alphaValue = 0.01;
            g_ap_picker.routePickerButtonBordered = NO;
            g_ap_picker.player = p;
        }
        if (g_ap_picker.superview != w.contentView) {
            [g_ap_picker removeFromSuperview];
            [w.contentView addSubview:g_ap_picker];
        }
        NSSize sz = w.contentView.bounds.size;
        CGFloat x = (win_x > 16.0 && win_x < sz.width - 16.0) ? (CGFloat)win_x : (sz.width - 80.0);
        CGFloat y = (win_y > 16.0 && win_y < sz.height - 16.0) ? (sz.height - (CGFloat)win_y) : (sz.height - 60.0);
        g_ap_picker.frame = NSMakeRect(x - 12.0, y - 12.0, 24.0, 24.0);
        g_ap_picker.player = p;
        NSButton *btn = bt_find_button_in(g_ap_picker);
        if (btn) {
            [btn performClick:nil];
            return 1u;
        }
        return 0u;
    }
}

uint64_t bt_airplay_play(const uint8_t *url_bytes, uint64_t url_len, double start_secs) {
    if (![NSThread isMainThread] || !url_bytes || url_len == 0 || url_len > 4096) return 0u;
    @autoreleasepool {
        NSString *ustr = [[NSString alloc] initWithBytes:url_bytes length:(NSUInteger)url_len encoding:NSUTF8StringEncoding];
        if (!ustr) return 0u;
        NSURL *url = [NSURL URLWithString:ustr];
        if (!url) return 0u;
        AVPlayer *p = bt_ensure_airplay_player();
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:nil];
        AVPlayerItem *item = [AVPlayerItem playerItemWithAsset:asset];
        item.preferredForwardBufferDuration = 12.0;
        [p replaceCurrentItemWithPlayerItem:item];
        if (start_secs > 1.0) {
            CMTime target = CMTimeMakeWithSeconds(start_secs, 600);
            [p seekToTime:target toleranceBefore:CMTimeMakeWithSeconds(0.5, 600) toleranceAfter:CMTimeMakeWithSeconds(0.5, 600)];
        }
        [p play];
        g_ap_active = YES;
        if (g_ap_picker) g_ap_picker.player = p;
        return 1u;
    }
}

// cmd: 1=pause, 2=resume, 3=seek, 4=volume, 5=mute, 6=stop
uint64_t bt_airplay_control(uint64_t cmd, double val) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        if (!g_ap_player) return 0u;
        if (cmd == 1u) {
            [g_ap_player pause];
        } else if (cmd == 2u) {
            [g_ap_player play];
        } else if (cmd == 3u) {
            double t = val > 0.0 ? val : 0.0;
            CMTime target = CMTimeMakeWithSeconds(t, 600);
            [g_ap_player seekToTime:target toleranceBefore:CMTimeMakeWithSeconds(0.5, 600) toleranceAfter:CMTimeMakeWithSeconds(0.5, 600)];
        } else if (cmd == 4u) {
            float v = (float)(val < 0.0 ? 0.0 : (val > 1.0 ? 1.0 : val));
            g_ap_player.volume = v;
        } else if (cmd == 5u) {
            g_ap_player.muted = (val > 0.5);
        } else if (cmd == 6u) {
            [g_ap_player pause];
            [g_ap_player replaceCurrentItemWithPlayerItem:nil];
            g_ap_active = NO;
        }
        return 1u;
    }
}

// Writes [current_time, duration, state (0=idle,1=playing,2=paused,3=buffering), external_active (0/1), volume]
uint64_t bt_airplay_poll(double *out_stats, uint64_t out_cap) {
    if (![NSThread isMainThread] || !out_stats || out_cap < 5u) return 0u;
    if (!g_ap_active || !g_ap_player) {
        out_stats[0] = 0.0; out_stats[1] = 0.0; out_stats[2] = 0.0; out_stats[3] = 0.0; out_stats[4] = 1.0;
        return 0u;
    }
    @autoreleasepool {
        CMTime cur = g_ap_player.currentTime;
        double ct = (CMTIME_IS_NUMERIC(cur) && !CMTIME_IS_INDEFINITE(cur)) ? CMTimeGetSeconds(cur) : 0.0;
        if (ct < 0.0 || isnan(ct) || isinf(ct)) ct = 0.0;
        double dur = 0.0;
        if (g_ap_player.currentItem) {
            CMTime d = g_ap_player.currentItem.duration;
            if (CMTIME_IS_NUMERIC(d) && !CMTIME_IS_INDEFINITE(d)) {
                double dv = CMTimeGetSeconds(d);
                if (dv > 0.0 && !isnan(dv) && !isinf(dv)) dur = dv;
            }
        }
        double st = 2.0; // paused
        if (g_ap_player.timeControlStatus == AVPlayerTimeControlStatusPlaying) st = 1.0;
        else if (g_ap_player.timeControlStatus == AVPlayerTimeControlStatusWaitingToPlayAtSpecifiedRate) st = 3.0;
        out_stats[0] = ct;
        out_stats[1] = dur;
        out_stats[2] = st;
        out_stats[3] = g_ap_player.externalPlaybackActive ? 1.0 : 0.0;
        out_stats[4] = (double)g_ap_player.volume;
        return 1u;
    }
}

// ============================================================================
// 8. Theme Preference Persistence & Crisp Opul App Icon RGBA Loader
// ============================================================================

static NSString *const kOpulThemeDefaultsKey = @"OpulThemeMode";

// Returns 0 = Dark (default), 1 = Light.
uint64_t bt_theme_load(void) {
    @autoreleasepool {
        NSUserDefaults *ud = [NSUserDefaults standardUserDefaults];
        id val = [ud objectForKey:kOpulThemeDefaultsKey];
        if (!val) return 0u;
        NSInteger m = [ud integerForKey:kOpulThemeDefaultsKey];
        return (m == 1) ? 1u : 0u;
    }
}

uint64_t bt_theme_save(uint64_t mode) {
    @autoreleasepool {
        NSUserDefaults *ud = [NSUserDefaults standardUserDefaults];
        [ud setInteger:(mode == 1u ? 1 : 0) forKey:kOpulThemeDefaultsKey];
        return 1u;
    }
}

static NSImage * _Nullable bt_resolve_opul_icon_image(void) {
    NSString *icnsPath = [[NSBundle mainBundle] pathForResource:@"AppIcon" ofType:@"icns"];
    if (icnsPath.length > 0) {
        NSImage *img = [[NSImage alloc] initWithContentsOfFile:icnsPath];
        if (img && img.isValid) return img;
    }
    NSArray<NSString *> *fallbacks = @[
        @"/Applications/Opul.app/Contents/Resources/AppIcon.icns",
        @"macos/AppIcon.png",
        @"../macos/AppIcon.png",
    ];
    for (NSString *p in fallbacks) {
        if ([[NSFileManager defaultManager] fileExistsAtPath:p]) {
            NSImage *img = [[NSImage alloc] initWithContentsOfFile:p];
            if (img && img.isValid) return img;
        }
    }
    if (bt_running_in_app_bundle() && NSApp && NSApp.applicationIconImage) {
        return NSApp.applicationIconImage;
    }
    return nil;
}

// Rasterizes the Opul app icon into straight sRGB RGBA8 (`size_px * size_px * 4` bytes).
// Returns total bytes written on success, or 0 on failure.
uint64_t bt_load_app_icon_rgba(uint8_t *out_buf, uint64_t out_cap, uint64_t size_px) {
    if (!out_buf || size_px == 0 || size_px > 512u) return 0u;
    uint64_t needed = size_px * size_px * 4u;
    if (out_cap < needed) return 0u;
    @autoreleasepool {
        NSImage *img = bt_resolve_opul_icon_image();
        if (!img) return 0u;

        NSRect rect = NSMakeRect(0.0, 0.0, (CGFloat)size_px, (CGFloat)size_px);
        CGImageRef cgImg = [img CGImageForProposedRect:&rect context:nil hints:@{
            NSImageHintInterpolation: @(NSImageInterpolationHigh),
        }];
        if (!cgImg) return 0u;

        CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        if (!cs) return 0u;
        memset(out_buf, 0, (size_t)needed);
        CGContextRef ctx = CGBitmapContextCreate(
            out_buf,
            (size_t)size_px,
            (size_t)size_px,
            8u,
            (size_t)(size_px * 4u),
            cs,
            (CGBitmapInfo)kCGImageAlphaPremultipliedLast | (CGBitmapInfo)kCGBitmapByteOrder32Big
        );
        CGColorSpaceRelease(cs);
        if (!ctx) return 0u;

        CGContextSetInterpolationQuality(ctx, kCGInterpolationHigh);
        CGContextDrawImage(ctx, CGRectMake(0.0, 0.0, (CGFloat)size_px, (CGFloat)size_px), cgImg);
        CGContextRelease(ctx);

        // Convert premultiplied RGBA8 -> straight sRGB RGBA8 for Metal `MTLPixelFormatRGBA8Unorm_sRGB`
        uint64_t pixels = size_px * size_px;
        for (uint64_t i = 0; i < pixels; i++) {
            uint8_t *px = out_buf + i * 4u;
            uint32_t a = px[3];
            if (a > 0u && a < 255u) {
                uint32_t r = ((uint32_t)px[0] * 255u + (a >> 1)) / a;
                uint32_t g = ((uint32_t)px[1] * 255u + (a >> 1)) / a;
                uint32_t b = ((uint32_t)px[2] * 255u + (a >> 1)) / a;
                px[0] = (uint8_t)(r > 255u ? 255u : r);
                px[1] = (uint8_t)(g > 255u ? 255u : g);
                px[2] = (uint8_t)(b > 255u ? 255u : b);
            }
        }
        return needed;
    }
}
