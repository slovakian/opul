// Native Linux backend for Opul (`torr`):
// - Non-blocking OpenSSL TLS for Google Cast (CastV2) with LAN self-signed certs
// - Raw UDP mDNS QU-bit discovery for `_googlecast._tcp.local` (works alongside avahi-daemon)
// - POSIX sockets, statvfs/lstat helpers, owner-only Unix IPC, FreeDesktop Trash, process group cleanup

#define _GNU_SOURCE
#include <arpa/inet.h>
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/types.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include <openssl/err.h>
#include <openssl/ssl.h>

static uint64_t now_mono_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)(ts.tv_nsec / 1000000L);
}

// ============================================================================
// 1. OpenSSL TLS Socket Pool for CastV2
// ============================================================================

#define MAX_TLS_SLOTS 64

typedef struct {
    int fd;
    SSL *ssl;
    int refs;
} TlsConn;

static pthread_mutex_t g_tls_mu = PTHREAD_MUTEX_INITIALIZER;
static TlsConn *g_tls_slots[MAX_TLS_SLOTS];
static pthread_once_t g_ssl_once = PTHREAD_ONCE_INIT;
static SSL_CTX *g_ssl_ctx = NULL;

static TlsConn *tls_acquire(int32_t handle) {
    if (handle <= 0 || handle > MAX_TLS_SLOTS) return NULL;
    pthread_mutex_lock(&g_tls_mu);
    TlsConn *c = g_tls_slots[handle - 1];
    if (c) c->refs++;
    pthread_mutex_unlock(&g_tls_mu);
    return c;
}

static void tls_release(TlsConn *c) {
    if (!c) return;
    int drop = 0;
    pthread_mutex_lock(&g_tls_mu);
    c->refs--;
    if (c->refs <= 0) drop = 1;
    pthread_mutex_unlock(&g_tls_mu);
    if (drop) {
        if (c->ssl) {
            (void)SSL_shutdown(c->ssl);
            SSL_free(c->ssl);
        }
        if (c->fd >= 0) close(c->fd);
        free(c);
    }
}

static void init_ssl_ctx(void) {
    g_ssl_ctx = SSL_CTX_new(TLS_client_method());
    if (g_ssl_ctx) {
        // Chromecast LAN devices present self-signed certificates.
        SSL_CTX_set_verify(g_ssl_ctx, SSL_VERIFY_NONE, NULL);
    }
}

static int poll_fd_until(int fd, short events, uint64_t deadline_ms) {
    uint64_t now = now_mono_ms();
    if (now >= deadline_ms) return 0;
    int rem = (int)(deadline_ms - now);
    if (rem > 60000) rem = 60000;
    struct pollfd pfd;
    pfd.fd = fd;
    pfd.events = events;
    pfd.revents = 0;
    int rc;
    do {
        rc = poll(&pfd, 1, rem);
    } while (rc < 0 && errno == EINTR);
    return rc;
}

static void set_cloexec(int fd) {
    int flags = fcntl(fd, F_GETFD, 0);
    if (flags >= 0) (void)fcntl(fd, F_SETFD, flags | FD_CLOEXEC);
}

static void set_nonblock(int fd) {
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags >= 0) (void)fcntl(fd, F_SETFL, flags | O_NONBLOCK);
}

