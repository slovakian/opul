// Native macOS Network.framework TLS transport for Google Cast (CastV2),
// local LAN IPv4 route detection, and POSIX statvfs disk-space probe.
// Zero third-party dependencies: links only Apple system Network & Security frameworks.

#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <unistd.h>
#include <arpa/inet.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/file.h>
#include <sys/resource.h>
#include <sys/un.h>
#include <fcntl.h>
#include <signal.h>
#include <sys/wait.h>
#include <netinet/in.h>
#include <os/lock.h>
#include <dispatch/dispatch.h>
#include <Network/Network.h>
#include <Security/Security.h>
#include <dns_sd.h>
#include <poll.h>
#ifdef __APPLE__
#include <objc/objc.h>
#include <objc/runtime.h>
#include <objc/message.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#endif

#define MAX_CAST_CONNS 16

static os_unfair_lock g_cast_lock = OS_UNFAIR_LOCK_INIT;
static nw_connection_t g_cast_conns[MAX_CAST_CONNS];
static dispatch_queue_t g_cast_queue = NULL;

static dispatch_queue_t cast_queue(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        // Network.framework requires a serial queue for nw_connection_set_queue
        // and sec_protocol_options_set_verify_block; concurrent queues race
        // BoringSSL/SecTrust teardown and trigger SIGTRAP in _dispatch_group_dispose.
        g_cast_queue = dispatch_queue_create("ly.il.torr.cast.tls", DISPATCH_QUEUE_SERIAL);
    });
    return g_cast_queue;
}

static dispatch_queue_t cast_make_conn_queue(void) {
    dispatch_queue_t q = dispatch_queue_create("ly.il.torr.cast.conn", DISPATCH_QUEUE_SERIAL);
    if (q) return q;
    q = cast_queue();
    dispatch_retain(q);
    return q;
}

typedef struct {
    dispatch_semaphore_t sem;
    int32_t refs;
    int32_t signaled;
    int32_t ready_state; // 1 = ready, -1 = failed
    int32_t handler_released;
} CastConnectState;

static void cast_conn_state_release(CastConnectState *st) {
    if (__sync_sub_and_fetch(&st->refs, 1) == 0) {
        dispatch_release(st->sem);
        free(st);
    }
}

int32_t cast_tls_connect(const uint8_t *host_bytes, uint64_t host_len, uint16_t port, int32_t timeout_ms) {
    if (!host_bytes || host_len == 0 || host_len >= 255 || port == 0) return -1;
    char host[256];
    memcpy(host, host_bytes, (size_t)host_len);
    host[host_len] = '\0';
    if (timeout_ms <= 0) timeout_ms = 5000;

    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%u", (unsigned)port);

    nw_endpoint_t endpoint = nw_endpoint_create_host(host, port_str);
    if (!endpoint) return -1;

    dispatch_queue_t q = cast_make_conn_queue();
    nw_parameters_t params = nw_parameters_create_secure_tcp(
        ^(nw_protocol_options_t tls_options) {
            sec_protocol_options_t sec_opts = nw_tls_copy_sec_protocol_options(tls_options);
            // Chromecast devices present self-signed certificates on LAN port 8009.
            sec_protocol_options_set_verify_block(
                sec_opts,
                ^(sec_protocol_metadata_t metadata, sec_trust_t trust_ref, sec_protocol_verify_complete_t complete) {
                    (void)metadata;
                    (void)trust_ref;
                    complete(true);
                },
                q
            );
            nw_release(sec_opts);
        },
        NW_PARAMETERS_DEFAULT_CONFIGURATION
    );
    if (!params) {
        dispatch_release(q);
        nw_release(endpoint);
        return -1;
    }

    nw_connection_t conn = nw_connection_create(endpoint, params);
    nw_release(endpoint);
    nw_release(params);
    if (!conn) {
        dispatch_release(q);
        return -1;
    }

    CastConnectState *st = (CastConnectState *)calloc(1, sizeof(*st));
    if (!st) {
        dispatch_release(q);
        nw_release(conn);
        return -1;
    }
    st->sem = dispatch_semaphore_create(0);
    st->refs = 2; // caller + state handler (released on nw_connection_state_cancelled)

    nw_connection_set_queue(conn, q);
    dispatch_release(q);
    nw_connection_set_state_changed_handler(conn, ^(nw_connection_state_t state, nw_error_t error) {
        (void)error;
        if (state == nw_connection_state_ready) {
            if (__sync_bool_compare_and_swap(&st->signaled, 0, 1)) {
                __sync_lock_test_and_set(&st->ready_state, 1);
                dispatch_semaphore_signal(st->sem);
            }
        } else if (state == nw_connection_state_failed || state == nw_connection_state_cancelled) {
            if (__sync_bool_compare_and_swap(&st->signaled, 0, 1)) {
                __sync_lock_test_and_set(&st->ready_state, -1);
                dispatch_semaphore_signal(st->sem);
            }
            if (state == nw_connection_state_cancelled &&
                __sync_bool_compare_and_swap(&st->handler_released, 0, 1)) {
                cast_conn_state_release(st);
            }
        }
    });
    nw_connection_start(conn);

    dispatch_time_t dl = dispatch_time(DISPATCH_TIME_NOW, (int64_t)timeout_ms * 1000000LL);
    long timed_out = dispatch_semaphore_wait(st->sem, dl);
    int32_t rs = __sync_fetch_and_add(&st->ready_state, 0);
    int32_t local_net_denied = 0;

    if (timed_out != 0 || rs != 1) {
        nw_path_t path = nw_connection_copy_current_path(conn);
        if (path) {
            if (nw_path_get_status(path) == nw_path_status_unsatisfied &&
                nw_path_get_unsatisfied_reason(path) == nw_path_unsatisfied_reason_local_network_denied) {
                local_net_denied = 1;
            }
            nw_release(path);
        }
    }
    cast_conn_state_release(st);

    if (timed_out != 0 || rs != 1) {
        nw_connection_cancel(conn);
        nw_release(conn);
        return local_net_denied ? -2 : -1;
    }

    int32_t handle = -1;
    os_unfair_lock_lock(&g_cast_lock);
    for (int32_t i = 0; i < MAX_CAST_CONNS; i++) {
        if (g_cast_conns[i] == NULL) {
            g_cast_conns[i] = conn;
            handle = i + 1;
            break;
        }
    }
    os_unfair_lock_unlock(&g_cast_lock);

    if (handle < 0) {
        nw_connection_cancel(conn);
        nw_release(conn);
    }
    return handle;
}

