// Thin, window-local macOS AppKit convenience bridge for Opul Looks (`opul_desktop`).
// Durable OS integrations (Menu Bar, Launch at Login, Media Keys, AirPlay 2, URL open,
// Look supervision & crash recovery) live once in Opul Shell — NOT duplicated in Looks.

#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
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
#include <unistd.h>

static void desk_wake_fd(int32_t fd) {
    if (fd < 0) return;
    uint8_t b = 1;
    (void)write(fd, &b, 1);
}

// ============================================================================
// 1. Native File Picker & Instant Clipboard
// ============================================================================

uint64_t opul_desk_pick_file(uint8_t *out_buf, uint64_t out_cap) {
    if (!out_buf || out_cap < 2 || ![NSThread isMainThread]) return 0;
    @autoreleasepool {
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.canChooseFiles = YES;
        panel.canChooseDirectories = NO;
        panel.allowsMultipleSelection = NO;
        panel.message = @"Choose a .torrent or media file";
        panel.prompt = @"Open";
        if ([panel runModal] != NSModalResponseOK) return 0;
        NSString *path = panel.URL.path;
        if (!path || path.length == 0) return 0;
        const char *cpath = path.UTF8String;
        if (!cpath) return 0;
        size_t len = strlen(cpath);
        if (len == 0 || len >= (size_t)out_cap) return 0;
        memcpy(out_buf, cpath, len);
        return (uint64_t)len;
    }
}

uint64_t opul_desk_read_clipboard(uint8_t *out_buf, uint64_t out_cap) {
    if (!out_buf || out_cap < 2 || ![NSThread isMainThread]) return 0;
    @autoreleasepool {
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        NSString *str = [pb stringForType:NSPasteboardTypeString];
        if (!str || str.length == 0) return 0;
        const char *cstr = str.UTF8String;
        if (!cstr) return 0;
        size_t len = strlen(cstr);
        if (len == 0) return 0;
        if (len >= (size_t)out_cap) {
            len = (size_t)out_cap - 1;
            while (len > 0 && (((unsigned char)cstr[len]) & 0xC0) == 0x80) len--;
        }
        memcpy(out_buf, cstr, len);
        return (uint64_t)len;
    }
}

// ============================================================================
// 2. Window Drag-and-Drop Proxy (Files + magnet: URLs)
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
    desk_wake_fd(fd);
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

static BOOL drop_is_hex_hash(NSString *s) {
    if (!s || s.length != 40) return NO;
    for (NSUInteger i = 0; i < 40; i++) {
        unichar c = [s characterAtIndex:i];
        BOOL ok = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
        if (!ok) return NO;
    }
    return YES;
}

static NSString * _Nullable drop_magnet_from_pb(NSPasteboard *pb) {
    if (!pb) return nil;
    NSString *s = [pb stringForType:NSPasteboardTypeURL] ?: [pb stringForType:NSPasteboardTypeString];
    if (!s) return nil;
    NSString *trimmed = [s stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    if ([[trimmed lowercaseString] hasPrefix:@"magnet:"]) return trimmed;
    if (drop_is_hex_hash(trimmed)) return trimmed;
    return nil;
}

static BOOL drop_pb_accepted(NSPasteboard *pb) {
    if (!pb) return NO;
    if ([pb canReadObjectForClasses:@[[NSURL class]] options:drop_file_url_opts()]) return YES;
    return drop_magnet_from_pb(pb) != nil;
}

@class OpulDropDelegateProxy;
static __weak NSWindow *g_drop_win = nil;
static OpulDropDelegateProxy *g_drop_proxy = nil;
static uint64_t g_drop_epoch = 0;

@interface OpulDropDelegateProxy : NSObject <NSWindowDelegate, NSDraggingDestination>
@property (nonatomic, weak) id<NSWindowDelegate> inner;
@end

@implementation OpulDropDelegateProxy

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

- (void)draggingExited:(id<NSDraggingInfo>)sender { (void)sender; drop_set_hover(0); }
- (void)draggingEnded:(id<NSDraggingInfo>)sender { (void)sender; drop_set_hover(0); }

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
    OpulDropDelegateProxy *proxy = g_drop_proxy;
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
    OpulDropDelegateProxy *proxy = [[OpulDropDelegateProxy alloc] init];
    id<NSWindowDelegate> cur = target.delegate;
    if (cur != proxy) proxy.inner = cur;
    g_drop_proxy = proxy;
    g_drop_win = target;
    target.delegate = proxy;
    [target registerForDraggedTypes:@[NSPasteboardTypeFileURL, NSPasteboardTypeURL, NSPasteboardTypeString]];
    return 1;
}

