use std::borrow::Cow;
use std::sync::OnceLock;

use gpui::{
    AssetSource, Bounds, Div, PathBuilder, Pixels, Rgba, SharedString, Stateful, canvas, div,
    point, prelude::*, px, rgb, svg,
};

pub const BG: u32 = 0x282c33;
pub const SURFACE: u32 = 0x2f343e;
pub const ELEVATED: u32 = 0x3b414d;
pub const BORDER: u32 = 0x464b57;
pub const TEXT: u32 = 0xdce0e5;
pub const MUTED: u32 = 0xa9afbc;
pub const ACCENT: u32 = 0x74ade8;
pub const GREEN: u32 = 0xa1c181;
pub const YELLOW: u32 = 0xdec184;
pub const RED: u32 = 0xd07277;
pub const SELECTED: u32 = 0x74ade82e;
pub const HOVER: u32 = 0xffffff0d;

pub const HISTORY: usize = 120;

static MONO: OnceLock<SharedString> = OnceLock::new();

pub fn init_fonts(installed: &[String]) {
    let family = ["Lilex", "IBM Plex Mono", "JetBrains Mono", "SF Mono", "Menlo"]
        .into_iter()
        .find(|name| installed.iter().any(|f| f == name))
        .unwrap_or("Menlo");
    let _ = MONO.set(family.into());
}

pub fn mono() -> SharedString {
    MONO.get().cloned().unwrap_or_else(|| "Menlo".into())
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if path == "icon.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!("../assets/icon-256.png"))));
        }
        let body = match path {
            "search" => r#"<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/>"#,
            "pause" => r#"<path d="M5.5 3.5v9M10.5 3.5v9"/>"#,
            "play" => r#"<path d="M5 3.5v9l7.5-4.5z"/>"#,
            "chevron-down" => r#"<path d="m4 6 4 4 4-4"/>"#,
            "chevron-right" => r#"<path d="m6 4 4 4-4 4"/>"#,
            "check" => r#"<path d="m3.5 8.5 3 3 6-7"/>"#,
            "plus" => r#"<path d="M8 3.5v9M3.5 8h9"/>"#,
            "close" => r#"<path d="m4 4 8 8M12 4l-8 8"/>"#,
            "list" => r#"<path d="M2.5 4h11M2.5 8h11M2.5 12h11"/>"#,
            "tree" => {
                r#"<path d="M3 3v9.5h4M3 7h4"/><rect x="8.5" y="5.5" width="5" height="3" rx=".5"/><rect x="8.5" y="11" width="5" height="3" rx=".5"/>"#
            }
            "dock-left" => {
                r#"<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M6 3v10"/>"#
            }
            "dock-right" => {
                r#"<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M10 3v10"/>"#
            }
            "dock-bottom" => {
                r#"<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="M2 9.5h12"/>"#
            }
            "graph" => r#"<path d="M2 12.5 5.5 8l3 2.5L14 4"/>"#,
            "refresh" => r#"<path d="M13 8a5 5 0 1 1-1.5-3.5M13 3v2.5h-2.5"/>"#,
            _ => return Ok(None),
        };
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn icon(name: &'static str, color: u32) -> gpui::Svg {
    svg()
        .path(name)
        .size(px(14.))
        .flex_shrink_0()
        .text_color(rgb(color))
}

pub fn icon_button(id: &'static str, name: &'static str, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .rounded_sm()
        .cursor_pointer()
        .hover(|el| el.bg(rgb(ELEVATED)))
        .child(icon(name, if active { ACCENT } else { MUTED }))
}

pub fn label(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(11.))
        .text_color(rgb(MUTED))
        .child(SharedString::from(text.to_uppercase()))
}

pub fn mono_text(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(mono())
        .text_size(px(12.))
        .whitespace_nowrap()
        .child(text.into())
}

pub fn kbd(text: &'static str) -> Div {
    let word = text.chars().all(|c| c.is_ascii_alphabetic());
    let glyphs: Vec<SharedString> = if word {
        vec![text.into()]
    } else {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| SharedString::from(c.to_uppercase().to_string()))
            .collect()
    };
    div()
        .h(px(20.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded_sm()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(SURFACE))
        .text_size(px(12.))
        .text_color(rgb(MUTED))
        .flex_shrink_0()
        .children(
            glyphs
                .into_iter()
                .map(|glyph| div().min_w(px(9.)).flex().justify_center().child(glyph)),
        )
}

pub fn button(id: impl Into<gpui::ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(26.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap_2()
        .flex_shrink_0()
        .rounded_md()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(ELEVATED))
        .cursor_pointer()
        .hover(|el| el.bg(rgb(BORDER)))
        .child(text.into())
}

pub fn meter(fraction: f32, color: u32) -> Div {
    div()
        .h(px(4.))
        .rounded_sm()
        .bg(rgb(ELEVATED))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(fraction.clamp(0., 1.)))
                .bg(rgb(color)),
        )
}

pub fn sparkline(data: Vec<f32>, max: f32, color: u32) -> impl IntoElement {
    let color: Rgba = rgb(color);
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            if data.len() < 2 || max <= 0. {
                return;
            }
            let step = bounds.size.width / (HISTORY - 1) as f32;
            let left = bounds.origin.x + step * (HISTORY - data.len()) as f32;
            let bottom = bounds.origin.y + bounds.size.height;
            let points: Vec<_> = data
                .iter()
                .enumerate()
                .map(|(i, value)| {
                    let fraction = (value / max).clamp(0., 1.);
                    point(
                        left + step * i as f32,
                        bottom - (bounds.size.height - px(1.)) * fraction - px(0.5),
                    )
                })
                .collect();

            let mut fill = PathBuilder::fill();
            fill.move_to(point(points[0].x, bottom));
            for p in &points {
                fill.line_to(*p);
            }
            fill.line_to(point(points[points.len() - 1].x, bottom));
            fill.close();
            if let Ok(path) = fill.build() {
                window.paint_path(path, Rgba { a: 0.16, ..color });
            }

            let mut line = PathBuilder::stroke(px(1.5));
            line.move_to(points[0]);
            for p in &points[1..] {
                line.line_to(*p);
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size_full()
}

pub fn bytes(n: u64) -> String {
    const KB: f64 = 1024.;
    let n = n as f64;
    if n >= KB * KB * KB {
        format!("{:.2} GB", n / (KB * KB * KB))
    } else if n >= KB * KB {
        format!("{:.1} MB", n / (KB * KB))
    } else {
        format!("{:.0} KB", n / KB)
    }
}

pub fn rate(bytes_per_second: f32) -> String {
    if bytes_per_second < 1. {
        "0 KB/s".into()
    } else {
        format!("{}/s", bytes(bytes_per_second as u64))
    }
}

pub fn cpu_time(ms: u64) -> String {
    let seconds = ms / 1000;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}.{:02}", ms % 1000 / 10)
    }
}

pub fn local_time(epoch_seconds: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if epoch_seconds == 0 {
        return "–".into();
    }
    let time = epoch_seconds as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return "–".into();
    }
    format!(
        "{} {} {:02}:{:02}",
        MONTHS[tm.tm_mon.clamp(0, 11) as usize],
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}