// Check macOS Local Network privacy without sending any packet on the wire (connectionless UDP path eval).
// Returns: 1 = allowed, 0 = denied by macOS Local Network privacy, -1 = unknown/offline.
int32_t cast_local_network_check(const uint8_t *host_bytes, uint64_t host_len, uint16_t port, int32_t timeout_ms) {
    if (!host_bytes || host_len == 0 || host_len >= 255) return -1;
    char host[256];
    memcpy(host, host_bytes, (size_t)host_len);
    host[host_len] = '\0';
    if (port == 0) port = 8009;
    if (timeout_ms <= 0) timeout_ms = 600;

    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%u", (unsigned)port);

    nw_endpoint_t endpoint = nw_endpoint_create_host(host, port_str);
    if (!endpoint) return -1;

    nw_parameters_t params = nw_parameters_create_secure_udp(
        NW_PARAMETERS_DISABLE_PROTOCOL,
        NW_PARAMETERS_DEFAULT_CONFIGURATION
    );
    if (!params) {
        nw_release(endpoint);
        return -1;
    }

    nw_connection_t conn = nw_connection_create(endpoint, params);
    nw_release(endpoint);
    nw_release(params);
    if (!conn) return -1;

    CastConnectState *st = (CastConnectState *)calloc(1, sizeof(*st));
    if (!st) {
        nw_release(conn);
        return -1;
    }
    st->sem = dispatch_semaphore_create(0);
    st->refs = 2;

    dispatch_queue_t q = cast_make_conn_queue();
    nw_connection_set_queue(conn, q);
    dispatch_release(q);
    nw_connection_set_state_changed_handler(conn, ^(nw_connection_state_t state, nw_error_t error) {
        (void)error;
        if (state == nw_connection_state_ready) {
            if (__sync_bool_compare_and_swap(&st->signaled, 0, 1)) {
                __sync_lock_test_and_set(&st->ready_state, 1);
                dispatch_semaphore_signal(st->sem);
            }
        } else if (state == nw_connection_state_waiting) {
            nw_path_t p = nw_connection_copy_current_path(conn);
            if (p) {
                if (nw_path_get_status(p) == nw_path_status_unsatisfied &&
                    nw_path_get_unsatisfied_reason(p) == nw_path_unsatisfied_reason_local_network_denied) {
                    if (__sync_bool_compare_and_swap(&st->signaled, 0, 1)) {
                        __sync_lock_test_and_set(&st->ready_state, -2);
                        dispatch_semaphore_signal(st->sem);
                    }
                }
                nw_release(p);
            }
        } else if (state == nw_connection_state_failed || state == nw_connection_state_cancelled) {
            if (__sync_bool_compare_and_swap(&st->signaled, 0, 1)) {
                __sync_lock_test_and_set(&st->ready_state, -1);
                dispatch_semaphore_signal(st->sem);
            }
            if (state == nw_connection_state_cancelled &&
                __sync_bool_compare_and_swap(&st->handler_released, 0, 1)) {
                cast_conn_state_release(st);
            }
        }
    });
    nw_connection_start(conn);

    dispatch_time_t dl = dispatch_time(DISPATCH_TIME_NOW, (int64_t)timeout_ms * 1000000LL);
    long timed_out = dispatch_semaphore_wait(st->sem, dl);
    int32_t rs = __sync_fetch_and_add(&st->ready_state, 0);
    int32_t result = (rs == 1) ? 1 : ((rs == -2) ? 0 : -1);

    if (result == -1 && (timed_out != 0 || rs != 1)) {
        nw_path_t path = nw_connection_copy_current_path(conn);
        if (path) {
            if (nw_path_get_status(path) == nw_path_status_unsatisfied &&
                nw_path_get_unsatisfied_reason(path) == nw_path_unsatisfied_reason_local_network_denied) {
                result = 0;
            }
            nw_release(path);
        }
    }
    cast_conn_state_release(st);
    nw_connection_cancel(conn);
    nw_release(conn);
    return result;
}