uint64_t opul_desk_file_drop_attach(const uint8_t *title, uint64_t title_len, int32_t wake_wfd) {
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

void opul_desk_file_drop_detach(void) {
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

uint64_t opul_desk_file_drop_is_hovering(void) {
    pthread_mutex_lock(&g_drop_lock);
    uint64_t v = g_drop_hovering;
    pthread_mutex_unlock(&g_drop_lock);
    return v;
}

uint64_t opul_desk_file_drop_poll(uint8_t *out, uint64_t cap) {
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
// 3. Window Activation, Finder, Trash, Settings, Reduce Motion & App Icon
// ============================================================================

void opul_desk_activate_window(void) {
    if (![NSThread isMainThread]) {
        dispatch_async(dispatch_get_main_queue(), ^{ opul_desk_activate_window(); });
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

uint64_t opul_desk_reveal_path(const uint8_t *path, uint64_t len, uint64_t select_file) {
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

uint64_t opul_desk_trash_path(const uint8_t *path, uint64_t len) {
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

uint64_t opul_desk_open_local_net_settings(void) {
    @autoreleasepool {
        NSURL *url = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork"];
        if (!url) return 0;
        return [[NSWorkspace sharedWorkspace] openURL:url] ? 1u : 0u;
    }
}

uint64_t opul_desk_reduce_motion(void) {
    @autoreleasepool {
        return [NSWorkspace sharedWorkspace].accessibilityDisplayShouldReduceMotion ? 1u : 0u;
    }
}

static NSImage * _Nullable desk_resolve_icon(const uint8_t *res_dir, uint64_t res_len) {
    NSMutableArray<NSString *> *cands = [NSMutableArray array];
    if (res_dir && res_len > 0 && res_len < 4096) {
        NSString *rd = [[NSString alloc] initWithBytes:res_dir length:(NSUInteger)res_len encoding:NSUTF8StringEncoding];
        if (rd.length > 0) {
            [cands addObject:[rd stringByAppendingPathComponent:@"AppIcon.icns"]];
            [cands addObject:[rd stringByAppendingPathComponent:@"AppIcon.png"]];
        }
    }
    NSString *icnsPath = [[NSBundle mainBundle] pathForResource:@"AppIcon" ofType:@"icns"];
    if (icnsPath.length > 0) [cands addObject:icnsPath];
    [cands addObject:@"/Applications/Opul.app/Contents/Resources/AppIcon.icns"];
    [cands addObject:@"macos/AppIcon.png"];
    [cands addObject:@"../../macos/AppIcon.png"];

    for (NSString *p in cands) {
        if ([[NSFileManager defaultManager] fileExistsAtPath:p]) {
            NSImage *img = [[NSImage alloc] initWithContentsOfFile:p];
            if (img && img.isValid) return img;
        }
    }
    return nil;
}

uint64_t opul_desk_install_app_icon(const uint8_t *res_dir, uint64_t res_len) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSImage *img = desk_resolve_icon(res_dir, res_len);
        if (!img || !NSApp) return 0u;
        [NSApp setApplicationIconImage:img];
        return 1u;
    }
}

uint64_t opul_desk_load_app_icon_rgba(const uint8_t *res_dir, uint64_t res_len, uint8_t *out_buf, uint64_t out_cap, uint64_t size_px) {
    if (!out_buf || size_px == 0 || size_px > 512u) return 0u;
    uint64_t needed = size_px * size_px * 4u;
    if (out_cap < needed) return 0u;
    @autoreleasepool {
        NSImage *img = desk_resolve_icon(res_dir, res_len);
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

uint64_t opul_desk_relaunch_bundle(void) {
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
// 4. macOS Window Chrome, Traffic-Light Insets & Window Control Helpers
// ============================================================================

// Desired chrome mode (0 = Overlay, 1 = StandardTitlebar, 2 = HiddenTrafficLights).
// Tracked atomically so --headless-render previews and fullscreen exits stay consistent.
static atomic_uint_fast64_t g_chrome_mode = 0u;
static __weak NSWindow *g_chrome_win = nil;
static NSToolbar *g_chrome_stashed_toolbar = nil;
static id g_chrome_obs_enter_fs = nil;
static id g_chrome_obs_exit_fs = nil;
static id g_chrome_obs_key = nil;
static id g_chrome_obs_demini = nil;

static NSWindow * _Nullable desk_find_window(const uint8_t *title, uint64_t title_len) {
    if (!NSApp) return nil;
    NSString *want = nil;
    if (title && title_len > 0u && title_len <= 256u && !memchr(title, 0, (size_t)title_len)) {
        want = [[NSString alloc] initWithBytes:title length:(NSUInteger)title_len encoding:NSUTF8StringEncoding];
    }
    NSWindow *exact_vis = nil;
    NSWindow *exact_any = nil;
    NSWindow *first_vis = nil;
    NSWindow *first_any = nil;
    for (NSWindow *w in [NSApp windows]) {
        if (!w || [w isKindOfClass:[NSPanel class]]) continue;
        if (!first_any) first_any = w;
        if (w.isVisible && !first_vis) first_vis = w;
        if (want.length > 0 && [w.title isEqualToString:want]) {
            if (w.isVisible) { exact_vis = w; break; }
            if (!exact_any) exact_any = w;
        }
    }
    if (exact_vis) return exact_vis;
    if (exact_any) return exact_any;
    NSWindow *mainW = NSApp.mainWindow;
    if (mainW && ![mainW isKindOfClass:[NSPanel class]]) return mainW;
    return first_vis ?: first_any;
}

static void desk_apply_traffic_hidden(NSWindow *win, BOOL hidden) {
    if (!win) return;
    NSWindowButton btns[3] = { NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton };
    for (int i = 0; i < 3; i++) {
        NSButton *b = [win standardWindowButton:btns[i]];
        if (b) {
            b.hidden = hidden;
            if (!hidden) b.alphaValue = 1.0;
        }
    }
}

static void desk_remove_chrome_observers(void) {
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
    if (g_chrome_obs_enter_fs) { [nc removeObserver:g_chrome_obs_enter_fs]; g_chrome_obs_enter_fs = nil; }
    if (g_chrome_obs_exit_fs)  { [nc removeObserver:g_chrome_obs_exit_fs];  g_chrome_obs_exit_fs = nil; }
    if (g_chrome_obs_key)      { [nc removeObserver:g_chrome_obs_key];      g_chrome_obs_key = nil; }
    if (g_chrome_obs_demini)   { [nc removeObserver:g_chrome_obs_demini];   g_chrome_obs_demini = nil; }
}

static void desk_apply_chrome_main(NSWindow *win, uint64_t mode);

static void desk_ensure_chrome_observers(NSWindow *win) {
    if (!win || g_chrome_win == win) return;
    desk_remove_chrome_observers();
    g_chrome_win = win;
    __weak NSWindow *weakWin = win;
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];

    g_chrome_obs_enter_fs = [nc addObserverForName:NSWindowDidEnterFullScreenNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
        (void)n;
        drop_wake();
    }];
    g_chrome_obs_exit_fs = [nc addObserverForName:NSWindowDidExitFullScreenNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
        (void)n;
        NSWindow *w = weakWin;
        if (!w) return;
        uint64_t m = atomic_load_explicit(&g_chrome_mode, memory_order_acquire);
        desk_apply_chrome_main(w, m);
        dispatch_async(dispatch_get_main_queue(), ^{
            NSWindow *w2 = weakWin;
            if (!w2) return;
            uint64_t m2 = atomic_load_explicit(&g_chrome_mode, memory_order_acquire);
            if (m2 == 2u && (w2.styleMask & NSWindowStyleMaskFullScreen) == 0) {
                desk_apply_traffic_hidden(w2, YES);
            }
            drop_wake();
        });
        drop_wake();
    }];
    g_chrome_obs_key = [nc addObserverForName:NSWindowDidBecomeKeyNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
        (void)n;
        NSWindow *w = weakWin;
        if (!w) return;
        if (atomic_load_explicit(&g_chrome_mode, memory_order_acquire) == 2u && (w.styleMask & NSWindowStyleMaskFullScreen) == 0) {
            desk_apply_traffic_hidden(w, YES);
        }
    }];
    g_chrome_obs_demini = [nc addObserverForName:NSWindowDidDeminiaturizeNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
        (void)n;
        NSWindow *w = weakWin;
        if (!w) return;
        if (atomic_load_explicit(&g_chrome_mode, memory_order_acquire) == 2u && (w.styleMask & NSWindowStyleMaskFullScreen) == 0) {
            desk_apply_traffic_hidden(w, YES);
        }
    }];
}

static void desk_apply_chrome_main(NSWindow *win, uint64_t mode) {
    if (!win) return;
    desk_ensure_chrome_observers(win);
    if ((win.styleMask & NSWindowStyleMaskFullScreen) != 0) {
        // Style mask transitions wait until exiting fullscreen; notification observer re-applies.
        return;
    }

    NSRect curFrame = win.frame;
    if (mode == 1u) {
        // StandardTitlebar: dedicated native macOS titlebar above the content view.
        if (win.toolbar && [win.toolbar.identifier isEqualToString:@"blood.unified"]) {
            g_chrome_stashed_toolbar = win.toolbar;
            win.toolbar = nil;
        }
        BOOL maskChanged = NO;
        if ((win.styleMask & NSWindowStyleMaskFullSizeContentView) != 0) {
            win.styleMask &= ~NSWindowStyleMaskFullSizeContentView;
            maskChanged = YES;
        }
        win.titlebarAppearsTransparent = NO;
        win.titleVisibility = NSWindowTitleVisible;
        desk_apply_traffic_hidden(win, NO);
        if (maskChanged) {
            [win setFrame:curFrame display:YES];
        }
    } else if (mode == 2u) {
        // HiddenTrafficLights: full-size edge-to-edge content with native traffic lights hidden.
        BOOL maskChanged = NO;
        if ((win.styleMask & NSWindowStyleMaskFullSizeContentView) == 0) {
            win.styleMask |= NSWindowStyleMaskFullSizeContentView;
            maskChanged = YES;
        }
        if (g_chrome_stashed_toolbar && !win.toolbar) {
            win.toolbar = g_chrome_stashed_toolbar;
            g_chrome_stashed_toolbar = nil;
            maskChanged = YES;
        }
        win.titlebarAppearsTransparent = YES;
        win.titleVisibility = NSWindowTitleHidden;
        desk_apply_traffic_hidden(win, YES);
        if (maskChanged) {
            [win setFrame:curFrame display:YES];
        }
    } else {
        // Overlay (0): full-size content with transparent titlebar and visible native traffic lights.
        BOOL maskChanged = NO;
        if ((win.styleMask & NSWindowStyleMaskFullSizeContentView) == 0) {
            win.styleMask |= NSWindowStyleMaskFullSizeContentView;
            maskChanged = YES;
        }
        if (g_chrome_stashed_toolbar && !win.toolbar) {
            win.toolbar = g_chrome_stashed_toolbar;
            g_chrome_stashed_toolbar = nil;
            maskChanged = YES;
        }
        win.titlebarAppearsTransparent = YES;
        win.titleVisibility = NSWindowTitleHidden;
        desk_apply_traffic_hidden(win, NO);
        if (maskChanged) {
            [win setFrame:curFrame display:YES];
        }
    }
    drop_wake();
}

uint64_t opul_desk_set_window_chrome(const uint8_t *title, uint64_t title_len, uint64_t mode) {
    if (mode > 2u) mode = 0u;
    atomic_store_explicit(&g_chrome_mode, mode, memory_order_release);
    if (![NSThread isMainThread]) {
        NSString *tcopy = (title && title_len > 0u && title_len <= 256u && !memchr(title, 0, (size_t)title_len))
            ? [[NSString alloc] initWithBytes:title length:(NSUInteger)title_len encoding:NSUTF8StringEncoding]
            : nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                const char *utf8 = tcopy.UTF8String;
                NSWindow *win = desk_find_window((const uint8_t *)utf8, utf8 ? (uint64_t)strlen(utf8) : 0u);
                if (win) desk_apply_chrome_main(win, mode);
            }
        });
        return 1u;
    }
    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 1u; // Headless mode: mode recorded for window_chrome_insets fallback
        desk_apply_chrome_main(win, mode);
        return 1u;
    }
}