int32_t cast_tls_connect(const uint8_t *host_bytes, uint64_t host_len, uint16_t port, int32_t timeout_ms) {
    if (!host_bytes || host_len == 0 || host_len >= 256 || port == 0) return -1;
    pthread_once(&g_ssl_once, init_ssl_ctx);
    if (!g_ssl_ctx) return -1;

    char host[256];
    memcpy(host, host_bytes, (size_t)host_len);
    host[host_len] = '\0';

    char port_s[16];
    snprintf(port_s, sizeof(port_s), "%u", (unsigned)port);

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;

    struct addrinfo *res = NULL;
    if (getaddrinfo(host, port_s, &hints, &res) != 0 || !res) return -1;

    int fd = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (fd < 0) {
        freeaddrinfo(res);
        return -1;
    }
    set_cloexec(fd);
    set_nonblock(fd);

    int one = 1;
    (void)setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));

    uint64_t deadline = now_mono_ms() + (uint64_t)(timeout_ms > 0 ? timeout_ms : 5000);
    int crc = connect(fd, res->ai_addr, res->ai_addrlen);
    freeaddrinfo(res);

    if (crc < 0) {
        if (errno != EINPROGRESS) {
            close(fd);
            return -1;
        }
        int prc = poll_fd_until(fd, POLLOUT, deadline);
        if (prc <= 0) {
            close(fd);
            return -1;
        }
        int so_err = 0;
        socklen_t slen = sizeof(so_err);
        if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &so_err, &slen) != 0 || so_err != 0) {
            close(fd);
            return -1;
        }
    }

    SSL *ssl = SSL_new(g_ssl_ctx);
    if (!ssl) {
        close(fd);
        return -1;
    }
    SSL_set_fd(ssl, fd);

    for (;;) {
        int rc = SSL_connect(ssl);
        if (rc == 1) break;
        int err = SSL_get_error(ssl, rc);
        if (err == SSL_ERROR_WANT_READ) {
            if (poll_fd_until(fd, POLLIN, deadline) <= 0) {
                SSL_free(ssl);
                close(fd);
                return -1;
            }
        } else if (err == SSL_ERROR_WANT_WRITE) {
            if (poll_fd_until(fd, POLLOUT, deadline) <= 0) {
                SSL_free(ssl);
                close(fd);
                return -1;
            }
        } else {
            SSL_free(ssl);
            close(fd);
            return -1;
        }
    }

    TlsConn *conn = (TlsConn *)calloc(1, sizeof(*conn));
    if (!conn) {
        SSL_shutdown(ssl);
        SSL_free(ssl);
        close(fd);
        return -1;
    }
    conn->fd = fd;
    conn->ssl = ssl;
    conn->refs = 1;

    int32_t handle = -1;
    pthread_mutex_lock(&g_tls_mu);
    for (int i = 0; i < MAX_TLS_SLOTS; i++) {
        if (g_tls_slots[i] == NULL) {
            g_tls_slots[i] = conn;
            handle = i + 1;
            break;
        }
    }
    pthread_mutex_unlock(&g_tls_mu);

    if (handle < 0) {
        tls_release(conn);
    }
    return handle;
}

int32_t cast_local_network_check(const uint8_t *host_bytes, uint64_t host_len, uint16_t port, int32_t timeout_ms) {
    (void)host_bytes;
    (void)host_len;
    (void)port;
    (void)timeout_ms;
    // Linux has no macOS Local Network privacy gate.
    return 1;
}

int32_t cast_tls_send(int32_t handle, const uint8_t *buf, uint64_t len, int32_t timeout_ms) {
    if (!buf || len == 0) return 0;
    TlsConn *conn = tls_acquire(handle);
    if (!conn) return -1;

    uint64_t deadline = now_mono_ms() + (uint64_t)(timeout_ms > 0 ? timeout_ms : 5000);
    uint64_t off = 0;
    int32_t rc = 0;
    while (off < len) {
        uint64_t rem = len - off;
        int chunk = rem > 65536ULL ? 65536 : (int)rem;
        int n = SSL_write(conn->ssl, buf + off, chunk);
        if (n > 0) {
            off += (uint64_t)n;
            continue;
        }
        int err = SSL_get_error(conn->ssl, n);
        if (err == SSL_ERROR_WANT_READ) {
            if (poll_fd_until(conn->fd, POLLIN, deadline) <= 0) { rc = -1; break; }
        } else if (err == SSL_ERROR_WANT_WRITE) {
            if (poll_fd_until(conn->fd, POLLOUT, deadline) <= 0) { rc = -1; break; }
        } else {
            rc = -1;
            break;
        }
    }
    tls_release(conn);
    return rc;
}