static nw_connection_t cast_get_conn(int32_t handle) {
    if (handle <= 0 || handle > MAX_CAST_CONNS) return NULL;
    os_unfair_lock_lock(&g_cast_lock);
    nw_connection_t conn = g_cast_conns[handle - 1];
    if (conn) nw_retain(conn);
    os_unfair_lock_unlock(&g_cast_lock);
    return conn;
}

typedef struct {
    dispatch_semaphore_t sem;
    int32_t refs;
    int32_t ok;
} CastSendState;

static void cast_send_state_release(CastSendState *st) {
    if (__sync_sub_and_fetch(&st->refs, 1) == 0) {
        dispatch_release(st->sem);
        free(st);
    }
}

typedef struct {
    dispatch_semaphore_t sem;
    int32_t refs;
    int32_t failed;
    size_t copied;
    size_t cap;
    uint8_t *staging;
} CastRecvState;

static void cast_recv_state_release(CastRecvState *st) {
    if (__sync_sub_and_fetch(&st->refs, 1) == 0) {
        dispatch_release(st->sem);
        free(st->staging);
        free(st);
    }
}

int32_t cast_tls_send(int32_t handle, const uint8_t *buf, uint64_t len, int32_t timeout_ms) {
    if (!buf || len == 0) return 0;
    nw_connection_t conn = cast_get_conn(handle);
    if (!conn) return -1;
    if (timeout_ms <= 0) timeout_ms = 5000;

    CastSendState *st = (CastSendState *)calloc(1, sizeof(*st));
    if (!st) {
        nw_release(conn);
        return -1;
    }
    st->sem = dispatch_semaphore_create(0);
    st->refs = 2;
    st->ok = -1;

    dispatch_data_t data = dispatch_data_create(buf, (size_t)len, cast_queue(), DISPATCH_DATA_DESTRUCTOR_DEFAULT);
    nw_connection_send(conn, data, NW_CONNECTION_DEFAULT_MESSAGE_CONTEXT, true, ^(nw_error_t error) {
        __sync_lock_test_and_set(&st->ok, (error == NULL) ? 0 : -1);
        dispatch_semaphore_signal(st->sem);
        cast_send_state_release(st);
    });
    dispatch_release(data);

    dispatch_time_t dl = dispatch_time(DISPATCH_TIME_NOW, (int64_t)timeout_ms * 1000000LL);
    long timed_out = dispatch_semaphore_wait(st->sem, dl);
    int32_t ok = (timed_out == 0) ? __sync_fetch_and_add(&st->ok, 0) : -1;
    cast_send_state_release(st);
    nw_release(conn);

    return (timed_out == 0 && ok == 0) ? 0 : -1;
}