uint64_t opul_desk_window_chrome_insets(
    const uint8_t *title,
    uint64_t title_len,
    uint64_t unified_toolbar,
    float *out_vals,
    uint64_t out_len
) {
    if (!out_vals || out_len < 5u) return 0u;
    out_vals[0] = 0.0f;
    out_vals[1] = 0.0f;
    out_vals[2] = 0.0f;
    out_vals[3] = 0.0f;
    out_vals[4] = 0.0f;

    uint64_t mode = atomic_load_explicit(&g_chrome_mode, memory_order_acquire);
    if (![NSThread isMainThread]) {
        if (mode == 0u) {
            out_vals[0] = unified_toolbar ? 52.0f : 32.0f;
            out_vals[1] = unified_toolbar ? 91.0f : 81.0f;
            out_vals[2] = unified_toolbar ? 41.0f : 31.0f;
            out_vals[3] = 1.0f;
        }
        return 5u;
    }

    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) {
            // Headless mode (--headless-render): reflect active WindowChrome mode so
            // offscreen previews reserve the exact macOS traffic-light clearance.
            if (mode == 0u) {
                out_vals[0] = unified_toolbar ? 52.0f : 32.0f;
                out_vals[1] = unified_toolbar ? 91.0f : 81.0f;
                out_vals[2] = unified_toolbar ? 41.0f : 31.0f;
                out_vals[3] = 1.0f;
            }
            return 5u;
        }

        desk_ensure_chrome_observers(win);
        BOOL isFS = (win.styleMask & NSWindowStyleMaskFullScreen) != 0;
        out_vals[4] = isFS ? 1.0f : 0.0f;
        BOOL fullSize = (win.styleMask & NSWindowStyleMaskFullSizeContentView) != 0;
        if (isFS || !fullSize || mode == 1u) {
            return 5u;
        }

        NSButton *btns[3] = {
            [win standardWindowButton:NSWindowCloseButton],
            [win standardWindowButton:NSWindowMiniaturizeButton],
            [win standardWindowButton:NSWindowZoomButton],
        };
        NSView *cv = win.contentView;
        CGFloat cvH = cv ? cv.bounds.size.height : win.frame.size.height;
        if (cvH < 1.0) cvH = win.frame.size.height;

        CGFloat minTopY = 1e9;
        CGFloat maxBotY = 0.0;
        CGFloat maxX = 0.0;
        BOOL anyVisible = NO;

        for (int i = 0; i < 3; i++) {
            NSButton *b = btns[i];
            if (!b || b.isHidden || b.alphaValue <= 0.01) continue;
            anyVisible = YES;
            NSRect rWin = [b convertRect:b.bounds toView:nil];
            NSRect rCv = cv ? [cv convertRect:rWin fromView:nil] : rWin;
            if (NSIsEmptyRect(rCv)) continue;
            CGFloat topY = cvH - NSMaxY(rCv);
            CGFloat botY = cvH - NSMinY(rCv);
            if (topY < 0.0) topY = 0.0;
            if (botY < 0.0) botY = 0.0;
            if (NSMaxX(rCv) > maxX) maxX = NSMaxX(rCv);
            if (topY < minTopY) minTopY = topY;
            if (botY > maxBotY) maxBotY = botY;
        }

        if (!anyVisible) {
            return 5u;
        }

        NSRect lrCv = cv ? [cv convertRect:win.contentLayoutRect fromView:nil] : win.contentLayoutRect;
        CGFloat layoutTitleH = cvH - NSMaxY(lrCv);
        if (layoutTitleH < 0.0) layoutTitleH = 0.0;

        // Symmetric top/bottom margin centers traffic lights vertically on every macOS release.
        CGFloat centeredH = (minTopY < 1e8 && maxBotY > 0.0) ? (minTopY + maxBotY) : 0.0;
        CGFloat titleH = layoutTitleH > centeredH ? layoutTitleH : centeredH;
        CGFloat minBarH = unified_toolbar ? 52.0 : 28.0;
        if (titleH < minBarH) titleH = minBarH;

        CGFloat leftClear = maxX > 1.0 ? ceil(maxX + 12.0) : (unified_toolbar ? 91.0 : 81.0);
        CGFloat botClear = maxBotY > 1.0 ? ceil(maxBotY + 8.0) : (unified_toolbar ? 41.0 : 31.0);

        out_vals[0] = (float)ceil(titleH);
        out_vals[1] = (float)leftClear;
        out_vals[2] = (float)botClear;
        out_vals[3] = 1.0f;
        return 5u;
    }
}