int32_t cast_tls_recv_exact(int32_t handle, uint8_t *buf, uint64_t len, int32_t timeout_ms) {
    if (!buf || len == 0 || len > 16777216ULL) return -1;
    TlsConn *conn = tls_acquire(handle);
    if (!conn) return -1;

    uint64_t deadline = now_mono_ms() + (uint64_t)(timeout_ms > 0 ? timeout_ms : 5000);
    uint64_t off = 0;
    int32_t rc = -1;
    while (off < len) {
        uint64_t rem = len - off;
        int chunk = rem > 65536ULL ? 65536 : (int)rem;
        int n = SSL_read(conn->ssl, buf + off, chunk);
        if (n > 0) {
            off += (uint64_t)n;
            continue;
        }
        int err = SSL_get_error(conn->ssl, n);
        if (err == SSL_ERROR_WANT_READ) {
            if (poll_fd_until(conn->fd, POLLIN, deadline) <= 0) { off = 0; break; }
        } else if (err == SSL_ERROR_WANT_WRITE) {
            if (poll_fd_until(conn->fd, POLLOUT, deadline) <= 0) { off = 0; break; }
        } else {
            off = 0;
            break;
        }
    }
    if (off == len) rc = (int32_t)off;
    tls_release(conn);
    return rc;
}

void cast_tls_close(int32_t handle) {
    if (handle <= 0 || handle > MAX_TLS_SLOTS) return;
    TlsConn *conn = NULL;
    pthread_mutex_lock(&g_tls_mu);
    conn = g_tls_slots[handle - 1];
    g_tls_slots[handle - 1] = NULL;
    pthread_mutex_unlock(&g_tls_mu);
    if (conn) {
        if (conn->fd >= 0) (void)shutdown(conn->fd, SHUT_RDWR);
        tls_release(conn);
    }
}

// ============================================================================
// 2. Local LAN Routing, Disk Space & Sparse Block Helpers
// ============================================================================

int32_t cast_local_ipv4_for(const uint8_t *peer_bytes, uint64_t peer_len, uint8_t *out_buf, uint64_t out_cap) {
    if (!peer_bytes || peer_len == 0 || peer_len >= 64 || !out_buf || out_cap < 16) return -1;
    char peer[64];
    memcpy(peer, peer_bytes, (size_t)peer_len);
    peer[peer_len] = '\0';

    struct sockaddr_in dst;
    memset(&dst, 0, sizeof(dst));
    dst.sin_family = AF_INET;
    dst.sin_port = htons(8009);
    if (inet_pton(AF_INET, peer, &dst.sin_addr) != 1) return -1;

    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd < 0) return -1;
    set_cloexec(fd);
    if (connect(fd, (struct sockaddr *)&dst, sizeof(dst)) != 0) {
        close(fd);
        return -1;
    }
    struct sockaddr_in local;
    socklen_t llen = sizeof(local);
    if (getsockname(fd, (struct sockaddr *)&local, &llen) != 0) {
        close(fd);
        return -1;
    }
    close(fd);

    char ipstr[INET_ADDRSTRLEN];
    if (!inet_ntop(AF_INET, &local.sin_addr, ipstr, sizeof(ipstr))) return -1;
    size_t n = strlen(ipstr);
    if (n > (size_t)out_cap) return -1;
    memcpy(out_buf, ipstr, n);
    return (int32_t)n;
}

uint64_t cast_disk_free_bytes(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 4096) return 0;
    char p[4096];
    memcpy(p, path_bytes, (size_t)path_len);
    p[path_len] = '\0';
    struct statvfs st;
    if (statvfs(p, &st) != 0) return 0;
    return (uint64_t)st.f_bavail * (uint64_t)st.f_frsize;
}

uint64_t cast_file_allocated_bytes(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 4096) return 0;
    char p[4096];
    memcpy(p, path_bytes, (size_t)path_len);
    p[path_len] = '\0';
    struct stat st;
    if (lstat(p, &st) != 0) return 0;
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
    return (uint64_t)ru.ru_maxrss * 1024ULL;
}

// ============================================================================
// 3. Owner-Only Unix Domain Socket IPC
// ============================================================================

int32_t unix_listen(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 104) return -1;
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path_bytes, (size_t)path_len);
    addr.sun_path[path_len] = '\0';

    (void)unlink(addr.sun_path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    set_cloexec(fd);
    set_nonblock(fd);

    mode_t old_mask = umask(0177);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old_mask);
    if (rc != 0) {
        close(fd);
        return -1;
    }
    (void)chmod(addr.sun_path, 0600);
    if (listen(fd, 64) != 0) {
        close(fd);
        (void)unlink(addr.sun_path);
        return -1;
    }
    return fd;
}

