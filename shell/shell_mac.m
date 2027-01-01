// Thin, dependable macOS Shell host bridge (`shell/shell_mac.m`).
// Owns durable OS integrations that survive Look switches and Look crashes:
// - Accessory NSApplication (resident menu bar agent, zero duplicate Dock icon)
// - macOS reopen & URL/file open routing (`magnet:` links & `.torrent` files)
// - Resident NSStatusItem Menu Bar with Looks switcher & unbreakable Reset to Default
// - Hardware Media Keys & Control Center Now Playing (`MediaPlayer.framework`)
// - Durable macOS AirPlay 2 host (`AVPlayer` + `AVRoutePickerView`)
// - Launch at Login (`SMAppService`) & bundle relaunch
// - Process-group Look supervisor (`posix_spawn`, `waitpid`, `SIGCHLD` wake, `NSRunningApplication`)

#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <AVKit/AVKit.h>
#import <CoreMedia/CoreMedia.h>
#import <Foundation/Foundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <ServiceManagement/ServiceManagement.h>
#include <dispatch/dispatch.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <math.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

static atomic_int g_sh_wake_wfd = -1;
static dispatch_source_t g_sh_wake_src = nil;

static void sh_wake(void) {
    int32_t fd = atomic_load_explicit(&g_sh_wake_wfd, memory_order_acquire);
    if (fd >= 0) {
        uint8_t b = 1;
        (void)write(fd, &b, 1);
    }
}

static void sh_sigchld_handler(int sig) {
    (void)sig;
    int saved = errno;
    int32_t fd = atomic_load_explicit(&g_sh_wake_wfd, memory_order_acquire);
    if (fd >= 0) {
        uint8_t b = 1;
        (void)write(fd, &b, 1);
    }
    errno = saved;
}

// ============================================================================
// 1. Accessory NSApplication Delegate (Reopen + magnet:/torrent URL open)
// ============================================================================

static pthread_mutex_t g_open_lock = PTHREAD_MUTEX_INITIALIZER;
static NSMutableArray<NSString *> *g_open_queue = nil;
static atomic_uint_fast32_t g_reopen_count = 0;

static void sh_push_open_str(NSString *s) {
    if (!s || s.length == 0) return;
    pthread_mutex_lock(&g_open_lock);
    if (!g_open_queue) g_open_queue = [[NSMutableArray alloc] init];
    if (g_open_queue.count < 64) {
        [g_open_queue addObject:s];
    }
    pthread_mutex_unlock(&g_open_lock);
    sh_wake();
}

@interface OpulShellAppDelegate : NSObject <NSApplicationDelegate>
@end

@implementation OpulShellAppDelegate

- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)flag {
    (void)sender;
    (void)flag;
    atomic_fetch_add_explicit(&g_reopen_count, 1u, memory_order_release);
    sh_wake();
    return NO;
}

- (void)application:(NSApplication *)application openURLs:(NSArray<NSURL *> *)urls {
    (void)application;
    for (NSURL *u in urls) {
        if (!u) continue;
        if (u.isFileURL) {
            NSString *p = u.URLByResolvingSymlinksInPath.path ?: u.path;
            if (p.length > 0) sh_push_open_str(p);
        } else if (u.absoluteString.length > 0) {
            sh_push_open_str(u.absoluteString);
        }
    }
}

- (BOOL)application:(NSApplication *)sender openFile:(NSString *)filename {
    (void)sender;
    if (filename.length > 0) {
        sh_push_open_str(filename);
        return YES;
    }
    return NO;
}

- (void)application:(NSApplication *)sender openFiles:(NSArray<NSString *> *)filenames {
    (void)sender;
    for (NSString *f in filenames) {
        if (f.length > 0) sh_push_open_str(f);
    }
    [sender replyToOpenOrPrint:NSApplicationDelegateReplySuccess];
}

@end

static OpulShellAppDelegate *g_sh_delegate = nil;

uint64_t opul_sh_app_init(int32_t wake_rfd, int32_t wake_wfd) {
    atomic_store_explicit(&g_sh_wake_wfd, wake_wfd, memory_order_release);

    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = sh_sigchld_handler;
    sa.sa_flags = SA_RESTART | SA_NOCLDSTOP;
    sigemptyset(&sa.sa_mask);
    (void)sigaction(SIGCHLD, &sa, NULL);
    signal(SIGPIPE, SIG_IGN);

    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        if (!g_sh_delegate) {
            g_sh_delegate = [[OpulShellAppDelegate alloc] init];
            app.delegate = g_sh_delegate;
        }
        [app finishLaunching];

        if (wake_rfd >= 0 && !g_sh_wake_src) {
            g_sh_wake_src = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, (uintptr_t)wake_rfd, 0, dispatch_get_main_queue());
            if (g_sh_wake_src) {
                dispatch_source_set_event_handler(g_sh_wake_src, ^{
                    @autoreleasepool {
                        NSEvent *ev = [NSEvent otherEventWithType:NSEventTypeApplicationDefined
                                                         location:NSZeroPoint
                                                    modifierFlags:0
                                                        timestamp:0
                                                     windowNumber:0
                                                          context:nil
                                                          subtype:0
                                                            data1:0
                                                            data2:0];
                        if (ev) [NSApp postEvent:ev atStart:NO];
                    }
                });
                dispatch_resume(g_sh_wake_src);
            }
        }
        return 1u;
    }
}

