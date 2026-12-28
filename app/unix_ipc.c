#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>

#ifdef __APPLE__
#include <objc/objc.h>
#include <objc/runtime.h>
#include <objc/message.h>
#endif

int32_t unix_connect(const uint8_t *path_bytes, uint64_t path_len) {
    struct sockaddr_un addr;
    if (!path_bytes || path_len == 0 || path_len >= sizeof(addr.sun_path)) return -1;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path_bytes, (size_t)path_len);
    addr.sun_path[path_len] = '\0';
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    return (int32_t)fd;
}

// Native macOS NSOpenPanel file picker for .torrent and video files (runs on UI thread).
// Writes UTF-8 POSIX path into out_buf and returns byte length, or 0 if cancelled.
uint64_t pick_media_file(uint8_t *out_buf, uint64_t out_cap) {
#ifdef __APPLE__
    if (!out_buf || out_cap < 2) return 0;
    typedef id (*MsgId)(id, SEL);
    typedef void (*MsgVoidBool)(id, SEL, bool);
    typedef void (*MsgVoidId)(id, SEL, id);
    typedef int64_t (*MsgI64)(id, SEL);
    typedef const char *(*MsgCStr)(id, SEL);
    typedef id (*MsgIdCStr)(id, SEL, const char *);

    id cls_panel = (id)objc_getClass("NSOpenPanel");
    if (!cls_panel) return 0;
    id panel = ((MsgId)objc_msgSend)(cls_panel, sel_registerName("openPanel"));
    if (!panel) return 0;

    ((MsgVoidBool)objc_msgSend)(panel, sel_registerName("setCanChooseFiles:"), true);
    ((MsgVoidBool)objc_msgSend)(panel, sel_registerName("setCanChooseDirectories:"), false);
    ((MsgVoidBool)objc_msgSend)(panel, sel_registerName("setAllowsMultipleSelection:"), false);

    id cls_str = (id)objc_getClass("NSString");
    if (cls_str) {
        id title = ((MsgIdCStr)objc_msgSend)(cls_str, sel_registerName("stringWithUTF8String:"), "Choose a .torrent or media file");
        if (title) ((MsgVoidId)objc_msgSend)(panel, sel_registerName("setMessage:"), title);
        id prompt = ((MsgIdCStr)objc_msgSend)(cls_str, sel_registerName("stringWithUTF8String:"), "Open");
        if (prompt) ((MsgVoidId)objc_msgSend)(panel, sel_registerName("setPrompt:"), prompt);
    }

    int64_t res = ((MsgI64)objc_msgSend)(panel, sel_registerName("runModal"));
    if (res != 1) return 0; // NSModalResponseOK == 1

    id url = ((MsgId)objc_msgSend)(panel, sel_registerName("URL"));
    if (!url) return 0;
    id path = ((MsgId)objc_msgSend)(url, sel_registerName("path"));
    if (!path) return 0;
    const char *cpath = ((MsgCStr)objc_msgSend)(path, sel_registerName("UTF8String"));
    if (!cpath) return 0;
    size_t len = strlen(cpath);
    if (len == 0 || len >= (size_t)out_cap) return 0;
    memcpy(out_buf, cpath, len);
    return (uint64_t)len;
#else
    (void)out_buf;
    (void)out_cap;
    return 0;
#endif
}

// Instant native macOS NSPasteboard text read (<0.05ms vs spawning /usr/bin/pbpaste).
uint64_t read_clipboard_native(uint8_t *out_buf, uint64_t out_cap) {
#ifdef __APPLE__
    if (!out_buf || out_cap < 2) return 0;
    typedef id (*MsgId)(id, SEL);
    typedef id (*MsgIdId)(id, SEL, id);
    typedef id (*MsgIdCStr)(id, SEL, const char *);
    typedef const char *(*MsgCStr)(id, SEL);

    id cls_pb = (id)objc_getClass("NSPasteboard");
    id cls_str = (id)objc_getClass("NSString");
    if (!cls_pb || !cls_str) return 0;
    id pb = ((MsgId)objc_msgSend)(cls_pb, sel_registerName("generalPasteboard"));
    if (!pb) return 0;
    id ptype = ((MsgIdCStr)objc_msgSend)(cls_str, sel_registerName("stringWithUTF8String:"), "public.utf8-plain-text");
    if (!ptype) return 0;
    id str_val = ((MsgIdId)objc_msgSend)(pb, sel_registerName("stringForType:"), ptype);
    if (!str_val) return 0;
    const char *cstr = ((MsgCStr)objc_msgSend)(str_val, sel_registerName("UTF8String"));
    if (!cstr) return 0;
    size_t len = strlen(cstr);
    if (len == 0) return 0;
    if (len >= (size_t)out_cap) len = (size_t)out_cap - 1;
    memcpy(out_buf, cstr, len);
    return (uint64_t)len;
#else
    (void)out_buf;
    (void)out_cap;
    return 0;
#endif
}

// Non-blocking self-pipe for instant CFRunLoop fd wakeups (`Shell.fd`) from background I/O threads.
int32_t wake_pipe_open(int32_t *out_fds, uint64_t out_cap) {
    if (!out_fds || out_cap < 2) return -1;
    int fds[2];
    if (pipe(fds) != 0) return -1;
    for (int i = 0; i < 2; i++) {
        int fl = fcntl(fds[i], F_GETFL, 0);
        if (fl >= 0) fcntl(fds[i], F_SETFL, fl | O_NONBLOCK);
        fcntl(fds[i], F_SETFD, FD_CLOEXEC);
    }
    out_fds[0] = (int32_t)fds[0];
    out_fds[1] = (int32_t)fds[1];
    return 0;
}

void wake_pipe_signal(int32_t wfd) {
    if (wfd < 0) return;
    uint8_t b = 1;
    (void)write(wfd, &b, 1);
}

void wake_pipe_drain(int32_t rfd) {
    if (rfd < 0) return;
    uint8_t buf[64];
    while (read(rfd, buf, sizeof(buf)) > 0) {}
}

void wake_pipe_close(int32_t fd) {
    if (fd >= 0) close(fd);
}

// Open macOS System Settings > Privacy & Security > Local Network (main thread, matches Blood Hex pattern).
uint64_t open_local_network_settings(void) {
#ifdef __APPLE__
    typedef id (*MsgId)(id, SEL);
    typedef id (*MsgIdCStr)(id, SEL, const char *);
    typedef id (*MsgIdId)(id, SEL, id);
    typedef bool (*MsgBoolId)(id, SEL, id);

    id cls_str = (id)objc_getClass("NSString");
    id cls_url = (id)objc_getClass("NSURL");
    id cls_ws = (id)objc_getClass("NSWorkspace");
    if (!cls_str || !cls_url || !cls_ws) return 0;

    id str_url = ((MsgIdCStr)objc_msgSend)(
        cls_str,
        sel_registerName("stringWithUTF8String:"),
        "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork"
    );
    if (!str_url) return 0;
    id url = ((MsgIdId)objc_msgSend)(cls_url, sel_registerName("URLWithString:"), str_url);
    if (!url) return 0;
    id ws = ((MsgId)objc_msgSend)(cls_ws, sel_registerName("sharedWorkspace"));
    if (!ws) return 0;
    return ((MsgBoolId)objc_msgSend)(ws, sel_registerName("openURL:"), url) ? 1u : 0u;
#else
    return 0;
#endif
}