int32_t cast_tls_recv_exact(int32_t handle, uint8_t *buf, uint64_t len, int32_t timeout_ms) {
    if (!buf || len == 0 || len > 16777216ULL) return -1;
    nw_connection_t conn = cast_get_conn(handle);
    if (!conn) return -1;
    if (timeout_ms <= 0) timeout_ms = 5000;

    uint64_t got = 0;
    while (got < len) {
        uint32_t rem = (uint32_t)(len - got);
        CastRecvState *st = (CastRecvState *)calloc(1, sizeof(*st));
        if (!st) {
            nw_release(conn);
            return -1;
        }
        st->staging = (uint8_t *)malloc((size_t)rem);
        if (!st->staging) {
            free(st);
            nw_release(conn);
            return -1;
        }
        st->sem = dispatch_semaphore_create(0);
        st->refs = 2;
        st->cap = (size_t)rem;

        nw_connection_receive(conn, rem, rem, ^(dispatch_data_t content, nw_content_context_t context, bool is_complete, nw_error_t error) {
            (void)context;
            if (error != NULL) {
                st->failed = 1;
            } else if (content != NULL) {
                dispatch_data_apply(content, ^bool(dispatch_data_t region, size_t offset, const void *buffer, size_t size) {
                    (void)region;
                    (void)offset;
                    size_t take = size;
                    if (st->copied + take > st->cap) take = st->cap - st->copied;
                    if (take > 0) {
                        memcpy(st->staging + st->copied, buffer, take);
                        st->copied += take;
                    }
                    return st->copied < st->cap;
                });
            } else if (is_complete) {
                st->failed = 1;
            }
            dispatch_semaphore_signal(st->sem);
            cast_recv_state_release(st);
        });

        dispatch_time_t dl = dispatch_time(DISPATCH_TIME_NOW, (int64_t)timeout_ms * 1000000LL);
        long timed_out = dispatch_semaphore_wait(st->sem, dl);
        int32_t failed = 1;
        size_t copied = 0;
        if (timed_out == 0) {
            failed = st->failed;
            copied = st->copied;
            if (!failed && copied > 0) {
                memcpy(buf + got, st->staging, copied);
            }
        }
        cast_recv_state_release(st);

        if (timed_out != 0 || failed || copied == 0) {
            nw_release(conn);
            return -1;
        }
        got += copied;
    }

    nw_release(conn);
    return (int32_t)got;
}

void cast_tls_close(int32_t handle) {
    if (handle <= 0 || handle > MAX_CAST_CONNS) return;
    os_unfair_lock_lock(&g_cast_lock);
    nw_connection_t conn = g_cast_conns[handle - 1];
    g_cast_conns[handle - 1] = NULL;
    os_unfair_lock_unlock(&g_cast_lock);
    if (conn) {
        nw_connection_cancel(conn);
        nw_release(conn);
    }
}

// Probe the Mac's exact local LAN IPv4 interface that routes to peer_ip (sends ZERO packets!).
int32_t cast_local_ipv4_for(const uint8_t *peer_bytes, uint64_t peer_len, uint8_t *out_buf, uint64_t out_cap) {
    if (!peer_bytes || peer_len == 0 || peer_len >= 64 || !out_buf || out_cap < 16) return -1;
    char peer_ip[64];
    memcpy(peer_ip, peer_bytes, (size_t)peer_len);
    peer_ip[peer_len] = '\0';
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    if (s < 0) return -1;

    struct sockaddr_in dst;
    memset(&dst, 0, sizeof(dst));
    dst.sin_family = AF_INET;
    dst.sin_port = htons(8009);
    if (inet_pton(AF_INET, peer_ip, &dst.sin_addr) != 1) {
        close(s);
        return -1;
    }
    if (connect(s, (struct sockaddr *)&dst, sizeof(dst)) != 0) {
        close(s);
        return -1;
    }
    struct sockaddr_in local;
    socklen_t llen = sizeof(local);
    if (getsockname(s, (struct sockaddr *)&local, &llen) != 0) {
        close(s);
        return -1;
    }
    close(s);

    char tmp[INET_ADDRSTRLEN];
    if (!inet_ntop(AF_INET, &local.sin_addr, tmp, sizeof(tmp))) return -1;
    size_t n = strlen(tmp);
    if (n >= out_cap) return -1;
    memcpy(out_buf, tmp, n);
    return (int32_t)n;
}

// Available disk space in bytes on the volume containing `path` (0 on error).
uint64_t cast_disk_free_bytes(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 4095) return 0;
    char path[4096];
    memcpy(path, path_bytes, (size_t)path_len);
    path[path_len] = '\0';
    struct statvfs sv;
    if (statvfs(path, &sv) != 0) return 0;
    return (uint64_t)sv.f_bavail * (uint64_t)sv.f_frsize;
}