void opul_sh_app_pump(int32_t timeout_ms) {
    @autoreleasepool {
        double secs = (timeout_ms > 0) ? ((double)timeout_ms / 1000.0) : 0.05;
        NSDate *until = [NSDate dateWithTimeIntervalSinceNow:secs];
        NSEvent *ev = [NSApp nextEventMatchingMask:NSEventMaskAny
                                         untilDate:until
                                            inMode:NSDefaultRunLoopMode
                                           dequeue:YES];
        if (ev) {
            if (ev.type != NSEventTypeApplicationDefined) {
                [NSApp sendEvent:ev];
            }
            for (int i = 0; i < 64; i++) {
                NSEvent *more = [NSApp nextEventMatchingMask:NSEventMaskAny
                                                   untilDate:[NSDate distantPast]
                                                      inMode:NSDefaultRunLoopMode
                                                     dequeue:YES];
                if (!more) break;
                if (more.type != NSEventTypeApplicationDefined) {
                    [NSApp sendEvent:more];
                }
            }
            [NSApp updateWindows];
        }
    }
}

uint64_t opul_sh_poll_reopen(void) {
    return (uint64_t)atomic_exchange_explicit(&g_reopen_count, 0u, memory_order_acq_rel);
}

uint64_t opul_sh_poll_open_url(uint8_t *out_buf, uint64_t out_cap) {
    if (!out_buf || out_cap == 0) return 0;
    @autoreleasepool {
        uint64_t written = 0;
        pthread_mutex_lock(&g_open_lock);
        while (g_open_queue.count > 0) {
            NSString *s = g_open_queue.firstObject;
            [g_open_queue removeObjectAtIndex:0];
            NSData *d = [s dataUsingEncoding:NSUTF8StringEncoding];
            if (d && d.length > 0 && (uint64_t)d.length <= out_cap) {
                memcpy(out_buf, d.bytes, d.length);
                written = (uint64_t)d.length;
                break;
            }
        }
        pthread_mutex_unlock(&g_open_lock);
        return written;
    }
}

// ============================================================================
// 2. Process-Group Look Supervisor (`posix_spawn`, `waitpid`, `kill`)
// ============================================================================

static char *sh_dup_slice(const uint8_t *p, uint64_t len) {
    char *s = (char *)malloc((size_t)len + 1u);
    if (!s) return NULL;
    if (len > 0 && p) memcpy(s, p, (size_t)len);
    s[len] = '\0';
    return s;
}