uint64_t opul_desk_window_close(const uint8_t *title, uint64_t title_len) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 0u;
        [win performClose:nil];
        return 1u;
    }
}

uint64_t opul_desk_window_minimize(const uint8_t *title, uint64_t title_len) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 0u;
        [win miniaturize:nil];
        return 1u;
    }
}

uint64_t opul_desk_window_zoom(const uint8_t *title, uint64_t title_len) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 0u;
        [win zoom:nil];
        return 1u;
    }
}

uint64_t opul_desk_window_set_movable_by_bg(const uint8_t *title, uint64_t title_len, uint64_t enabled) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 0u;
        win.movableByWindowBackground = (enabled != 0u);
        return 1u;
    }
}

uint64_t opul_desk_window_start_drag(const uint8_t *title, uint64_t title_len) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 0u;
        NSEvent *ev = [NSApp currentEvent];
        if (!ev) return 0u;
        if (ev.type == NSEventTypeLeftMouseDown || ev.type == NSEventTypeLeftMouseDragged) {
            [win performWindowDragWithEvent:ev];
            return 1u;
        }
        return 0u;
    }
}

// ============================================================================
// 5. Window Frame Continuity Across Look Switches & Reduce Motion Observer
// ============================================================================

static NSString *g_frame_file_path = nil;
static __weak NSWindow *g_frame_win = nil;
static id g_frame_obs_move = nil;
static id g_frame_obs_resize = nil;
static id g_frame_obs_close = nil;
static id g_a11y_obs = nil;
static atomic_uint_fast64_t g_frame_save_gen = 0;