int32_t unix_accept_nb(int32_t lfd) {
    if (lfd < 0) return -1;
    int cfd = accept(lfd, NULL, NULL);
    if (cfd < 0) return -1;
    set_cloexec(cfd);
    return cfd;
}

int32_t unix_connect(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 104) return -1;
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path_bytes, (size_t)path_len);
    addr.sun_path[path_len] = '\0';

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    set_cloexec(fd);
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    return fd;
}

// ============================================================================
// 4. Clean-Room Raw UDP mDNS QU-Bit Discovery (`_googlecast._tcp.local`)
// ============================================================================

#define MAX_DISC_DEVS 32
#define MAX_HOST_IPS  32

typedef struct {
    char inst[256];
    char target[256];
    char id[128];
    char name[128];
    char model[128];
    char status[160];
    char ip[64];
    uint16_t port;
    int has_srv;
    int has_txt;
} DiscDev;

typedef struct {
    char host[256];
    char ip[64];
} HostIp;

static int dns_decode_name(const uint8_t *pkt, size_t plen, size_t off, char *out, size_t cap, size_t *next_off) {
    size_t pos = off;
    size_t out_len = 0;
    int jumped = 0;
    int hops = 0;
    while (pos < plen && hops < 32) {
        uint8_t lab = pkt[pos];
        if (lab == 0) {
            if (!jumped) *next_off = pos + 1;
            if (out_len < cap) out[out_len] = '\0';
            else if (cap > 0) out[cap - 1] = '\0';
            return 0;
        }
        if ((lab & 0xC0) == 0xC0) {
            if (pos + 1 >= plen) return -1;
            uint16_t ptr = (uint16_t)(((lab & 0x3F) << 8) | pkt[pos + 1]);
            if (ptr >= plen) return -1;
            if (!jumped) {
                *next_off = pos + 2;
                jumped = 1;
            }
            pos = ptr;
            hops++;
            continue;
        }
        if (lab > 63 || pos + 1 + lab > plen) return -1;
        if (out_len > 0 && out_len + 1 < cap) out[out_len++] = '.';
        for (uint8_t k = 0; k < lab; k++) {
            if (out_len + 1 < cap) out[out_len++] = (char)pkt[pos + 1 + k];
        }
        pos += 1 + lab;
    }
    return -1;
}

static DiscDev *find_or_add_dev(DiscDev *devs, int *count, const char *inst) {
    for (int i = 0; i < *count; i++) {
        if (strcasecmp(devs[i].inst, inst) == 0) return &devs[i];
    }
    if (*count >= MAX_DISC_DEVS) return NULL;
    DiscDev *d = &devs[(*count)++];
    memset(d, 0, sizeof(*d));
    snprintf(d->inst, sizeof(d->inst), "%s", inst);
    return d;
}

static void record_host_ip(HostIp *hips, int *hcount, const char *host, const char *ip) {
    for (int i = 0; i < *hcount; i++) {
        if (strcasecmp(hips[i].host, host) == 0) {
            snprintf(hips[i].ip, sizeof(hips[i].ip), "%s", ip);
            return;
        }
    }
    if (*hcount >= MAX_HOST_IPS) return;
    snprintf(hips[*hcount].host, sizeof(hips[*hcount].host), "%s", host);
    snprintf(hips[*hcount].ip, sizeof(hips[*hcount].ip), "%s", ip);
    (*hcount)++;
}