/// Spawns a Look binary in its own process group, redirecting stdout/stderr to `log_path`.
/// `env_block` is newline-separated `KEY=VALUE` entries merged over current `environ`.
int32_t opul_sh_spawn_look(
    const uint8_t *bin_bytes, uint64_t bin_len,
    const uint8_t *cwd_bytes, uint64_t cwd_len,
    const uint8_t *log_bytes, uint64_t log_len,
    const uint8_t *env_bytes, uint64_t env_len
) {
    if (!bin_bytes || bin_len == 0) return -1;
    char *bin = sh_dup_slice(bin_bytes, bin_len);
    char *cwd = (cwd_bytes && cwd_len > 0) ? sh_dup_slice(cwd_bytes, cwd_len) : NULL;
    char *logp = (log_bytes && log_len > 0) ? sh_dup_slice(log_bytes, log_len) : NULL;
    char *env_raw = (env_bytes && env_len > 0) ? sh_dup_slice(env_bytes, env_len) : NULL;
    if (!bin) {
        free(cwd); free(logp); free(env_raw);
        return -1;
    }

    // Build merged envp: existing environ + overrides
    size_t base_cnt = 0;
    if (environ) {
        while (environ[base_cnt]) base_cnt++;
    }
    size_t extra_cnt = 0;
    char *extra_items[64];
    if (env_raw) {
        char *cur = env_raw;
        while (*cur && extra_cnt < 64) {
            char *nl = strchr(cur, '\n');
            if (nl) *nl = '\0';
            if (strchr(cur, '=')) {
                extra_items[extra_cnt++] = cur;
            }
            if (!nl) break;
            cur = nl + 1;
        }
    }

    char **envp = (char **)calloc(base_cnt + extra_cnt + 1u, sizeof(char *));
    if (!envp) {
        free(bin); free(cwd); free(logp); free(env_raw);
        return -1;
    }
    size_t out_n = 0;
    for (size_t i = 0; i < base_cnt; i++) {
        const char *e = environ[i];
        const char *eq = strchr(e, '=');
        bool overridden = false;
        if (eq) {
            size_t klen = (size_t)(eq - e) + 1u;
            for (size_t j = 0; j < extra_cnt; j++) {
                if (strncmp(e, extra_items[j], klen) == 0) {
                    overridden = true;
                    break;
                }
            }
        }
        if (!overridden) envp[out_n++] = environ[i];
    }
    for (size_t j = 0; j < extra_cnt; j++) {
        envp[out_n++] = extra_items[j];
    }
    envp[out_n] = NULL;

    posix_spawnattr_t attr;
    posix_spawn_file_actions_t fa;
    if (posix_spawnattr_init(&attr) != 0) {
        free(envp); free(bin); free(cwd); free(logp); free(env_raw);
        return -1;
    }
    short flags = POSIX_SPAWN_SETPGROUP;
#ifdef POSIX_SPAWN_CLOEXEC_DEFAULT
    flags |= POSIX_SPAWN_CLOEXEC_DEFAULT;
#endif
    (void)posix_spawnattr_setflags(&attr, flags);
    (void)posix_spawnattr_setpgroup(&attr, 0);

    if (posix_spawn_file_actions_init(&fa) != 0) {
        posix_spawnattr_destroy(&attr);
        free(envp); free(bin); free(cwd); free(logp); free(env_raw);
        return -1;
    }
    (void)posix_spawn_file_actions_addopen(&fa, 0, "/dev/null", O_RDONLY, 0);
    if (logp) {
        (void)posix_spawn_file_actions_addopen(&fa, 1, logp, O_WRONLY | O_CREAT | O_TRUNC, 0600);
        (void)posix_spawn_file_actions_adddup2(&fa, 1, 2);
    } else {
        (void)posix_spawn_file_actions_addopen(&fa, 1, "/dev/null", O_WRONLY, 0);
        (void)posix_spawn_file_actions_addopen(&fa, 2, "/dev/null", O_WRONLY, 0);
    }
    if (cwd) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        (void)posix_spawn_file_actions_addchdir_np(&fa, cwd);
#pragma clang diagnostic pop
    }

    char *argv[] = { bin, NULL };
    pid_t child = 0;
    int rc = posix_spawn(&child, bin, &fa, &attr, argv, envp);

    posix_spawn_file_actions_destroy(&fa);
    posix_spawnattr_destroy(&attr);
    free(envp);
    free(bin);
    free(cwd);
    free(logp);
    free(env_raw);

    return (rc == 0 && child > 0) ? (int32_t)child : -1;
}

/// Non-blocking waitpid on a specific Look PID.
/// Returns: 0 = still running, 1 = reaped (fills out_info[0]=clean_exit, [1]=exit_code, [2]=signal), 2 = unknown pid.
uint64_t opul_sh_wait_child_nb(int32_t pid, int64_t *out_info, uint64_t out_cap) {
    if (pid <= 0 || !out_info || out_cap < 3u) return 2u;
    int status = 0;
    pid_t rc = waitpid((pid_t)pid, &status, WNOHANG);
    if (rc == 0) return 0u;
    if (rc < 0) return 2u;
    if (WIFEXITED(status)) {
        int code = WEXITSTATUS(status);
        out_info[0] = (code == 0) ? 1 : 0;
        out_info[1] = (int64_t)code;
        out_info[2] = 0;
    } else if (WIFSIGNALED(status)) {
        out_info[0] = 0;
        out_info[1] = -1;
        out_info[2] = (int64_t)WTERMSIG(status);
    } else {
        out_info[0] = 0;
        out_info[1] = -1;
        out_info[2] = 0;
    }
    return 1u;
}

int32_t opul_sh_signal_pgroup(int32_t pid, int32_t sig) {
    if (pid <= 0) return -1;
    if (kill((pid_t)(-pid), sig) == 0) return 0;
    return kill((pid_t)pid, sig) == 0 ? 0 : -1;
}

uint64_t opul_sh_pid_alive(int32_t pid) {
    if (pid <= 0) return 0u;
    return (kill((pid_t)pid, 0) == 0) ? 1u : 0u;
}

uint64_t opul_sh_activate_pid(int32_t pid) {
    if (pid <= 0 || ![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:(pid_t)pid];
        if (!app) return 0u;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        return [app activateWithOptions:NSApplicationActivateIgnoringOtherApps] ? 1u : 0u;
#pragma clang diagnostic pop
    }
}

// ============================================================================
// 3. Resident Menu Bar Extra (`NSStatusItem`, declarative TSV from Blood)
// ============================================================================

#define SH_STATUS_RING_CAP  32u
#define SH_STATUS_RING_MASK (SH_STATUS_RING_CAP - 1u)