// Physical bytes allocated on disk for `path` via lstat st_blocks * 512 (detects sparse pre-allocated files!).
uint64_t cast_file_allocated_bytes(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 4095) return 0;
    char path[4096];
    memcpy(path, path_bytes, (size_t)path_len);
    path[path_len] = '\0';
    struct stat st;
    if (lstat(path, &st) != 0) return 0;
    if (st.st_blocks <= 0) return 0;
    return (uint64_t)st.st_blocks * 512ULL;
}

int32_t cast_flock_try(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 4095 || memchr(path_bytes, 0, (size_t)path_len)) return -1;
    char path[4096];
    memcpy(path, path_bytes, (size_t)path_len);
    path[path_len] = '\0';
    int fd = open(path, O_CREAT | O_RDWR | O_CLOEXEC, 0600);
    if (fd < 0) return -1;
    if (flock(fd, LOCK_EX | LOCK_NB) != 0) {
        close(fd);
        return -1;
    }
    return (int32_t)fd;
}

void cast_flock_release(int32_t fd) {
    if (fd >= 0) close(fd);
}

uint64_t cast_peak_rss_bytes(void) {
    struct rusage ru;
    memset(&ru, 0, sizeof(ru));
    if (getrusage(RUSAGE_SELF, &ru) != 0 || ru.ru_maxrss <= 0) return 0;
#ifdef __APPLE__
    return (uint64_t)ru.ru_maxrss;
#else
    return (uint64_t)ru.ru_maxrss * 1024ULL;
#endif
}

// --- Owner-only Unix domain socket IPC (0600, zero open localhost TCP ports!) ---

int32_t unix_listen(const uint8_t *path_bytes, uint64_t path_len) {
    struct sockaddr_un addr;
    if (!path_bytes || path_len == 0 || path_len >= sizeof(addr.sun_path)) return -1;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path_bytes, (size_t)path_len);
    addr.sun_path[path_len] = '\0';

    unlink(addr.sun_path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;

    mode_t old_umask = umask(0077);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old_umask);
    if (rc != 0) {
        close(fd);
        return -1;
    }
    chmod(addr.sun_path, 0600);
    if (listen(fd, 64) != 0) {
        close(fd);
        unlink(addr.sun_path);
        return -1;
    }
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags >= 0) fcntl(fd, F_SETFL, flags | O_NONBLOCK);
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    return (int32_t)fd;
}

int32_t unix_accept_nb(int32_t lfd) {
    if (lfd < 0) return -1;
    int cfd = accept(lfd, NULL, NULL);
    if (cfd < 0) return -1;
    int flags = fcntl(cfd, F_GETFL, 0);
    if (flags >= 0) fcntl(cfd, F_SETFL, flags & ~O_NONBLOCK);
    fcntl(cfd, F_SETFD, FD_CLOEXEC);
    return (int32_t)cfd;
}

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

// --- Native macOS mDNSResponder (_googlecast._tcp) passive Cast device discovery ---

#define MAX_CAST_DEVS 16

typedef struct {
    char instance[160];
    char domain[96];
    char host[192];
    char id[96];
    char name[128];
    char model[128];
    char status[192];
    char ip[64];
    char protocol[16];
    uint16_t port;
    uint32_t if_idx;
    int busy;
    int resolved;
    int got_ip;
} CastDiscDev;

typedef struct {
    CastDiscDev devs[MAX_CAST_DEVS];
    int count;
    const char *cur_proto;
} CastDiscCtx;

static void copy_txt_key(const unsigned char *txt, uint16_t txt_len, const char *key, char *dst, size_t dst_cap) {
    dst[0] = '\0';
    uint8_t vlen = 0;
    const void *val = TXTRecordGetValuePtr(txt_len, txt, key, &vlen);
    if (!val || vlen == 0) return;
    size_t n = vlen;
    if (n >= dst_cap) n = dst_cap - 1;
    memcpy(dst, val, n);
    dst[n] = '\0';
}

static void DNSSD_API on_cast_browse(
    DNSServiceRef sdRef,
    DNSServiceFlags flags,
    uint32_t interfaceIndex,
    DNSServiceErrorType err,
    const char *serviceName,
    const char *regtype,
    const char *replyDomain,
    void *context
) {
    (void)sdRef; (void)regtype;
    if (err != kDNSServiceErr_NoError || !(flags & kDNSServiceFlagsAdd) || !serviceName) return;
    CastDiscCtx *ctx = (CastDiscCtx *)context;
    const char *proto = ctx->cur_proto ? ctx->cur_proto : "chromecast";
    for (int i = 0; i < ctx->count; i++) {
        if (strcmp(ctx->devs[i].instance, serviceName) == 0 && strcmp(ctx->devs[i].protocol, proto) == 0) return;
    }
    if (ctx->count >= MAX_CAST_DEVS) return;
    CastDiscDev *d = &ctx->devs[ctx->count++];
    memset(d, 0, sizeof(*d));
    snprintf(d->instance, sizeof(d->instance), "%s", serviceName);
    snprintf(d->domain, sizeof(d->domain), "%s", replyDomain ? replyDomain : "local.");
    snprintf(d->protocol, sizeof(d->protocol), "%s", proto);
    d->if_idx = interfaceIndex;
}