static void parse_mdns_packet(const uint8_t *pkt, size_t plen, DiscDev *devs, int *dcount, HostIp *hips, int *hcount) {
    if (plen < 12) return;
    uint16_t qdcount = (uint16_t)((pkt[4] << 8) | pkt[5]);
    uint16_t ancount = (uint16_t)((pkt[6] << 8) | pkt[7]);
    uint16_t nscount = (uint16_t)((pkt[8] << 8) | pkt[9]);
    uint16_t arcount = (uint16_t)((pkt[10] << 8) | pkt[11]);

    size_t off = 12;
    char name[256];
    for (uint16_t q = 0; q < qdcount; q++) {
        if (dns_decode_name(pkt, plen, off, name, sizeof(name), &off) != 0) return;
        if (off + 4 > plen) return;
        off += 4;
    }

    uint32_t total_rr = (uint32_t)ancount + (uint32_t)nscount + (uint32_t)arcount;
    for (uint32_t r = 0; r < total_rr && off < plen; r++) {
        if (dns_decode_name(pkt, plen, off, name, sizeof(name), &off) != 0) return;
        if (off + 10 > plen) return;
        uint16_t rtype = (uint16_t)((pkt[off] << 8) | pkt[off + 1]);
        uint16_t rdlen = (uint16_t)((pkt[off + 8] << 8) | pkt[off + 9]);
        off += 10;
        if (off + rdlen > plen) return;

        if (rtype == 12 && strcasestr(name, "_googlecast._tcp.local")) {
            char inst[256];
            size_t dummy = 0;
            if (dns_decode_name(pkt, plen, off, inst, sizeof(inst), &dummy) == 0 && inst[0] != '\0') {
                (void)find_or_add_dev(devs, dcount, inst);
            }
        } else if (rtype == 33 && strcasestr(name, "_googlecast._tcp.local") && rdlen >= 6) {
            uint16_t port = (uint16_t)((pkt[off + 4] << 8) | pkt[off + 5]);
            char tgt[256];
            size_t dummy = 0;
            if (dns_decode_name(pkt, plen, off + 6, tgt, sizeof(tgt), &dummy) == 0) {
                DiscDev *d = find_or_add_dev(devs, dcount, name);
                if (d) {
                    d->port = port;
                    snprintf(d->target, sizeof(d->target), "%s", tgt);
                    d->has_srv = 1;
                }
            }
        } else if (rtype == 16 && strcasestr(name, "_googlecast._tcp.local")) {
            DiscDev *d = find_or_add_dev(devs, dcount, name);
            if (d) {
                d->has_txt = 1;
                size_t p = off;
                size_t end = off + rdlen;
                while (p < end) {
                    uint8_t sl = pkt[p++];
                    if (p + sl > end) break;
                    char kv[256];
                    size_t cp = sl < sizeof(kv) - 1 ? sl : sizeof(kv) - 1;
                    memcpy(kv, pkt + p, cp);
                    kv[cp] = '\0';
                    p += sl;
                    char *eq = strchr(kv, '=');
                    if (!eq) continue;
                    *eq = '\0';
                    const char *val = eq + 1;
                    if (strcmp(kv, "id") == 0) snprintf(d->id, sizeof(d->id), "%s", val);
                    else if (strcmp(kv, "fn") == 0) snprintf(d->name, sizeof(d->name), "%s", val);
                    else if (strcmp(kv, "md") == 0) snprintf(d->model, sizeof(d->model), "%s", val);
                    else if (strcmp(kv, "rs") == 0) snprintf(d->status, sizeof(d->status), "%s", val);
                }
            }
        } else if (rtype == 1 && rdlen == 4) {
            char ipstr[INET_ADDRSTRLEN];
            if (inet_ntop(AF_INET, pkt + off, ipstr, sizeof(ipstr))) {
                record_host_ip(hips, hcount, name, ipstr);
            }
        }
        off += rdlen;
    }
}

static size_t json_append_str(char *buf, size_t cap, size_t pos, const char *s) {
    if (pos < cap) buf[pos++] = '"';
    for (const unsigned char *p = (const unsigned char *)s; p && *p; p++) {
        unsigned char c = *p;
        if (c == '"' || c == '\\') {
            if (pos + 2 < cap) { buf[pos++] = '\\'; buf[pos++] = (char)c; }
        } else if (c >= 32) {
            if (pos + 1 < cap) buf[pos++] = (char)c;
        }
    }
    if (pos < cap) buf[pos++] = '"';
    return pos;
}

static size_t json_append_raw(char *buf, size_t cap, size_t pos, const char *s) {
    size_t n = strlen(s);
    if (pos + n < cap) {
        memcpy(buf + pos, s, n);
        return pos + n;
    }
    return pos;
}

