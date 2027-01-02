// POSIX Unix domain socket, wake-pipe, and file-mtime primitives for `opul_sdk`.
// Pure POSIX C (macOS + Linux, zero AppKit/UI dependencies).

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <sys/file.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

static void set_fd_timeouts(int fd, int32_t timeout_ms) {
    if (timeout_ms <= 0) return;
    struct timeval tv;
    tv.tv_sec = timeout_ms / 1000;
    tv.tv_usec = (timeout_ms % 1000) * 1000;
    (void)setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    (void)setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
}

int32_t opul_sdk_unix_connect_timeout(const uint8_t *path_bytes, uint64_t path_len, int32_t timeout_ms) {
    struct sockaddr_un addr;
    if (!path_bytes || path_len == 0 || path_len >= sizeof(addr.sun_path)) return -1;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path_bytes, (size_t)path_len);
    addr.sun_path[path_len] = '\0';

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    fcntl(fd, F_SETFD, FD_CLOEXEC);
#ifdef SO_NOSIGPIPE
    int one = 1;
    (void)setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof(one));
#endif
    set_fd_timeouts(fd, timeout_ms);
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    return (int32_t)fd;
}

int32_t opul_sdk_unix_connect(const uint8_t *path_bytes, uint64_t path_len) {
    return opul_sdk_unix_connect_timeout(path_bytes, path_len, 15000);
}

int32_t opul_sdk_unix_listen(const uint8_t *path_bytes, uint64_t path_len) {
    struct sockaddr_un addr;
    if (!path_bytes || path_len == 0 || path_len >= sizeof(addr.sun_path)) return -1;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path_bytes, (size_t)path_len);
    addr.sun_path[path_len] = '\0';

    (void)unlink(addr.sun_path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    int fl = fcntl(fd, F_GETFL, 0);
    if (fl >= 0) fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    (void)chmod(addr.sun_path, 0600);
    if (listen(fd, 32) != 0) {
        (void)unlink(addr.sun_path);
        close(fd);
        return -1;
    }
    return (int32_t)fd;
}

int32_t opul_sdk_unix_accept_nb(int32_t listen_fd) {
    if (listen_fd < 0) return -1;
    int fd = accept(listen_fd, NULL, NULL);
    if (fd < 0) return -1;
    fcntl(fd, F_SETFD, FD_CLOEXEC);
#ifdef SO_NOSIGPIPE
    int one = 1;
    (void)setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof(one));
#endif
    set_fd_timeouts(fd, 5000);
    return (int32_t)fd;
}