static void desk_save_frame_now(NSWindow *win) {
    if (!win || !g_frame_file_path || g_frame_file_path.length == 0) return;
    if ((win.styleMask & NSWindowStyleMaskFullScreen) != 0) return;
    if (win.isMiniaturized) return;
    NSRect r = win.frame;
    if (r.size.width < 320.0 || r.size.height < 240.0) return;
    NSString *line = [NSString stringWithFormat:@"%.1f %.1f %.1f %.1f\n",
                      (double)r.origin.x, (double)r.origin.y,
                      (double)r.size.width, (double)r.size.height];
    NSString *path = g_frame_file_path;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        @autoreleasepool {
            NSString *dir = [path stringByDeletingLastPathComponent];
            if (dir.length > 0) {
                [[NSFileManager defaultManager] createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:nil];
            }
            [line writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:nil];
        }
    });
}

static void desk_schedule_frame_save(NSWindow *win) {
    if (!win) return;
    uint64_t gen = atomic_fetch_add_explicit(&g_frame_save_gen, 1u, memory_order_acq_rel) + 1u;
    __weak NSWindow *weakWin = win;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(220 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
        if (atomic_load_explicit(&g_frame_save_gen, memory_order_acquire) != gen) return;
        NSWindow *w = weakWin;
        if (w) desk_save_frame_now(w);
    });
}

