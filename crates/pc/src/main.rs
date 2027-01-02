//! zrStream on the computer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod blue;
mod effects;
mod float;
mod frost;
mod hub;
mod keys;
mod knobs;
mod osd;
mod pane;
#[cfg(windows)]
mod quiet;
mod shell;
#[cfg_attr(feature = "demo", allow(dead_code))]
mod sound;
mod stage;
mod theme;
mod tray;
mod ui;
mod welcome;
#[cfg(windows)]
mod win;
#[cfg(test)]
mod window_tests;

use gpui_kit::assets::{Assets as DefaultAssets, icon_assets};
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
use zrstream_core::engine::Engine;

// Icons the component library does not ship by default. A name used in the app
// but missing here draws nothing; the test below catches that.
icon_assets!(
    ExtraIcons,
    [
        Activity,
        AppWindow,
        ArrowDownUp,
        AudioLines,
        AudioWaveform,
        BatteryCharging,
        BatteryMedium,
        BellOff,
        BellRing,
        Binary,
        Bluetooth,
        Cable,
        ChartLine,
        ChartNoAxesColumn,
        CheckCheck,
        Circle,
        CircleDot,
        Clapperboard,
        Clock,
        CloudOff,
        Contrast,
        Cpu,
        Disc,
        Download,
        Drum,
        FastForward,
        Feather,
        Footprints,
        Gamepad2,
        Gauge,
        Gem,
        Globe,
        Grip,
        Headphones,
        HeartCrack,
        Hourglass,
        House,
        Info,
        Keyboard,
        Laptop,
        Layers,
        Leaf,
        Link,
        ListChecks,
        MapPin,
        Merge,
        Mic,
        MicOff,
        MicVocal,
        Monitor,
        MousePointerClick,
        MoveHorizontal,
        Music,
        Package,
        PaintBucket,
        Palette,
        PanelLeftClose,
        PanelLeftOpen,
        Pause,
        Percent,
        PictureInPicture2,
        Play,
        Power,
        Radar,
        Radio,
        RectangleHorizontal,
        RectangleVertical,
        RefreshCw,
        Repeat,
        RotateCcw,
        Route,
        Rows3,
        Scaling,
        Settings,
        Shapes,
        ShieldCheck,
        SkipBack,
        SkipForward,
        SlidersHorizontal,
        SlidersVertical,
        Smartphone,
        Snowflake,
        Sparkles,
        Speaker,
        Speech,
        SunMoon,
        Tablet,
        Tag,
        Timer,
        Trash,
        TrendingDown,
        Unplug,
        Usb,
        UserPen,
        Video,
        Volume1,
        Volume2,
        VolumeX,
        WandSparkles,
        Wifi,
        Wind,
        X,
        Zap,
        ZapOff
    ]
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ExtraIcons.load(path)? {
            Some(b) => Ok(Some(b)),
            None => DefaultAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v = ExtraIcons.list(path)?;
        v.extend(DefaultAssets.list(path)?);
        Ok(v)
    }
}

pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
];