@interface OpulShStatusCtrl : NSObject <NSMenuDelegate> {
@public
    uint32_t             ring[SH_STATUS_RING_CAP];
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

@implementation OpulShStatusCtrl
- (void)pushCmd:(uint32_t)cmd {
    uint32_t wi = atomic_load_explicit(&w, memory_order_relaxed);
    uint32_t ri = atomic_load_explicit(&r, memory_order_acquire);
    if ((wi - ri) < SH_STATUS_RING_CAP) {
        ring[wi & SH_STATUS_RING_MASK] = cmd;
        atomic_store_explicit(&w, wi + 1u, memory_order_release);
        if (wake_fd >= 0) {
            uint8_t b = 1;
            (void)write(wake_fd, &b, 1);
        }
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

static void sh_apply_menu_symbol(NSMenuItem *mi, NSString * _Nullable symbol, NSString * _Nullable tint) {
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

static NSMenuItem *sh_make_menu_item(OpulShStatusCtrl *ctrl, NSString *title, NSInteger tag,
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

static NSImage * _Nullable sh_menubar_symbol(NSString *name, NSString *desc) {
    NSImage *img = [NSImage imageWithSystemSymbolName:name accessibilityDescription:desc];
    if (!img) return nil;
    NSImageSymbolConfiguration *cfg = [NSImageSymbolConfiguration configurationWithPointSize:14.0 weight:NSFontWeightMedium];
    img = [img imageWithSymbolConfiguration:cfg] ?: img;
    img.template = YES;
    return img;
}

static NSImage *sh_opul_menubar_icon(void) {
    NSImage *img = [NSImage imageWithSize:NSMakeSize(16.0, 16.0) flipped:NO drawingHandler:^BOOL(NSRect dstRect) {
        (void)dstRect;
        [[NSColor blackColor] setStroke];
        [[NSColor blackColor] setFill];
        NSBezierPath *frame = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(1.5, 1.5, 13.0, 13.0) xRadius:3.8 yRadius:3.8];
        frame.lineWidth = 1.5;
        [frame stroke];
        NSBezierPath *wave = [NSBezierPath bezierPath];
        [wave moveToPoint:NSMakePoint(4.6, 5.2)];
        [wave curveToPoint:NSMakePoint(11.4, 10.8)
             controlPoint1:NSMakePoint(6.6, 10.6)
             controlPoint2:NSMakePoint(9.4, 5.4)];
        wave.lineWidth = 1.65;
        wave.lineCapStyle = NSLineCapStyleRound;
        [wave stroke];
        NSBezierPath *dot = [NSBezierPath bezierPathWithOvalInRect:NSMakeRect(9.7, 4.3, 2.0, 2.0)];
        [dot fill];
        return YES;
    }];
    img.template = YES;
    img.accessibilityDescription = @"Opul";
    return img;
}

uint64_t opul_sh_status_open(int32_t wake_wfd) {
    if (![NSThread isMainThread]) return 0;
    @autoreleasepool {
        OpulShStatusCtrl *ctrl = [[OpulShStatusCtrl alloc] init];
        atomic_init(&ctrl->w, 0u);
        atomic_init(&ctrl->r, 0u);
        ctrl->wake_fd = wake_wfd;
        ctrl->last_mode = UINT64_MAX;
        ctrl.lastTitle = @"";
        NSStatusItem *item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
        item.button.font = [NSFont monospacedDigitSystemFontOfSize:12.0 weight:NSFontWeightMedium];
        NSImage *sym = sh_opul_menubar_icon();
        if (sym) {
            item.button.image = sym;
            item.button.imagePosition = NSImageLeading;
        } else {
            item.button.title = @"Opul";
        }
        NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Opul"];
        menu.autoenablesItems = NO;
        menu.delegate = ctrl;
        [menu addItem:sh_make_menu_item(ctrl, @"Show Opul", 1, @"", 0, YES, NO)];
        [menu addItem:[NSMenuItem separatorItem]];
        [menu addItem:sh_make_menu_item(ctrl, @"Quit Opul", 99, @"q", NSEventModifierFlagCommand, YES, NO)];
        item.menu = menu;
        ctrl.item = item;
        return (uint64_t)(uintptr_t)CFBridgingRetain(ctrl);
    }
}

uint64_t opul_sh_status_set_mode(uint64_t handle, uint64_t mode) {
    if (!handle || ![NSThread isMainThread]) return 0;
    OpulShStatusCtrl *ctrl = (__bridge OpulShStatusCtrl *)(void *)(uintptr_t)handle;
    if (ctrl->last_mode == mode) return 1u;
    ctrl->last_mode = mode;
    @autoreleasepool {
        NSStatusBarButton *btn = ctrl.item.button;
        if (mode == 2u) {
            NSImage *sym = sh_menubar_symbol(@"tv.fill", @"Casting");
            if (sym) btn.image = sym;
            btn.contentTintColor = [NSColor controlAccentColor];
        } else if (mode == 3u) {
            NSImage *sym = sh_menubar_symbol(@"exclamationmark.triangle.fill", @"Attention needed");
            if (sym) btn.image = sym;
            btn.contentTintColor = [NSColor systemOrangeColor];
        } else if (mode == 1u) {
            NSImage *sym = sh_menubar_symbol(@"arrow.down.circle.fill", @"Downloading");
            if (sym) btn.image = sym;
            btn.contentTintColor = nil;
        } else {
            NSImage *sym = sh_opul_menubar_icon();
            if (sym) btn.image = sym;
            btn.contentTintColor = nil;
        }
        return 1u;
    }
}

uint64_t opul_sh_status_set_title(uint64_t handle, const uint8_t *title, uint64_t len) {
    if (!handle || (len > 0 && !title) || ![NSThread isMainThread]) return 0;
    OpulShStatusCtrl *ctrl = (__bridge OpulShStatusCtrl *)(void *)(uintptr_t)handle;
    @autoreleasepool {
        NSString *next = (len == 0) ? @"" : [[NSString alloc] initWithBytes:title length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (!next) return 0;
        if ([ctrl.lastTitle isEqualToString:next]) return 1u;
        ctrl.lastTitle = next;
        ctrl.item.button.title = next.length > 0 ? [@" " stringByAppendingString:next] : @"";
        return 1u;
    }
}

uint64_t opul_sh_status_set_menu(uint64_t handle, const uint8_t *spec, uint64_t len) {
    if (!handle || !spec || len == 0 || memchr(spec, 0, (size_t)len) != NULL || ![NSThread isMainThread]) return 0;
    OpulShStatusCtrl *ctrl = (__bridge OpulShStatusCtrl *)(void *)(uintptr_t)handle;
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
                [cur addItem:sh_make_menu_item(ctrl, cols[1], 0, @"", 0, NO, NO)];
            } else if ([kind isEqualToString:@"B"] && cols.count >= 2) {
                NSMenuItem *parent = [[NSMenuItem alloc] initWithTitle:cols[1] action:nil keyEquivalent:@""];
                if (cols.count >= 3) sh_apply_menu_symbol(parent, cols[2], cols.count >= 4 ? cols[3] : nil);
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
                NSMenuItem *mi = sh_make_menu_item(ctrl, cols[6], tag, cols[4], mods,
                                                   [cols[3] isEqualToString:@"1"],
                                                   [cols[2] isEqualToString:@"1"]);
                if (cols.count >= 8) sh_apply_menu_symbol(mi, cols[7], cols.count >= 9 ? cols[8] : nil);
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

uint64_t opul_sh_status_poll(uint64_t handle) {
    if (!handle) return 0;
    OpulShStatusCtrl *ctrl = (__bridge OpulShStatusCtrl *)(void *)(uintptr_t)handle;
    uint32_t ri = atomic_load_explicit(&ctrl->r, memory_order_relaxed);
    uint32_t wi = atomic_load_explicit(&ctrl->w, memory_order_acquire);
    if (ri == wi) return 0;
    uint32_t cmd = ctrl->ring[ri & SH_STATUS_RING_MASK];
    atomic_store_explicit(&ctrl->r, ri + 1u, memory_order_release);
    return (uint64_t)cmd;
}

uint64_t opul_sh_status_close(uint64_t handle) {
    if (!handle) return 0;
    @autoreleasepool {
        OpulShStatusCtrl *ctrl = (__bridge_transfer OpulShStatusCtrl *)(void *)(uintptr_t)handle;
        ctrl.pendingMenu = nil;
        if (ctrl.item) {
            ctrl.item.menu.delegate = nil;
            [[NSStatusBar systemStatusBar] removeStatusItem:ctrl.item];
            ctrl.item = nil;
        }
    }
    return 1u;
}

// ============================================================================
// 4. Durable Media Keys & Control Center Now Playing (`MediaPlayer.framework`)
// ============================================================================

#define SH_MK_RING_CAP  16u
#define SH_MK_RING_MASK (SH_MK_RING_CAP - 1u)

typedef struct {
    uint32_t cmd; // 1=toggle, 2=play, 3=pause, 4=back15, 5=fwd15, 6=seek, 7=next
    double   val;
} ShMediaEvt;

static ShMediaEvt g_mk_ring[SH_MK_RING_CAP];
static atomic_uint_fast32_t g_mk_w = 0;
static atomic_uint_fast32_t g_mk_r = 0;
static BOOL g_mk_inited = NO;
static BOOL g_mk_active = NO;
static BOOL g_mk_playing = NO;
static BOOL g_mk_has_next = NO;
static double g_mk_last_elapsed = -100.0;
static double g_mk_last_dur = -1.0;
static NSString *g_mk_last_title = nil;
static NSString *g_mk_last_artist = nil;

static void sh_mk_push(uint32_t cmd, double val) {
    uint32_t wi = atomic_load_explicit(&g_mk_w, memory_order_relaxed);
    uint32_t ri = atomic_load_explicit(&g_mk_r, memory_order_acquire);
    if ((wi - ri) < SH_MK_RING_CAP) {
        g_mk_ring[wi & SH_MK_RING_MASK].cmd = cmd;
        g_mk_ring[wi & SH_MK_RING_MASK].val = val;
        atomic_store_explicit(&g_mk_w, wi + 1u, memory_order_release);
        sh_wake();
    }
}

static void sh_mk_set_enabled(BOOL enabled, BOOL has_next) {
    MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
    cc.togglePlayPauseCommand.enabled = enabled;
    cc.playCommand.enabled = enabled;
    cc.pauseCommand.enabled = enabled;
    cc.skipBackwardCommand.enabled = enabled;
    cc.skipForwardCommand.enabled = enabled;
    cc.changePlaybackPositionCommand.enabled = enabled;
    cc.nextTrackCommand.enabled = (enabled && has_next);
}

uint64_t opul_sh_media_keys_init(void) {
    if (![NSThread isMainThread] || g_mk_inited) return 1u;
    g_mk_inited = YES;
    @autoreleasepool {
        MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
        cc.skipBackwardCommand.preferredIntervals = @[@15];
        cc.skipForwardCommand.preferredIntervals = @[@15];

        [cc.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event; sh_mk_push(1u, 0.0); return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event; sh_mk_push(2u, 0.0); return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event; sh_mk_push(3u, 0.0); return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.skipBackwardCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            MPSkipIntervalCommandEvent *se = [event isKindOfClass:[MPSkipIntervalCommandEvent class]] ? (MPSkipIntervalCommandEvent *)event : nil;
            sh_mk_push(4u, (se && se.interval > 0.0) ? se.interval : 15.0);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.skipForwardCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            MPSkipIntervalCommandEvent *se = [event isKindOfClass:[MPSkipIntervalCommandEvent class]] ? (MPSkipIntervalCommandEvent *)event : nil;
            sh_mk_push(5u, (se && se.interval > 0.0) ? se.interval : 15.0);
            return MPRemoteCommandHandlerStatusSuccess;
        }];
        [cc.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            if ([event isKindOfClass:[MPChangePlaybackPositionCommandEvent class]]) {
                MPChangePlaybackPositionCommandEvent *pe = (MPChangePlaybackPositionCommandEvent *)event;
                sh_mk_push(6u, pe.positionTime);
                return MPRemoteCommandHandlerStatusSuccess;
            }
            return MPRemoteCommandHandlerStatusCommandFailed;
        }];
        [cc.nextTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event; sh_mk_push(7u, 0.0); return MPRemoteCommandHandlerStatusSuccess;
        }];
        sh_mk_set_enabled(NO, NO);
    }
    return 1u;
}

uint64_t opul_sh_media_keys_update(
    const uint8_t *title, uint64_t title_len,
    const uint8_t *artist, uint64_t artist_len,
    double duration, double elapsed,
    uint64_t playing, uint64_t active, uint64_t has_next
) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        if (!g_mk_inited) (void)opul_sh_media_keys_init();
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
                sh_mk_set_enabled(NO, NO);
                MPNowPlayingInfoCenter *np = [MPNowPlayingInfoCenter defaultCenter];
                np.nowPlayingInfo = nil;
                np.playbackState = MPNowPlayingPlaybackStateStopped;
            }
            return 1u;
        }
        NSString *t = (title && title_len > 0)
            ? [[NSString alloc] initWithBytes:title length:(NSUInteger)title_len encoding:NSUTF8StringEncoding] : @"Opul";
        NSString *a = (artist && artist_len > 0)
            ? [[NSString alloc] initWithBytes:artist length:(NSUInteger)artist_len encoding:NSUTF8StringEncoding] : @"TV Cast";
        BOOL pl = (playing != 0u);
        BOOL hn = (has_next != 0u);
        BOOL same = g_mk_active && g_mk_playing == pl && g_mk_has_next == hn
            && [g_mk_last_title isEqualToString:t] && [g_mk_last_artist isEqualToString:a]
            && fabs(duration - g_mk_last_dur) < 1.0 && fabs(elapsed - g_mk_last_elapsed) < 1.5;
        if (same) return 1u;