int32_t cast_discover_json(uint8_t *out_buf, uint64_t out_cap, int32_t timeout_ms) {
    if (!out_buf || out_cap < 32) return -1;

    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd < 0) {
        const char *empty = "{\"devices\":[]}";
        size_t n = strlen(empty);
        memcpy(out_buf, empty, n);
        return (int32_t)n;
    }
    set_cloexec(fd);
    set_nonblock(fd);

    int one = 1;
    (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
    unsigned char ttl = 255;
    (void)setsockopt(fd, IPPROTO_IP, IP_MULTICAST_TTL, &ttl, sizeof(ttl));

    // mDNS PTR query for `_googlecast._tcp.local` with QU unicast-response bit (0x8001) set.
    static const uint8_t query[] = {
        0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        11, '_', 'g', 'o', 'o', 'g', 'l', 'e', 'c', 'a', 's', 't',
        4,  '_', 't', 'c', 'p',
        5,  'l', 'o', 'c', 'a', 'l',
        0x00,
        0x00, 0x0c, // TYPE PTR
        0x80, 0x01, // CLASS IN + QU bit
    };

    struct sockaddr_in mcast;
    memset(&mcast, 0, sizeof(mcast));
    mcast.sin_family = AF_INET;
    mcast.sin_port = htons(5353);
    inet_pton(AF_INET, "224.0.0.251", &mcast.sin_addr);

    (void)sendto(fd, query, sizeof(query), 0, (struct sockaddr *)&mcast, sizeof(mcast));

    DiscDev devs[MAX_DISC_DEVS];
    HostIp hips[MAX_HOST_IPS];
    int dcount = 0;
    int hcount = 0;

    int wait_ms = timeout_ms > 100 ? timeout_ms : 650;
    uint64_t deadline = now_mono_ms() + (uint64_t)wait_ms;
    uint8_t rx[4096];

    while (now_mono_ms() < deadline) {
        int rc = poll_fd_until(fd, POLLIN, deadline);
        if (rc <= 0) break;
        for (;;) {
            ssize_t n = recv(fd, rx, sizeof(rx), 0);
            if (n <= 0) break;
            parse_mdns_packet(rx, (size_t)n, devs, &dcount, hips, &hcount);
        }
    }
    close(fd);

    // Resolve SRV target hostnames to IPv4 addresses
    for (int i = 0; i < dcount; i++) {
        if (devs[i].target[0] == '\0') continue;
        for (int h = 0; h < hcount; h++) {
            if (strcasecmp(devs[i].target, hips[h].host) == 0) {
                snprintf(devs[i].ip, sizeof(devs[i].ip), "%s", hips[h].ip);
                break;
            }
        }
    }

    char *out = (char *)out_buf;
    size_t cap = (size_t)out_cap;
    size_t pos = json_append_raw(out, cap, 0, "{\"devices\":[");
    int emitted = 0;
    for (int i = 0; i < dcount; i++) {
        if (devs[i].ip[0] == '\0' || devs[i].port == 0) continue;
        if (emitted > 0) pos = json_append_raw(out, cap, pos, ",");
        const char *id = devs[i].id[0] ? devs[i].id : devs[i].ip;
        const char *name = devs[i].name[0] ? devs[i].name : devs[i].inst;
        const char *model = devs[i].model[0] ? devs[i].model : "Chromecast";
        int busy = (devs[i].status[0] != '\0' && strcasecmp(devs[i].status, "Backdrop") != 0) ? 1 : 0;
        pos = json_append_raw(out, cap, pos, "{\"id\":");
        pos = json_append_str(out, cap, pos, id);
        pos = json_append_raw(out, cap, pos, ",\"name\":");
        pos = json_append_str(out, cap, pos, name);
        pos = json_append_raw(out, cap, pos, ",\"model\":");
        pos = json_append_str(out, cap, pos, model);
        pos = json_append_raw(out, cap, pos, ",\"ip\":");
        pos = json_append_str(out, cap, pos, devs[i].ip);
        char pbuf[32];
        snprintf(pbuf, sizeof(pbuf), ",\"port\":%u,\"protocol\":\"chromecast\",\"status\":", (unsigned)devs[i].port);
        pos = json_append_raw(out, cap, pos, pbuf);
        pos = json_append_str(out, cap, pos, devs[i].status);
        pos = json_append_raw(out, cap, pos, busy ? ",\"busy\":true}" : ",\"busy\":false}");
        emitted++;
    }
    pos = json_append_raw(out, cap, pos, "]}");
    return (int32_t)pos;
}