static void DNSSD_API on_cast_resolve(
    DNSServiceRef sdRef,
    DNSServiceFlags flags,
    uint32_t interfaceIndex,
    DNSServiceErrorType err,
    const char *fullname,
    const char *hosttarget,
    uint16_t port_be,
    uint16_t txtLen,
    const unsigned char *txtRecord,
    void *context
) {
    (void)sdRef; (void)flags; (void)interfaceIndex; (void)fullname;
    if (err != kDNSServiceErr_NoError) return;
    CastDiscDev *d = (CastDiscDev *)context;
    if (hosttarget) snprintf(d->host, sizeof(d->host), "%s", hosttarget);
    d->port = ntohs(port_be);
    if (strcmp(d->protocol, "airplay") == 0) {
        copy_txt_key(txtRecord, txtLen, "deviceid", d->id, sizeof(d->id));
        copy_txt_key(txtRecord, txtLen, "model", d->model, sizeof(d->model));
        snprintf(d->name, sizeof(d->name), "%s", d->instance);
        d->status[0] = '\0';
        d->busy = 0;
    } else {
        copy_txt_key(txtRecord, txtLen, "id", d->id, sizeof(d->id));
        copy_txt_key(txtRecord, txtLen, "fn", d->name, sizeof(d->name));
        copy_txt_key(txtRecord, txtLen, "md", d->model, sizeof(d->model));
        copy_txt_key(txtRecord, txtLen, "rs", d->status, sizeof(d->status));
        char st_buf[16];
        copy_txt_key(txtRecord, txtLen, "st", st_buf, sizeof(st_buf));
        d->busy = (st_buf[0] == '1') ? 1 : 0;
    }
    if (!d->name[0]) snprintf(d->name, sizeof(d->name), "%s", d->instance);
    if (!d->id[0]) snprintf(d->id, sizeof(d->id), "%s", d->instance);
    d->resolved = 1;
}

static void DNSSD_API on_cast_addr(
    DNSServiceRef sdRef,
    DNSServiceFlags flags,
    uint32_t interfaceIndex,
    DNSServiceErrorType err,
    const char *hostname,
    const struct sockaddr *address,
    uint32_t ttl,
    void *context
) {
    (void)sdRef; (void)flags; (void)interfaceIndex; (void)hostname; (void)ttl;
    if (err != kDNSServiceErr_NoError || !address) return;
    if (address->sa_family != AF_INET) return;
    CastDiscDev *d = (CastDiscDev *)context;
    const struct sockaddr_in *sin = (const struct sockaddr_in *)address;
    if (inet_ntop(AF_INET, &sin->sin_addr, d->ip, sizeof(d->ip))) {
        d->got_ip = 1;
    }
}

static void pump_dnssd(DNSServiceRef ref, int max_ms, int *stop_flag) {
    int fd = DNSServiceRefSockFD(ref);
    if (fd < 0) return;
    int elapsed = 0;
    while (elapsed < max_ms) {
        if (stop_flag && *stop_flag) break;
        struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
        int wait = max_ms - elapsed;
        if (wait > 50) wait = 50;
        int rc = poll(&pfd, 1, wait);
        if (rc > 0 && (pfd.revents & POLLIN)) {
            if (DNSServiceProcessResult(ref) != kDNSServiceErr_NoError) break;
        }
        elapsed += wait;
    }
}

static size_t append_json_escaped(char *out, size_t cap, size_t pos, const char *s) {
    if (pos < cap) out[pos++] = '"';
    for (size_t i = 0; s && s[i] && pos + 6 < cap; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c == '"' || c == '\\') {
            out[pos++] = '\\';
            out[pos++] = (char)c;
        } else if (c >= 0x20 && c != 0x7f) {
            out[pos++] = (char)c;
        }
    }
    if (pos < cap) out[pos++] = '"';
    return pos;
}

static size_t append_raw(char *out, size_t cap, size_t pos, const char *s) {
    for (size_t i = 0; s && s[i] && pos < cap; i++) {
        out[pos++] = s[i];
    }
    return pos;
}