        g_mk_active = YES; g_mk_playing = pl; g_mk_has_next = hn;
        g_mk_last_title = t; g_mk_last_artist = a; g_mk_last_dur = duration; g_mk_last_elapsed = elapsed;
        sh_mk_set_enabled(YES, hn);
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

uint64_t opul_sh_media_keys_poll(double *out_val, uint64_t out_cap) {
    uint32_t ri = atomic_load_explicit(&g_mk_r, memory_order_relaxed);
    uint32_t wi = atomic_load_explicit(&g_mk_w, memory_order_acquire);
    if (ri == wi) return 0u;
    ShMediaEvt ev = g_mk_ring[ri & SH_MK_RING_MASK];
    atomic_store_explicit(&g_mk_r, ri + 1u, memory_order_release);
    if (out_val && out_cap >= 1u) out_val[0] = ev.val;
    return (uint64_t)ev.cmd;
}

// ============================================================================
// 5. Durable macOS AirPlay 2 Host (`AVPlayer` + invisible anchor `AVRoutePickerView`)
// ============================================================================

static AVPlayer *g_ap_player = nil;
static NSPanel *g_ap_anchor = nil;
static AVRoutePickerView *g_ap_picker = nil;
static BOOL g_ap_active = NO;

static NSButton * _Nullable sh_find_button_in(NSView *v) {
    if (!v) return nil;
    for (NSView *sub in v.subviews) {
        if ([sub isKindOfClass:[NSButton class]]) return (NSButton *)sub;
        NSButton *nested = sh_find_button_in(sub);
        if (nested) return nested;
    }
    return nil;
}

static AVPlayer *sh_ensure_airplay_player(void) {
    if (!g_ap_player) {
        g_ap_player = [[AVPlayer alloc] init];
        g_ap_player.allowsExternalPlayback = YES;
        g_ap_player.automaticallyWaitsToMinimizeStalling = YES;
    }
    return g_ap_player;
}

uint64_t opul_sh_airplay_show_picker(double x, double y) {
    (void)x;
    (void)y;
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        AVPlayer *p = sh_ensure_airplay_player();
        NSPoint loc = [NSEvent mouseLocation];
        NSRect frame = NSMakeRect(loc.x - 12.0, loc.y - 12.0, 24.0, 24.0);
        if (!g_ap_anchor) {
            g_ap_anchor = [[NSPanel alloc] initWithContentRect:frame
                                                     styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
                                                       backing:NSBackingStoreBuffered
                                                         defer:NO];
            g_ap_anchor.opaque = NO;
            g_ap_anchor.backgroundColor = [NSColor clearColor];
            g_ap_anchor.level = NSFloatingWindowLevel;
            g_ap_anchor.hasShadow = NO;
            g_ap_picker = [[AVRoutePickerView alloc] initWithFrame:NSMakeRect(0, 0, 24, 24)];
            g_ap_picker.alphaValue = 0.01;
            g_ap_picker.routePickerButtonBordered = NO;
            g_ap_picker.player = p;
            [g_ap_anchor.contentView addSubview:g_ap_picker];
        }
        [g_ap_anchor setFrame:frame display:NO];
        g_ap_picker.player = p;
        [g_ap_anchor orderFrontRegardless];
        NSButton *btn = sh_find_button_in(g_ap_picker);
        if (btn) {
            [btn performClick:nil];
            return 1u;
        }
        return 0u;
    }
}