int32_t opul_sdk_wake_pipe_open(int32_t *out_fds, uint64_t out_cap) {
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

void opul_sdk_wake_pipe_signal(int32_t wfd) {
    if (wfd < 0) return;
    uint8_t b = 1;
    (void)write(wfd, &b, 1);
}

void opul_sdk_wake_pipe_drain(int32_t rfd) {
    if (rfd < 0) return;
    uint8_t buf[64];
    while (read(rfd, buf, sizeof(buf)) > 0) {}
}

void opul_sdk_wake_pipe_close(int32_t fd) {
    if (fd >= 0) close(fd);
}

uint64_t opul_sdk_file_mtime_ns(const uint8_t *path_bytes, uint64_t path_len) {
    char buf[4096];
    if (!path_bytes || path_len == 0 || path_len >= sizeof(buf)) return 0;
    memcpy(buf, path_bytes, (size_t)path_len);
    buf[path_len] = '\0';
    struct stat st;
    if (stat(buf, &st) != 0) return 0;
#ifdef __APPLE__
    return (uint64_t)st.st_mtimespec.tv_sec * 1000000000ull + (uint64_t)st.st_mtimespec.tv_nsec;
#else
    return (uint64_t)st.st_mtim.tv_sec * 1000000000ull + (uint64_t)st.st_mtim.tv_nsec;
#endif
}

int32_t opul_sdk_chmod_0600(const uint8_t *path_bytes, uint64_t path_len) {
    char buf[4096];
    if (!path_bytes || path_len == 0 || path_len >= sizeof(buf)) return -1;
    memcpy(buf, path_bytes, (size_t)path_len);
    buf[path_len] = '\0';
    return chmod(buf, 0600) == 0 ? 0 : -1;
}

int32_t opul_sdk_fd_write_all(int32_t fd, const uint8_t *buf, uint64_t len) {
    if (fd < 0) return -1;
    if (!buf && len > 0) return -1;
    uint64_t off = 0;
    while (off < len) {
        size_t chunk = (len - off) > 65536ULL ? 65536 : (size_t)(len - off);
#ifdef MSG_NOSIGNAL
        ssize_t n = send(fd, buf + off, chunk, MSG_NOSIGNAL);
#else
        ssize_t n = write(fd, buf + off, chunk);
#endif
        if (n > 0) {
            off += (uint64_t)n;
            continue;
        }
        if (n < 0 && errno == EINTR) continue;
        return -1;
    }
    return 0;
}

int32_t opul_sdk_fd_read(int32_t fd, uint8_t *buf, uint64_t cap) {
    if (fd < 0 || !buf || cap == 0) return -1;
    size_t want = cap > 65536ULL ? 65536 : (size_t)cap;
    for (;;) {
        ssize_t n = read(fd, buf, want);
        if (n < 0 && errno == EINTR) continue;
        return n < 0 ? -1 : (int32_t)n;
    }
}

void opul_sdk_fd_close(int32_t fd) {
    if (fd >= 0) close(fd);
}

int32_t opul_sdk_flock_try(const uint8_t *path_bytes, uint64_t path_len) {
    char buf[4096];
    if (!path_bytes || path_len == 0 || path_len >= sizeof(buf) || memchr(path_bytes, 0, (size_t)path_len)) return -1;
    memcpy(buf, path_bytes, (size_t)path_len);
    buf[path_len] = '\0';
    int fd = open(buf, O_CREAT | O_RDWR | O_CLOEXEC, 0600);
    if (fd < 0) return -1;
    if (flock(fd, LOCK_EX | LOCK_NB) != 0) {
        close(fd);
        return -1;
    }
    return (int32_t)fd;
}

int32_t opul_sdk_fd_wait_readable(int32_t fd, int32_t timeout_ms) {
    if (fd < 0) return -1;
    struct pollfd pfd;
    pfd.fd = fd;
    pfd.events = POLLIN;
    pfd.revents = 0;
    for (;;) {
        int rc = poll(&pfd, 1, timeout_ms);
        if (rc < 0 && errno == EINTR) continue;
        return rc > 0 ? 1 : (rc == 0 ? 0 : -1);
    }
}

static atomic_uint_fast64_t g_notify_seq = 0;

void opul_sdk_bump_notify(const uint8_t *path_bytes, uint64_t path_len) {
    char buf[4096];
    if (!path_bytes || path_len == 0 || path_len >= sizeof(buf) || memchr(path_bytes, 0, (size_t)path_len)) return;
    memcpy(buf, path_bytes, (size_t)path_len);
    buf[path_len] = '\0';
    int fd = open(buf, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    if (fd < 0) return;
    uint64_t seq = atomic_fetch_add_explicit(&g_notify_seq, 1u, memory_order_relaxed) + 1u;
    size_t sz = (size_t)((seq % 63u) + 1u);
    uint8_t pad[64];
    memset(pad, 'x', sz);
    (void)write(fd, pad, sz);
    close(fd);
}

uint64_t opul_sdk_notify_stamp(const uint8_t *path_bytes, uint64_t path_len) {
    char buf[4096];
    if (!path_bytes || path_len == 0 || path_len >= sizeof(buf) || memchr(path_bytes, 0, (size_t)path_len)) return 0;
    memcpy(buf, path_bytes, (size_t)path_len);
    buf[path_len] = '\0';
    struct stat st;
    if (stat(buf, &st) != 0) return 0;
#ifdef __APPLE__
    uint64_t mt = (uint64_t)st.st_mtimespec.tv_sec * 1000000000ull + (uint64_t)st.st_mtimespec.tv_nsec;
#else
    uint64_t mt = (uint64_t)st.st_mtim.tv_sec * 1000000000ull + (uint64_t)st.st_mtim.tv_nsec;
#endif
    uint64_t sz = (uint64_t)(st.st_size & 0xFF);
    return (mt & 0x00FFFFFFFFFFFFFFull) | (sz << 56);
}
