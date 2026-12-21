//! Owned progress, shimmer, crossfade, and witnessed-completion primitives.
use crate::row::{BarMotion, BarView, CompletionPhase, RowView, Slot, StatusText, status_label};
use crate::theme::{CAPTION, Theme};
use rune::{Color, Curve, El, LoopSpec, Shape, canvas, col, el, row, text};

const BAR_W: f32 = 120.0;
const BAR_H: f32 = 4.0;
const RING: f32 = 20.0;
const RING_STROKE: f32 = 3.0;
const ENTER: f32 = 0.2;
const EXIT: f32 = 0.15;
const REDUCED_FADE: f32 = 0.15;

pub fn horizontal(key: &str, bar: &BarView, filling: bool, reduced: bool, theme: &Theme) -> El {
    horizontal_width(key, bar, filling, reduced, theme, BAR_W)
}

/// Same owned bar as [`horizontal`], stretched for surfaces such as the details sheet.
pub fn horizontal_width(
    key: &str,
    bar: &BarView,
    filling: bool,
    reduced: bool,
    theme: &Theme,
    width: f32,
) -> El {
    let value = if filling {
        Some(1.0)
    } else {
        bar.value.map(|v| (v / 100.0).clamp(0.0, 1.0))
    };
    let motion = if filling {
        BarMotion::Still
    } else {
        bar.motion
    };
    let mut track = row()
        .key(key)
        .role("progressbar")
        .label(&bar.label)
        .w(width)
        .h(BAR_H)
        .radius(2.0)
        .fill(theme.control)
        .clip_soft(0.0);
    if let Some(value) = value {
        track = track.range_value(f64::from(value), 0.0, 1.0);
        let mut fill = el()
            .key(format!("{key}-fill"))
            .w_frac(value)
            .h_full()
            .fill(fill_color(motion, theme))
            .motion(rune::Spring::new(0.3, 0.0))
            .a11y_hidden();
        if !reduced {
            fill = pulse_fill(fill, motion);
        }
        track = track.child(fill);
    }
    if motion == BarMotion::Sheen && !reduced && value != Some(1.0) {
        track = track.child(sheen(key, value, theme, false));
    }
    track
}

pub fn circular(key: &str, bar: &BarView, filling: bool, reduced: bool, theme: &Theme) -> El {
    let value = if filling {
        Some(1.0)
    } else {
        bar.value.map(|v| (v / 100.0).clamp(0.0, 1.0))
    };
    let motion = if filling {
        BarMotion::Still
    } else {
        bar.motion
    };
    let mut ring = el()
        .key(key)
        .role("progressbar")
        .label(&bar.label)
        .size(RING, RING)
        .child(ring_canvas(
            format!("{key}-track"),
            1.0,
            theme.control,
            RING,
            RING_STROKE,
        ));
    if let Some(value) = value {
        ring = ring.range_value(f64::from(value), 0.0, 1.0);
        let mut arc = ring_canvas(
            format!("{key}-fill"),
            value,
            fill_color(motion, theme),
            RING,
            RING_STROKE,
        )
        .a11y_hidden();
        if !reduced {
            arc = pulse_fill(arc, motion);
        }
        ring = ring.child(arc);
    } else if motion == BarMotion::Sheen && !reduced {
        ring = ring.child(circular_sheen(key, theme));
    }
    ring
}

pub fn status_slot(
    id: &str,
    view: &RowView,
    phase: CompletionPhase,
    circular_progress: bool,
    reduced: bool,
    theme: &Theme,
) -> El {
    let kind = crate::row::status_kind(view, phase);
    let filling = phase == CompletionPhase::Filling;
    let show_check = phase == CompletionPhase::Check;
    let show_progress = kind == Slot::Progress || (view.ring && kind == Slot::Text);
    let show_text = kind == Slot::Text;
    let width = if show_text || show_check || !circular_progress {
        BAR_W
    } else {
        RING
    };
    let progress = progress_body(id, view, filling, circular_progress, reduced, theme);
    let progress_child = if view.ring && show_text {
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .justify_end()
            .child(status_text(id, view.status_text.as_ref(), reduced, theme))
            .child(progress)
    } else {
        progress
    };
    let text_child = if view.ring && show_text {
        el().w_full().h(16.0).a11y_hidden()
    } else {
        row().w_full().center_y().justify_end().child(status_text(
            id,
            view.status_text.as_ref(),
            reduced,
            theme,
        ))
    };
    let mut slot = el()
        .key(format!("status-slot-{id}"))
        .w(width)
        .h(32.0)
        .child(layer(
            format!("progress-layer-{id}"),
            show_progress,
            false,
            reduced,
            progress_child,
        ))
        .child(layer(
            format!("check-layer-{id}"),
            show_check,
            true,
            reduced,
            check(id, theme),
        ))
        .child(layer(
            format!("text-layer-{id}"),
            show_text && !(view.ring && show_text),
            false,
            reduced,
            text_child,
        ));
    if !show_progress && !show_check && !show_text {
        slot = slot.child(el().w(width).h(32.0).a11y_hidden());
    }
    slot
}