/// `ZRSTREAM_HOME`, a folder called `data` beside the exe, or where the system keeps such things.
fn home() -> PathBuf {
    if let Some(d) = std::env::var_os("ZRSTREAM_HOME") {
        return d.into();
    }
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("data")));
    if let Some(d) = beside.filter(|d| d.is_dir()) {
        return d;
    }
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME")).map(PathBuf::from);
    let base = base.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")));
    base.unwrap_or_else(std::env::temp_dir).join("zrstream")
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let hidden = first.as_ref().is_some_and(|a| a == tray::HIDDEN);
    if first.as_ref().is_some_and(|a| a == "--hum") {
        std::process::exit(
            sound::hum(120, args.next().and_then(|a| a.to_str()?.parse().ok())).is_err() as i32
        );
    }
    if first.as_ref().is_some_and(|a| a == "--try-sound") {
        let (good, said) = sound::try_out();
        let _ = std::fs::write(args.next().unwrap_or("zrstream-sound.txt".into()), said);
        std::process::exit(!good as i32);
    }
    #[cfg(windows)]
    if first.as_ref().is_some_and(|a| a == "--try-ticks") {
        let (good, said) = sound::try_ticks().unwrap_or_else(|e| (false, format!("{e:#}\n")));
        let _ = std::fs::write(args.next().unwrap_or("zrstream-ticks.txt".into()), said);
        std::process::exit(!good as i32);
    }
    #[cfg(windows)]
    if first.is_some_and(|a| a == "--try-float") {
        let name = PathBuf::from(args.next().unwrap_or("zrstream-float".into()));
        let (good, said) = float::try_out(&name.with_extension("bmp"));
        let (fine, words) = osd::try_out(&name.with_file_name("volume.bmp"));
        let (good, said) = (good && fine, said + "Volume panel:\n" + &words);
        let _ = std::fs::write(name.with_extension("txt"), said);
        std::process::exit(!good as i32);
    }
    let dir = home();
    if tray::wake(&dir) {
        return;
    }
    #[cfg(windows)]
    quiet::make_up();
    #[cfg(not(feature = "demo"))]
    let host = Arc::new(sound::Computer);
    #[cfg(feature = "demo")]
    let host = Arc::new(zrstream_core::demo::Demo {
        name: "Studio PC".into(),
        kind: Default::default(),
        os: "Windows".into(),
    });
    let engine = Engine::start(&dir, host.clone())
        // Better a working app that forgets than one that does not start.
        .or_else(|_| Engine::start(&std::env::temp_dir().join("zrstream"), host))
        .expect("a network to listen on");
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        cx.text_system().add_fonts(FONTS.map(Cow::Borrowed).to_vec()).expect("bundled fonts");
        let e = engine.clone();
        hub::init(engine, cx);
        hub::follow(cx);
        float::install(cx);
        osd::install(cx);
        cx.on_app_quit(move |_| {
            e.shut();
            #[cfg(windows)]
            effects::end();
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        // Without an icon beside the clock nobody would find it again.
        let hidden = hidden && tray::THERE && hub::look(cx).tray;
        let options = WindowOptions {
            show: !hidden,
            focus: !hidden,
            window_bounds: Some(WindowBounds::centered(None, size(px(1240.), px(840.)), cx)),
            window_min_size: Some(size(px(400.), px(460.))),
            app_id: Some("zrstream".into()),
            ..TitleBar::window_options()
        };
        cx.open_window(options, move |window, cx| {
            window.set_window_title("zrStream");
            frost::smooth(window);
            frost::backdrop(window, theme::skin(cx).bg, true);
            let shell = cx.new(|cx| shell::Shell::new(window, cx));
            tray::install(window, cx, hidden, |_| {});
            keys::install(window, cx);
            // The shell paints the backdrop itself. A second one under it would block the glass.
            cx.new(|cx| gpui_kit::base::Root::new(shell, window, cx).bg(transparent_black()))
        })
        .detach_and_log_err(cx);
        if !hidden {
            cx.activate(true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::Assets;
    use gpui_kit::AssetSource as _;

    /// Every icon named in the sources must be embedded.
    #[test]
    fn icons_are_embedded() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = std::collections::BTreeSet::new();
        for f in std::fs::read_dir(src).unwrap().flatten() {
            let text = std::fs::read_to_string(f.path()).unwrap();
            for part in text.split("IconName::").skip(1) {
                let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                // CircleCheck -> circle-check, Volume2 -> volume-2
                let mut file = String::new();
                for (i, c) in name.chars().enumerate() {
                    if i > 0 && (c.is_ascii_uppercase() || c.is_ascii_digit()) {
                        file.push('-');
                    }
                    file.push(c.to_ascii_lowercase());
                }
                if !name.is_empty() && Assets.load(&format!("icons/{file}.svg")).unwrap().is_none() {
                    missing.insert(name);
                }
            }
        }
        assert!(missing.is_empty(), "add to icon_assets!: {missing:?}");
    }
}