uint64_t opul_sh_airplay_play(const uint8_t *url_bytes, uint64_t url_len, double start_secs) {
    if (![NSThread isMainThread] || !url_bytes || url_len == 0 || url_len > 4096) return 0u;
    @autoreleasepool {
        NSString *ustr = [[NSString alloc] initWithBytes:url_bytes length:(NSUInteger)url_len encoding:NSUTF8StringEncoding];
        if (!ustr) return 0u;
        NSURL *url = [NSURL URLWithString:ustr];
        if (!url) return 0u;
        AVPlayer *p = sh_ensure_airplay_player();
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

uint64_t opul_sh_airplay_control(uint64_t cmd, double val) {
    if (![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        if (!g_ap_player) return 0u;
        if (cmd == 1u) { [g_ap_player pause]; }
        else if (cmd == 2u) { [g_ap_player play]; }
        else if (cmd == 3u) {
            CMTime target = CMTimeMakeWithSeconds(val > 0.0 ? val : 0.0, 600);
            [g_ap_player seekToTime:target toleranceBefore:CMTimeMakeWithSeconds(0.5, 600) toleranceAfter:CMTimeMakeWithSeconds(0.5, 600)];
        } else if (cmd == 4u) {
            g_ap_player.volume = (float)(val < 0.0 ? 0.0 : (val > 1.0 ? 1.0 : val));
        } else if (cmd == 5u) {
            g_ap_player.muted = (val > 0.5);
        } else if (cmd == 6u) {
            [g_ap_player pause];
            [g_ap_player replaceCurrentItemWithPlayerItem:nil];
            g_ap_active = NO;
            if (g_ap_anchor) [g_ap_anchor orderOut:nil];
        }
        return 1u;
    }
}

uint64_t opul_sh_airplay_poll(double *out_stats, uint64_t out_cap) {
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
        double st = 2.0;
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
// 6. Launch at Login, Finder, Clipboard, File Picker, Local Network & Relaunch
// ============================================================================

static dispatch_queue_t sh_login_queue(void) {
    static dispatch_queue_t q = nil;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        q = dispatch_queue_create("com.opul.shell.login-item",
                                  dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    });
    return q;
}

static BOOL sh_in_app_bundle(void) {
    NSString *bp = [[NSBundle mainBundle] bundlePath];
    return bp && [bp hasSuffix:@".app"];
}

uint64_t opul_sh_login_item_status(void) {
    @autoreleasepool {
        if (!sh_in_app_bundle()) return 3u;
        if (@available(macOS 13.0, *)) {
            SMAppServiceStatus st = [SMAppService mainAppService].status;
            if (st == SMAppServiceStatusEnabled) return 1u;
            if (st == SMAppServiceStatusRequiresApproval) return 2u;
            return 0u;
        }
        return 3u;
    }
}

uint64_t opul_sh_login_item_set(uint64_t enable) {
    @autoreleasepool {
        if (!sh_in_app_bundle()) return 0u;
        if (@available(macOS 13.0, *)) {
            dispatch_async(sh_login_queue(), ^{
                @autoreleasepool {
                    SMAppService *svc = [SMAppService mainAppService];
                    NSError *err = nil;
                    if (enable != 0) (void)[svc registerAndReturnError:&err];
                    else (void)[svc unregisterAndReturnError:&err];
                    sh_wake();
                }
            });
            return 1u;
        }
        return 0u;
    }
}

uint64_t opul_sh_open_local_net_settings(void) {
    @autoreleasepool {
        NSURL *url = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork"];
        return (url && [[NSWorkspace sharedWorkspace] openURL:url]) ? 1u : 0u;
    }
}

uint64_t opul_sh_reveal_path(const uint8_t *path, uint64_t len, uint64_t select_file) {
    if (!path || len == 0 || len > 4096 || memchr(path, 0, (size_t)len)) return 0u;
    @autoreleasepool {
        NSString *s = [[NSString alloc] initWithBytes:path length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        NSURL *u = s.length > 0 ? [NSURL fileURLWithPath:s] : nil;
        if (!u) return 0u;
        if (select_file != 0) {
            [[NSWorkspace sharedWorkspace] activateFileViewerSelectingURLs:@[u]];
            return 1u;
        }
        return [[NSWorkspace sharedWorkspace] openURL:u] ? 1u : 0u;
    }
}

uint64_t opul_sh_read_clipboard(uint8_t *out_buf, uint64_t out_cap) {
    if (!out_buf || out_cap < 2 || ![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        NSString *s = [[NSPasteboard generalPasteboard] stringForType:NSPasteboardTypeString];
        if (!s || s.length == 0) return 0u;
        const char *cstr = s.UTF8String;
        if (!cstr) return 0u;
        size_t len = strlen(cstr);
        if (len == 0) return 0u;
        if (len >= (size_t)out_cap) {
            len = (size_t)out_cap - 1;
            while (len > 0 && (((unsigned char)cstr[len]) & 0xC0) == 0x80) len--;
        }
        memcpy(out_buf, cstr, len);
        return (uint64_t)len;
    }
}

uint64_t opul_sh_pick_file(uint8_t *out_buf, uint64_t out_cap) {
    if (!out_buf || out_cap < 2 || ![NSThread isMainThread]) return 0u;
    @autoreleasepool {
        [NSApp activateIgnoringOtherApps:YES];
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.canChooseFiles = YES;
        panel.canChooseDirectories = NO;
        panel.allowsMultipleSelection = NO;
        panel.message = @"Choose a .torrent or media file";
        panel.prompt = @"Open";
        if ([panel runModal] != NSModalResponseOK) return 0u;
        NSString *p = panel.URL.path;
        if (!p || p.length == 0) return 0u;
        const char *cpath = p.UTF8String;
        if (!cpath) return 0u;
        size_t len = strlen(cpath);
        if (len == 0 || len >= (size_t)out_cap) return 0u;
        memcpy(out_buf, cpath, len);
        return (uint64_t)len;
    }
}

uint64_t opul_sh_relaunch_bundle(void) {
    @autoreleasepool {
        NSString *bp = [[NSBundle mainBundle] bundlePath];
        if (!bp || ![bp hasPrefix:@"/"] || ![bp hasSuffix:@".app"]) {
            NSString *fallback = @"/Applications/Opul.app";
            if ([[NSFileManager defaultManager] fileExistsAtPath:fallback]) bp = fallback;
            else return 0u;
        }
        const char *cpath = bp.fileSystemRepresentation;
        if (!cpath || strlen(cpath) < 6 || strlen(cpath) >= PATH_MAX) return 0u;

        char pid_env[48];
        snprintf(pid_env, sizeof(pid_env), "BT_PID=%ld", (long)getpid());
        char bundle_env[PATH_MAX + 16];
        snprintf(bundle_env, sizeof(bundle_env), "BT_BUNDLE=%s", cpath);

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
        if (posix_spawn_file_actions_init(&fa) != 0) { posix_spawnattr_destroy(&attr); return 0u; }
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
