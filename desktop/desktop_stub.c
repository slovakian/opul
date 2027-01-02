// No-op stubs for `opul_desktop` on Linux so cross-platform workspace checks succeed cleanly.
#include <stdint.h>

uint64_t opul_desk_pick_file(uint8_t *out_buf, uint64_t out_cap) { (void)out_buf; (void)out_cap; return 0; }
uint64_t opul_desk_read_clipboard(uint8_t *out_buf, uint64_t out_cap) { (void)out_buf; (void)out_cap; return 0; }
uint64_t opul_desk_file_drop_attach(const uint8_t *title, uint64_t title_len, int32_t wake_wfd) { (void)title; (void)title_len; (void)wake_wfd; return 0; }
void opul_desk_file_drop_detach(void) {}
uint64_t opul_desk_file_drop_is_hovering(void) { return 0; }
uint64_t opul_desk_file_drop_poll(uint8_t *out, uint64_t cap) { (void)out; (void)cap; return 0; }
void opul_desk_activate_window(void) {}
uint64_t opul_desk_reveal_path(const uint8_t *path, uint64_t len, uint64_t select_file) { (void)path; (void)len; (void)select_file; return 0; }
uint64_t opul_desk_trash_path(const uint8_t *path, uint64_t len) { (void)path; (void)len; return 0; }
uint64_t opul_desk_open_local_net_settings(void) { return 0; }
uint64_t opul_desk_reduce_motion(void) { return 0; }
uint64_t opul_desk_install_app_icon(const uint8_t *res_dir, uint64_t res_len) { (void)res_dir; (void)res_len; return 0; }
uint64_t opul_desk_load_app_icon_rgba(const uint8_t *res_dir, uint64_t res_len, uint8_t *out_buf, uint64_t out_cap, uint64_t size_px) { (void)res_dir; (void)res_len; (void)out_buf; (void)out_cap; (void)size_px; return 0; }
uint64_t opul_desk_relaunch_bundle(void) { return 0; }
uint64_t opul_desk_set_window_chrome(const uint8_t *title, uint64_t title_len, uint64_t mode) { (void)title; (void)title_len; (void)mode; return 0; }
uint64_t opul_desk_window_chrome_insets(const uint8_t *title, uint64_t title_len, uint64_t unified_toolbar, float *out_vals, uint64_t out_len) {
    (void)title; (void)title_len; (void)unified_toolbar;
    if (out_vals && out_len >= 5u) {
        out_vals[0] = 0.0f;
        out_vals[1] = 0.0f;
        out_vals[2] = 0.0f;
        out_vals[3] = 0.0f;
        out_vals[4] = 0.0f;
        return 5u;
    }
    return 0;
}
uint64_t opul_desk_window_close(const uint8_t *title, uint64_t title_len) { (void)title; (void)title_len; return 0; }
uint64_t opul_desk_window_minimize(const uint8_t *title, uint64_t title_len) { (void)title; (void)title_len; return 0; }
uint64_t opul_desk_window_zoom(const uint8_t *title, uint64_t title_len) { (void)title; (void)title_len; return 0; }
uint64_t opul_desk_window_set_movable_by_bg(const uint8_t *title, uint64_t title_len, uint64_t enabled) { (void)title; (void)title_len; (void)enabled; return 0; }
uint64_t opul_desk_window_start_drag(const uint8_t *title, uint64_t title_len) { (void)title; (void)title_len; return 0; }
uint64_t opul_desk_bind_window_frame(const uint8_t *title, uint64_t title_len, const uint8_t *state_dir, uint64_t state_dir_len) {
    (void)title; (void)title_len; (void)state_dir; (void)state_dir_len;
    return 0;
}
