// POSIX/stub implementation of `opul_shell` native bridge on Linux for workspace portability.
#include <signal.h>
#include <stdint.h>
#include <sys/wait.h>
#include <unistd.h>

uint64_t opul_sh_app_init(int32_t wake_rfd, int32_t wake_wfd) { (void)wake_rfd; (void)wake_wfd; return 1; }
void opul_sh_app_pump(int32_t timeout_ms) { if (timeout_ms > 0) usleep((useconds_t)timeout_ms * 1000u); }
uint64_t opul_sh_poll_reopen(void) { return 0; }
uint64_t opul_sh_poll_open_url(uint8_t *out_buf, uint64_t out_cap) { (void)out_buf; (void)out_cap; return 0; }
int32_t opul_sh_spawn_look(const uint8_t *b, uint64_t bl, const uint8_t *c, uint64_t cl, const uint8_t *l, uint64_t ll, const uint8_t *e, uint64_t el) {
    (void)b; (void)bl; (void)c; (void)cl; (void)l; (void)ll; (void)e; (void)el; return -1;
}
uint64_t opul_sh_wait_child_nb(int32_t pid, int64_t *out_info, uint64_t out_cap) {
    if (pid <= 0 || !out_info || out_cap < 3u) return 2u;
    int status = 0;
    pid_t rc = waitpid((pid_t)pid, &status, WNOHANG);
    if (rc == 0) return 0u;
    if (rc < 0) return 2u;
    out_info[0] = (WIFEXITED(status) && WEXITSTATUS(status) == 0) ? 1 : 0;
    out_info[1] = WIFEXITED(status) ? WEXITSTATUS(status) : -1;
    out_info[2] = WIFSIGNALED(status) ? WTERMSIG(status) : 0;
    return 1u;
}
int32_t opul_sh_signal_pgroup(int32_t pid, int32_t sig) { return pid > 0 ? (kill((pid_t)(-pid), sig) == 0 ? 0 : -1) : -1; }
uint64_t opul_sh_pid_alive(int32_t pid) { return (pid > 0 && kill((pid_t)pid, 0) == 0) ? 1u : 0u; }
uint64_t opul_sh_activate_pid(int32_t pid) { (void)pid; return 0; }
uint64_t opul_sh_status_open(int32_t wake_wfd) { (void)wake_wfd; return 0; }
uint64_t opul_sh_status_set_mode(uint64_t h, uint64_t m) { (void)h; (void)m; return 0; }
uint64_t opul_sh_status_set_title(uint64_t h, const uint8_t *t, uint64_t l) { (void)h; (void)t; (void)l; return 0; }
uint64_t opul_sh_status_set_menu(uint64_t h, const uint8_t *s, uint64_t l) { (void)h; (void)s; (void)l; return 0; }
uint64_t opul_sh_status_poll(uint64_t h) { (void)h; return 0; }
uint64_t opul_sh_status_close(uint64_t h) { (void)h; return 0; }
uint64_t opul_sh_media_keys_init(void) { return 0; }
uint64_t opul_sh_media_keys_update(const uint8_t *t, uint64_t tl, const uint8_t *a, uint64_t al, double d, double e, uint64_t p, uint64_t ac, uint64_t hn) {
    (void)t; (void)tl; (void)a; (void)al; (void)d; (void)e; (void)p; (void)ac; (void)hn; return 0;
}
uint64_t opul_sh_media_keys_poll(double *v, uint64_t c) { (void)v; (void)c; return 0; }
uint64_t opul_sh_airplay_show_picker(double x, double y) { (void)x; (void)y; return 0; }
uint64_t opul_sh_airplay_play(const uint8_t *u, uint64_t l, double s) { (void)u; (void)l; (void)s; return 0; }
uint64_t opul_sh_airplay_control(uint64_t c, double v) { (void)c; (void)v; return 0; }
uint64_t opul_sh_airplay_poll(double *s, uint64_t c) { (void)s; (void)c; return 0; }
uint64_t opul_sh_login_item_status(void) { return 3u; }
uint64_t opul_sh_login_item_set(uint64_t e) { (void)e; return 0; }
uint64_t opul_sh_open_local_net_settings(void) { return 0; }
uint64_t opul_sh_reveal_path(const uint8_t *p, uint64_t l, uint64_t sf) { (void)p; (void)l; (void)sf; return 0; }
uint64_t opul_sh_read_clipboard(uint8_t *o, uint64_t c) { (void)o; (void)c; return 0; }
uint64_t opul_sh_pick_file(uint8_t *o, uint64_t c) { (void)o; (void)c; return 0; }
uint64_t opul_sh_relaunch_bundle(void) { return 0; }