// Discover Cast devices passively via macOS mDNSResponder, writing JSON array into `out_buf`.
int32_t cast_discover_json(uint8_t *out_buf, uint64_t out_cap, int32_t timeout_ms) {
    if (!out_buf || out_cap < 32) return -1;
    if (timeout_ms <= 0) timeout_ms = 500;
    CastDiscCtx ctx;
    memset(&ctx, 0, sizeof(ctx));

    DNSServiceRef browse_ref = NULL;
    ctx.cur_proto = "chromecast";
    if (DNSServiceBrowse(&browse_ref, 0, 0, "_googlecast._tcp", "local.", on_cast_browse, &ctx) == kDNSServiceErr_NoError) {
        int browse_ms = timeout_ms / 2;
        if (browse_ms < 200) browse_ms = 200;
        pump_dnssd(browse_ref, browse_ms, NULL);
        DNSServiceRefDeallocate(browse_ref);
    }
    DNSServiceRef air_ref = NULL;
    ctx.cur_proto = "airplay";
    if (DNSServiceBrowse(&air_ref, 0, 0, "_airplay._tcp", "local.", on_cast_browse, &ctx) == kDNSServiceErr_NoError) {
        int air_ms = timeout_ms / 3;
        if (air_ms < 150) air_ms = 150;
        pump_dnssd(air_ref, air_ms, NULL);
        DNSServiceRefDeallocate(air_ref);
    }

    for (int i = 0; i < ctx.count; i++) {
        CastDiscDev *d = &ctx.devs[i];
        const char *reg = (strcmp(d->protocol, "airplay") == 0) ? "_airplay._tcp" : "_googlecast._tcp";
        DNSServiceRef res_ref = NULL;
        if (DNSServiceResolve(&res_ref, 0, d->if_idx, d->instance, reg, d->domain, on_cast_resolve, d) == kDNSServiceErr_NoError) {
            pump_dnssd(res_ref, 300, &d->resolved);
            DNSServiceRefDeallocate(res_ref);
        }
        if (d->resolved && d->host[0]) {
            DNSServiceRef addr_ref = NULL;
            if (DNSServiceGetAddrInfo(&addr_ref, 0, d->if_idx, kDNSServiceProtocol_IPv4, d->host, on_cast_addr, d) == kDNSServiceErr_NoError) {
                pump_dnssd(addr_ref, 300, &d->got_ip);
                DNSServiceRefDeallocate(addr_ref);
            }
        }
    }

    char *out = (char *)out_buf;
    size_t cap = (size_t)out_cap;
    size_t pos = 0;
    pos = append_raw(out, cap, pos, "{\"devices\":[");
    int emitted = 0;
    for (int i = 0; i < ctx.count; i++) {
        CastDiscDev *d = &ctx.devs[i];
        if (!d->resolved || !d->got_ip || d->port == 0) continue;
        // Skip duplicate AirPlay entry when the same TV IP was already discovered as Chromecast
        if (strcmp(d->protocol, "airplay") == 0) {
            int dup_cc = 0;
            for (int j = 0; j < i; j++) {
                if (ctx.devs[j].resolved && ctx.devs[j].got_ip && strcmp(ctx.devs[j].ip, d->ip) == 0 && strcmp(ctx.devs[j].protocol, "chromecast") == 0) {
                    dup_cc = 1;
                    break;
                }
            }
            if (dup_cc) continue;
        }
        if (emitted > 0) pos = append_raw(out, cap, pos, ",");
        emitted++;
        pos = append_raw(out, cap, pos, "{\"id\":");
        pos = append_json_escaped(out, cap, pos, d->id);
        pos = append_raw(out, cap, pos, ",\"name\":");
        pos = append_json_escaped(out, cap, pos, d->name);
        pos = append_raw(out, cap, pos, ",\"model\":");
        pos = append_json_escaped(out, cap, pos, d->model);
        pos = append_raw(out, cap, pos, ",\"ip\":");
        pos = append_json_escaped(out, cap, pos, d->ip);
        char pbuf[32];
        snprintf(pbuf, sizeof(pbuf), ",\"port\":%u,\"protocol\":", (unsigned)d->port);
        pos = append_raw(out, cap, pos, pbuf);
        pos = append_json_escaped(out, cap, pos, d->protocol[0] ? d->protocol : "chromecast");
        pos = append_raw(out, cap, pos, ",\"status\":");
        pos = append_json_escaped(out, cap, pos, d->status);
        pos = append_raw(out, cap, pos, d->busy ? ",\"busy\":true}" : ",\"busy\":false}");
    }
    pos = append_raw(out, cap, pos, "]}");
    return (int32_t)pos;
}

