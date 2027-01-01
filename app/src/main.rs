// BanaPE — GPUI front end entry point.
// Replaces the Tauri + Vue + WebView2 shell; the Rust engine stays untouched.
mod app;
mod data;
mod elevation;
mod i18n;
mod iso;
mod theme;
mod view;

#[cfg(test)]
mod caption_tests;
#[cfg(test)]
mod locale_label_tests;

use std::borrow::Cow;
use std::path::PathBuf;

use gpui::*;
use gpui_platform::application;

/// Bundled font bytes. SPEC section 3.2 requires the CJK families to travel inside the
/// binary so a clean Windows install still draws serif headings; the four variable
/// faces cover dynamic weights, the twelve static instances pin 500 / 600 / 700.
static BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/static/BanaPE-NotoSerifSC-500.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSerifSC-600.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSerifSC-700.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSansSC-500.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSansSC-600.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSansSC-700.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSerifKR-500.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSerifKR-600.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSerifKR-700.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSansKR-500.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSansKR-600.ttf"),
    include_bytes!("../assets/fonts/static/BanaPE-NotoSansKR-700.ttf"),
];

/// Register the bundled CJK families before the first frame. System `%WINDIR%` fonts are
/// only a last resort for developers who stripped the asset directory.
fn register_fonts(cx: &mut App) {
    let mut fonts: Vec<Cow<'static, [u8]>> = BUNDLED_FONTS
        .iter()
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();

    if fonts.is_empty()
        && let Ok(windir) = std::env::var("WINDIR")
    {
        for name in ["NotoSansSC-VF.ttf", "NotoSerifSC-VF.ttf"] {
            let path = PathBuf::from(&windir).join("Fonts").join(name);
            if let Ok(bytes) = std::fs::read(&path) {
                fonts.push(Cow::Owned(bytes));
            }
        }
    }

    if fonts.is_empty() {
        eprintln!("[fonts] no bundled CJK font found; falling back to system families");
        return;
    }
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!("[fonts] registration failed: {err:?}");
    }
}

/// Developer hook for the screenshot harness: `BANAPE_DEV_SIZE=800x600`.
fn dev_window_size() -> Option<Bounds<Pixels>> {
    let raw = std::env::var("BANAPE_DEV_SIZE").ok()?;
    let (w, h) = raw.split_once('x')?;
    Some(Bounds {
        origin: point(px(320.), px(120.)),
        size: size(
            px(w.trim().parse::<f32>().ok()?),
            px(h.trim().parse::<f32>().ok()?),
        ),
    })
}

fn main() {
    application().run(|cx: &mut App| {
        register_fonts(cx);

        let bounds = Bounds {
            origin: point(px(320.), px(170.)),
            size: size(px(theme::WINDOW_W), px(theme::WINDOW_H)),
        };
        let bounds = dev_window_size().unwrap_or(bounds);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("BanaPE".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(theme::WINDOW_MIN_W), px(theme::WINDOW_MIN_H))),
            ..Default::default()
        };
        // An elevated copy started by a build press carries `--resume-build <file>`; the wizard
        // state it names was written by the ordinary copy that raised the UAC prompt.
        let resume = elevation::resume_from_args(std::env::args());
        cx.open_window(options, move |_window, cx| {
            cx.new(|cx| app::BanaPe::with_resume(cx, resume))
        })
        .detach_and_log_err(cx);
    });
}