fn progress_body(
    id: &str,
    view: &RowView,
    filling: bool,
    circular_progress: bool,
    reduced: bool,
    theme: &Theme,
) -> El {
    let fallback = BarView {
        value: if filling { Some(100.0) } else { None },
        motion: BarMotion::Still,
        label: "Download progress".into(),
    };
    let bar = view.bar.as_ref().unwrap_or(&fallback);
    if circular_progress {
        circular(&format!("progress-{id}"), bar, filling, reduced, theme)
    } else {
        horizontal(&format!("progress-{id}"), bar, filling, reduced, theme)
    }
}

fn status_text(id: &str, text_view: Option<&StatusText>, reduced: bool, theme: &Theme) -> El {
    let Some(text_view) = text_view else {
        return el().w_full().h(16.0).a11y_hidden();
    };
    let label = status_label(text_view);
    let color = if matches!(text_view, StatusText::Failed) {
        theme.danger
    } else {
        theme.muted
    };
    match text_view {
        StatusText::Seeding { .. } if !reduced => seeding_shimmer(id, &label, color, theme),
        StatusText::Label { shimmer: true, .. } if !reduced => {
            text_shimmer(id, &label, color, theme)
        }
        _ => text(label)
            .key(format!("status-text-{id}"))
            .font(CAPTION)
            .color(color)
            .truncate(),
    }
}

fn layer(key: String, active: bool, pop: bool, reduced: bool, child: El) -> El {
    let fade = if reduced {
        REDUCED_FADE
    } else if active {
        ENTER
    } else {
        EXIT
    };
    let mut layer = el()
        .key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center_y()
        .justify_end()
        .opacity(if active { 1.0 } else { 0.0 })
        .opacity_motion(Curve::linear(fade))
        .child(child);
    if !reduced {
        layer = layer.blur(if active { 0.0 } else { 2.0 });
        if pop {
            layer = layer.scale(if active { 1.0 } else { 0.85 });
        }
    }
    if !active {
        layer = layer.a11y_hidden();
    }
    layer
}

fn sheen(key: &str, value: Option<f32>, theme: &Theme, ring: bool) -> El {
    let start = value.unwrap_or(0.0).clamp(0.0, 1.0);
    let (period, from, to) = if value.is_some() {
        (6.0, [1.0, 0.0], [-1.0, 0.0])
    } else {
        (2.6, [-1.0, 0.0], [1.0, 0.0])
    };
    let highlight = if ring {
        if theme.dark { 0.30 } else { 0.22 }
    } else if theme.dark {
        0.14
    } else {
        0.10
    };
    el().key(format!("{key}-empty"))
        .absolute(start * if ring { RING } else { BAR_W }, 0.0)
        .w(if ring {
            RING * (1.0 - start)
        } else {
            BAR_W * (1.0 - start)
        })
        .h_full()
        .clip_soft(0.0)
        .a11y_hidden()
        .child(
            el().key(format!("{key}-sheen"))
                .w_full()
                .h_full()
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [
                        (0.0, Color::TRANSPARENT),
                        (0.25, theme.text.alpha(highlight * 0.5)),
                        (0.5, theme.text.alpha(highlight)),
                        (0.75, theme.text.alpha(highlight * 0.5)),
                        (1.0, Color::TRANSPARENT),
                    ],
                )
                .looping(LoopSpec::slide(period, from, to)),
        )
}

fn circular_sheen(key: &str, theme: &Theme) -> El {
    sheen(key, None, theme, true).child(
        el().key(format!("{key}-hole"))
            .absolute(RING_STROKE, RING_STROKE)
            .size(RING - RING_STROKE * 2.0, RING - RING_STROKE * 2.0)
            .radius((RING - RING_STROKE * 2.0) / 2.0)
            .fill(theme.surface)
            .a11y_hidden(),
    )
}