// Terminate a background ffmpeg process group cleanly and wait briefly before force-killing so
// no trailing HLS segment gets written after remove_tree runs.
void cast_kill_pgroup(int32_t pid) {
    if (pid <= 1) return;
    kill(-pid, SIGTERM);
    kill(pid, SIGTERM);
    for (int i = 0; i < 15; i++) {
        pid_t w = waitpid(pid, NULL, WNOHANG);
        if (w == pid) return;
        if (kill(pid, 0) != 0) return;
        usleep(10000);
    }
    kill(-pid, SIGKILL);
    kill(pid, SIGKILL);
    for (int i = 0; i < 5; i++) {
        pid_t w = waitpid(pid, NULL, WNOHANG);
        if (w == pid || kill(pid, 0) != 0) return;
        usleep(10000);
    }
}

// Return 1 if `pid` is still running, 0 if exited/gone (reaping zombie if direct child).
int32_t cast_pid_alive(int32_t pid) {
    if (pid <= 1) return 0;
    int st = 0;
    pid_t w = waitpid(pid, &st, WNOHANG);
    if (w == pid) return 0;
    return (kill(pid, 0) == 0) ? 1 : 0;
}

// Move a file or folder safely to macOS Trash via NSFileManager (returns 1 on success, 0 on failure).
int32_t cast_trash_path(const uint8_t *path_bytes, uint64_t path_len) {
#ifdef __APPLE__
    if (!path_bytes || path_len == 0 || path_len >= 4095 || memchr(path_bytes, 0, (size_t)path_len)) return 0;
    char path[4096];
    memcpy(path, path_bytes, (size_t)path_len);
    path[path_len] = '\0';

    typedef id (*MsgId)(id, SEL);
    typedef id (*MsgIdCStr)(id, SEL, const char *);
    typedef id (*MsgIdId)(id, SEL, id);
    typedef bool (*MsgTrash)(id, SEL, id, id *, id *);

    id cls_str = (id)objc_getClass("NSString");
    id cls_url = (id)objc_getClass("NSURL");
    id cls_fm = (id)objc_getClass("NSFileManager");
    if (!cls_str || !cls_url || !cls_fm) return 0;

    id pool_cls = (id)objc_getClass("NSAutoreleasePool");
    id pool = pool_cls ? ((MsgId)objc_msgSend)(((MsgId)objc_msgSend)(pool_cls, sel_registerName("alloc")), sel_registerName("init")) : NULL;

    int32_t ok = 0;
    id ns_path = ((MsgIdCStr)objc_msgSend)(cls_str, sel_registerName("stringWithUTF8String:"), path);
    id url = ns_path ? ((MsgIdId)objc_msgSend)(cls_url, sel_registerName("fileURLWithPath:"), ns_path) : NULL;
    id fm = ((MsgId)objc_msgSend)(cls_fm, sel_registerName("defaultManager"));
    if (url && fm) {
        id err = NULL;
        ok = ((MsgTrash)objc_msgSend)(fm, sel_registerName("trashItemAtURL:resultingItemURL:error:"), url, NULL, &err) ? 1 : 0;
    }
    if (pool) ((MsgId)objc_msgSend)(pool, sel_registerName("drain"));
    return ok;
#else
    (void)path_bytes;
    (void)path_len;
    return 0;
#endif
}

// Prevent macOS idle system sleep while actively casting to a TV (releases cleanly on stop/shutdown).
static os_unfair_lock g_awake_lock = OS_UNFAIR_LOCK_INIT;
#ifdef __APPLE__
static IOPMAssertionID g_awake_assertion = 0;
static int g_awake_held = 0;
#endif

void cast_power_stay_awake(int32_t enable) {
#ifdef __APPLE__
    os_unfair_lock_lock(&g_awake_lock);
    if (enable && !g_awake_held) {
        CFStringRef reason = CFSTR("Opul active Cast playback");
        IOReturn rc = IOPMAssertionCreateWithName(
            kIOPMAssertionTypePreventUserIdleSystemSleep,
            kIOPMAssertionLevelOn,
            reason,
            &g_awake_assertion
        );
        if (rc == kIOReturnSuccess) {
            g_awake_held = 1;
        }
    } else if (!enable && g_awake_held) {
        IOPMAssertionRelease(g_awake_assertion);
        g_awake_assertion = 0;
        g_awake_held = 0;
    }
    os_unfair_lock_unlock(&g_awake_lock);
#else
    (void)enable;
#endif
}