// ============================================================================
// 5. Process Group Cleanup, FreeDesktop Trash & Power Assertion Stub
// ============================================================================

void cast_kill_pgroup(int32_t pid) {
    if (pid <= 1) return;
    (void)kill((pid_t)(-pid), SIGTERM);
    (void)kill((pid_t)pid, SIGTERM);
    for (int i = 0; i < 15; i++) {
        pid_t w = waitpid((pid_t)pid, NULL, WNOHANG);
        if (w == (pid_t)pid) return;
        if (kill((pid_t)pid, 0) != 0) return;
        usleep(10000);
    }
    (void)kill((pid_t)(-pid), SIGKILL);
    (void)kill((pid_t)pid, SIGKILL);
    for (int i = 0; i < 5; i++) {
        pid_t w = waitpid((pid_t)pid, NULL, WNOHANG);
        if (w == (pid_t)pid || kill((pid_t)pid, 0) != 0) return;
        usleep(10000);
    }
}

int32_t cast_pid_alive(int32_t pid) {
    if (pid <= 1) return 0;
    int st = 0;
    pid_t w = waitpid((pid_t)pid, &st, WNOHANG);
    if (w == (pid_t)pid) return 0;
    if (kill((pid_t)pid, 0) == 0) return 1;
    return errno == EPERM ? 1 : 0;
}

static void mkdir_p_simple(const char *dir) {
    char tmp[4096];
    snprintf(tmp, sizeof(tmp), "%s", dir);
    for (char *p = tmp + 1; *p; p++) {
        if (*p == '/') {
            *p = '\0';
            (void)mkdir(tmp, 0700);
            *p = '/';
        }
    }
    (void)mkdir(tmp, 0700);
}

int32_t cast_trash_path(const uint8_t *path_bytes, uint64_t path_len) {
    if (!path_bytes || path_len == 0 || path_len >= 4096) return 0;
    char src[4096];
    memcpy(src, path_bytes, (size_t)path_len);
    src[path_len] = '\0';

    const char *xdg = getenv("XDG_DATA_HOME");
    const char *home = getenv("HOME");
    char trash_base[4096];
    if (xdg && xdg[0] != '\0') {
        snprintf(trash_base, sizeof(trash_base), "%s/Trash", xdg);
    } else if (home && home[0] != '\0') {
        snprintf(trash_base, sizeof(trash_base), "%s/.local/share/Trash", home);
    } else {
        return 0;
    }

    char files_dir[4096];
    char info_dir[4096];
    snprintf(files_dir, sizeof(files_dir), "%s/files", trash_base);
    snprintf(info_dir, sizeof(info_dir), "%s/info", trash_base);
    mkdir_p_simple(files_dir);
    mkdir_p_simple(info_dir);

    const char *base = strrchr(src, '/');
    base = base ? base + 1 : src;
    if (base[0] == '\0') return 0;

    char dst[4096];
    char unique_name[512];
    snprintf(unique_name, sizeof(unique_name), "%s", base);
    snprintf(dst, sizeof(dst), "%s/%s", files_dir, unique_name);
    struct stat st;
    if (lstat(dst, &st) == 0) {
        snprintf(unique_name, sizeof(unique_name), "%s.%llu", base, (unsigned long long)now_mono_ms());
        snprintf(dst, sizeof(dst), "%s/%s", files_dir, unique_name);
    }

    if (rename(src, dst) != 0) {
        // Cross-filesystem move or permissions failure -> let Blood fall back to remove_tree
        return 0;
    }

    char info_path[4096];
    snprintf(info_path, sizeof(info_path), "%s/%s.trashinfo", info_dir, unique_name);
    FILE *fp = fopen(info_path, "w");
    if (fp) {
        time_t now = time(NULL);
        struct tm tmv;
        localtime_r(&now, &tmv);
        char dt[32];
        strftime(dt, sizeof(dt), "%Y-%m-%dT%H:%M:%S", &tmv);
        fprintf(fp, "[Trash Info]\nPath=%s\nDeletionDate=%s\n", src, dt);
        fclose(fp);
    }
    return 1;
}

void cast_power_stay_awake(int32_t enable) {
    (void)enable;
}