static void desk_remove_frame_observers(void) {
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
    if (g_frame_obs_move)   { [nc removeObserver:g_frame_obs_move];   g_frame_obs_move = nil; }
    if (g_frame_obs_resize) { [nc removeObserver:g_frame_obs_resize]; g_frame_obs_resize = nil; }
    if (g_frame_obs_close)  { [nc removeObserver:g_frame_obs_close];  g_frame_obs_close = nil; }
    if (g_a11y_obs) {
        [[[NSWorkspace sharedWorkspace] notificationCenter] removeObserver:g_a11y_obs];
        g_a11y_obs = nil;
    }
}

static void desk_restore_frame_clamped(NSWindow *win) {
    if (!win || !g_frame_file_path || g_frame_file_path.length == 0) return;
    NSString *txt = [NSString stringWithContentsOfFile:g_frame_file_path encoding:NSUTF8StringEncoding error:nil];
    if (!txt || txt.length == 0) return;
    double x = 0.0, y = 0.0, w = 0.0, h = 0.0;
    if (sscanf(txt.UTF8String, "%lf %lf %lf %lf", &x, &y, &w, &h) != 4) return;
    if (!isfinite(x) || !isfinite(y) || !isfinite(w) || !isfinite(h)) return;
    if (w < 320.0 || h < 240.0 || w > 8192.0 || h > 4608.0) return;

    NSSize minSz = win.minSize;
    if (minSz.width > 0.0 && w < minSz.width) w = minSz.width;
    if (minSz.height > 0.0 && h < minSz.height) h = minSz.height;

    NSRect saved = NSMakeRect((CGFloat)x, (CGFloat)y, (CGFloat)w, (CGFloat)h);
    NSScreen *bestScreen = nil;
    CGFloat bestArea = 0.0;
    for (NSScreen *scr in [NSScreen screens]) {
        NSRect inter = NSIntersectionRect(saved, scr.visibleFrame);
        CGFloat area = inter.size.width * inter.size.height;
        if (area > bestArea) {
            bestArea = area;
            bestScreen = scr;
        }
    }
    if (!bestScreen) bestScreen = win.screen ?: [NSScreen mainScreen];
    if (bestScreen) {
        NSRect vf = bestScreen.visibleFrame;
        if (saved.size.width > vf.size.width) saved.size.width = vf.size.width;
        if (saved.size.height > vf.size.height) saved.size.height = vf.size.height;
        if (NSMaxX(saved) > NSMaxX(vf)) saved.origin.x = NSMaxX(vf) - saved.size.width;
        if (saved.origin.x < vf.origin.x) saved.origin.x = vf.origin.x;
        if (NSMaxY(saved) > NSMaxY(vf)) saved.origin.y = NSMaxY(vf) - saved.size.height;
        if (saved.origin.y < vf.origin.y) saved.origin.y = vf.origin.y;
    }
    [win setFrame:saved display:YES];
}