fn text_shimmer(id: &str, label: &str, color: Color, theme: &Theme) -> El {
    col()
        .key(format!("status-text-{id}"))
        .h(16.0)
        .child(
            text(label)
                .font(CAPTION)
                .color(color)
                .truncate()
                .a11y_hidden(),
        )
        .child(
            el().key(format!("text-sheen-{id}"))
                .absolute(0.0, 0.0)
                .w_full()
                .h(16.0)
                .clip_fade(8.0, 0.0, 8.0, 0.0)
                .looping(LoopSpec::slide(2.6, [-1.0, 0.0], [1.0, 0.0]).easing(rune::Easing::LINEAR))
                .child(
                    el().key(format!("text-copy-{id}"))
                        .w_full()
                        .h(16.0)
                        .looping(
                            LoopSpec::slide(2.6, [1.0, 0.0], [-1.0, 0.0])
                                .easing(rune::Easing::LINEAR),
                        )
                        .child(
                            text(label)
                                .font(CAPTION)
                                .color(theme.text)
                                .absolute(0.0, 0.0),
                        ),
                )
                .a11y_hidden(),
        )
}

fn seeding_shimmer(id: &str, label: &str, color: Color, theme: &Theme) -> El {
    el().key(format!("status-text-{id}"))
        .h(16.0)
        .w(120.0)
        .child(
            text(label)
                .font(CAPTION)
                .color(color)
                .absolute(0.0, 0.0)
                .a11y_hidden(),
        )
        .child(
            el().key(format!("upload-mask-{id}"))
                .absolute(0.0, 0.0)
                .w_full()
                .h(12.0)
                .clip_fade(0.0, 6.0, 0.0, 6.0)
                .looping(LoopSpec::slide(4.0, [0.0, 2.0], [0.0, -1.0]).easing(rune::Easing::LINEAR))
                .child(
                    el().key(format!("upload-copy-{id}"))
                        .w_full()
                        .h(12.0)
                        .looping(
                            LoopSpec::slide(4.0, [0.0, -2.0], [0.0, 1.0])
                                .easing(rune::Easing::LINEAR),
                        )
                        .child(
                            text(label)
                                .font(CAPTION)
                                .color(theme.text)
                                .absolute(0.0, 0.0),
                        ),
                )
                .a11y_hidden(),
        )
}

fn check(id: &str, theme: &Theme) -> El {
    let shape = Shape::new().stroke(
        vec![[4.0, 10.0], [8.0, 14.0], [16.0, 5.0]],
        1.7,
        theme.muted,
    );
    canvas(shape)
        .key(format!("check-{id}"))
        .role("status")
        .label("Download complete")
        .size(20.0, 20.0)
}

fn pulse_fill(fill: El, motion: BarMotion) -> El {
    match motion {
        BarMotion::Pulse => fill.looping(LoopSpec::opacity(2.4, 0.0, 0.45, 1.0)),
        BarMotion::Searching => fill.looping(LoopSpec::opacity(3.2, 0.0, 0.5, 1.0)),
        _ => fill,
    }
}

fn fill_color(motion: BarMotion, theme: &Theme) -> Color {
    match motion {
        BarMotion::Muted => theme.muted.alpha(0.4),
        BarMotion::Searching => theme.muted.alpha(0.6),
        _ => theme.text,
    }
}

fn ring_canvas(key: String, fraction: f32, color: Color, size: f32, stroke: f32) -> El {
    canvas(ring_shape(fraction, color, size, stroke))
        .key(key)
        .absolute(0.0, 0.0)
        .size(size, size)
}

fn ring_shape(fraction: f32, color: Color, size: f32, stroke: f32) -> Shape {
    let radius = (size - stroke) / 2.0;
    let center = size / 2.0;
    let sweep = fraction.clamp(0.0, 1.0) * std::f32::consts::TAU;
    let steps = ((sweep / 0.2).ceil() as usize).max(2);
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = if steps == 0 {
            0.0
        } else {
            sweep * (i as f32 / steps as f32)
        };
        let angle = -std::f32::consts::FRAC_PI_2 + t;
        points.push([center + radius * angle.cos(), center + radius * angle.sin()]);
    }
    if fraction >= 0.999 {
        Shape::new().stroke_with(points, true, stroke, rune::LineCap::Round, color)
    } else if fraction <= 0.0 {
        Shape::new().stroke_with(
            circle_points(center, radius, 32),
            true,
            stroke,
            rune::LineCap::Round,
            color,
        )
    } else {
        Shape::new().stroke(points, stroke, color)
    }
}

fn circle_points(center: f32, radius: f32, steps: usize) -> Vec<[f32; 2]> {
    (0..=steps)
        .map(|i| {
            let angle = std::f32::consts::TAU * (i as f32 / steps as f32);
            [center + radius * angle.cos(), center + radius * angle.sin()]
        })
        .collect()
}