uint64_t opul_desk_bind_window_frame(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *state_dir, uint64_t state_dir_len
) {
    if (![NSThread isMainThread]) return 0u;
    if (!state_dir || state_dir_len == 0 || state_dir_len > 3800 || memchr(state_dir, 0, (size_t)state_dir_len)) return 0u;
    @autoreleasepool {
        NSString *sd = [[NSString alloc] initWithBytes:state_dir length:(NSUInteger)state_dir_len encoding:NSUTF8StringEncoding];
        if (sd.length == 0) return 0u;
        g_frame_file_path = [sd stringByAppendingPathComponent:@"window-frame.txt"];

        NSWindow *win = desk_find_window(title, title_len);
        if (!win) return 1u; // Headless render mode

        desk_restore_frame_clamped(win);

        if (g_frame_win != win) {
            desk_remove_frame_observers();
            g_frame_win = win;
            __weak NSWindow *weakWin = win;
            NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
            g_frame_obs_move = [nc addObserverForName:NSWindowDidMoveNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
                (void)n;
                NSWindow *w = weakWin;
                if (w) desk_schedule_frame_save(w);
            }];
            g_frame_obs_resize = [nc addObserverForName:NSWindowDidResizeNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
                (void)n;
                NSWindow *w = weakWin;
                if (w) desk_schedule_frame_save(w);
            }];
            g_frame_obs_close = [nc addObserverForName:NSWindowWillCloseNotification object:win queue:[NSOperationQueue mainQueue] usingBlock:^(NSNotification *n) {
                (void)n;
                NSWindow *w = weakWin;
                if (w) desk_save_frame_now(w);
                desk_remove_frame_observers();
                g_frame_win = nil;
            }];
            g_a11y_obs = [[[NSWorkspace sharedWorkspace] notificationCenter]
                addObserverForName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification
                            object:nil
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification *n) {
                            (void)n;
                            drop_wake();
                        }];
        }
        return 1u;
    }
}
