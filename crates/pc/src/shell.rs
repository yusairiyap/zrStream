//! The window: devices at the left, the stage, and a page below or instead of it.

use crate::float::{self, PARTS, TINTS};
use crate::hub::{
    self, BYS, By, Hub, MODES, Mode, Mood, VISUALS, Visual, config, edit, edit_look, hub, kind_icon, level,
    look, own_icon, send, their,
};
use crate::keys;
use crate::knobs::{Knobs, retune, tuned};
use crate::osd::{self, SHAPES};
use crate::stage::{Stage, road};
use crate::theme::{ACCENTS, BASES, UI_FONT};
use crate::ui::*;
use gpui_kit::component::TitleBar;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::progress::Progress;
use std::cell::Cell;
use std::time::Instant;
use zrstream_core::blue::{Paired, Radio};
use zrstream_core::dsp::BANDS;
use zrstream_core::engine::{Ask, Command, Found, LaneView, LinkView, TestResult};
use zrstream_core::find::Road;
use zrstream_core::host::Device;
use zrstream_core::model::{CUSTOM, Codec, Level, PRESETS, Tuning};
use zrstream_core::wire::MediaKey;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Page {
    Home,
    Sound,
    Quality,
    Test,
    Settings,
}

const PAGES: [(Page, &str, IconName); 5] = [
    (Page::Home, "Home", IconName::House),
    (Page::Sound, "Sound", IconName::AudioLines),
    (Page::Quality, "Quality", IconName::SlidersHorizontal),
    (Page::Test, "Test", IconName::Activity),
    (Page::Settings, "Settings", IconName::Settings),
];

/// How things are arranged in a window of this size. All in rems, so larger letters count too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// How wide a page is.
    pub page: f32,
    pub columns: usize,
    /// Like a phone: the pages are chosen at the bottom.
    pub narrow: bool,
    /// The devices have a pane of their own beside the page.
    pub aside: bool,
}

/// How wide that pane is, and the gap beside it.
const PANE: f32 = 17.;
const GAP: f32 = 0.75;

impl Room {
    /// `home` is the page that shows devices, `pane` whether they are to be seen there.
    pub fn of(wide: f32, home: bool, pane: bool) -> Self {
        let narrow = wide < 46.;
        let aside = home && pane && wide >= 64.;
        let mut room = Self { page: 0., columns: 1, narrow, aside };
        room.columns = if room.left(wide, aside as u8 as f32) > 67. { 2 } else { 1 };
        room.fit(wide, aside as u8 as f32)
    }

    fn left(&self, wide: f32, pane: f32) -> f32 {
        wide - 1.5 - if self.narrow { 0. } else { 4.75 + GAP } - (PANE + GAP) * pane
    }

    /// As wide as it is while `pane`, 0 to 1, of the devices are out.
    fn fit(mut self, wide: f32, pane: f32) -> Self {
        self.page = self.left(wide, pane).min(if self.columns == 2 { 124. } else { 66. });
        self
    }
}

pub struct Shell {
    me: WeakEntity<Self>,
    pub room: Room,
    hub: Entity<Hub>,
    pub page: Page,
    pub stage: Entity<Stage>,
    knobs: Entity<Knobs>,
    here: Entity<SliderState>,
    there: Entity<SliderState>,
    scale: Entity<SliderState>,
    float_size: Entity<SliderState>,
    float_back: Entity<SliderState>,
    osd_size: Entity<SliderState>,
    osd_back: Entity<SliderState>,
    osd_stays: Entity<SliderState>,
    address: Entity<InputState>,
    name: Entity<InputState>,
    preset_name: Entity<InputState>,
    /// The preset that gets another name now.
    pub renaming: Option<String>,
    pub qr: Option<(String, qrcode::QrCode)>,
    /// Which of the lines among the devices shows more.
    unfolded: Option<&'static str>,
    /// While something is connected, the ways to connect are behind one line. Whether that is open,
    /// how far it is, and how tall they are.
    more: bool,
    connect: Going,
    pub tall: Rc<Cell<f32>>,
    /// How far the welcome is.
    pub step: usize,
    noticed: u32,
    seconds: u32,
    /// How far the pane of the devices is out, and in which window.
    pane: (Going, Size<Pixels>),
    /// The page as it was opened, and when: then its cards come in one after another.
    turned: (Page, u32, Instant),
    /// Has the keyboard while a new shortcut is pressed.
    press: FocusHandle,
    _subs: Vec<Subscription>,
}

pub fn preset_icon(id: &str) -> IconName {
    match id {
        "auto" => IconName::WandSparkles,
        "game" => IconName::Gamepad2,
        "movie" => IconName::Clapperboard,
        "hifi" => IconName::Music,
        "voice" => IconName::Mic,
        "solid" => IconName::ShieldCheck,
        "saver" => IconName::BatteryCharging,
        _ => IconName::UserPen,
    }
}

/// Of what may stand among the numbers.
fn part_icon(id: &str) -> IconName {
    match id {
        "preset" => IconName::SlidersHorizontal,
        "glitches" => IconName::HeartCrack,
        "held" => IconName::Hourglass,
        "jitter" => IconName::Activity,
        "lost" => IconName::CloudOff,
        "rate" => IconName::ArrowDownUp,
        "graph" => IconName::ChartLine,
        "battery" => IconName::BatteryMedium,
        _ => IconName::Smartphone,
    }
}

/// Presets on offer: built in and own ones, as id, name, a line about it, and its tuning.
fn presets(cx: &App) -> Vec<(String, String, String, Tuning)> {
    let own =
        config(cx).own.iter().map(|o| (o.id.clone(), o.name.clone(), "Made by you".to_owned(), o.tuning));
    PRESETS.iter().map(|p| (p.id.into(), p.name.into(), p.line.into(), p.tuning)).chain(own).collect()
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = hub(cx);
        let slider = |min: f32, max: f32, step: f32, v: f32, cx: &mut Context<Self>| {
            cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(v))
        };
        let here = slider(0., 150., 1., 100., cx);
        let there = slider(0., 100., 1., 100., cx);
        let scale = slider(80., 160., 5., look(cx).scale * 100., cx);
        let float = look(cx).float.clone();
        let float_size = slider(float::SMALLEST * 100., 250., 5., float.size * 100., cx);
        let float_back = slider(0., 100., 5., float.back * 100., cx);
        let panel = look(cx).osd.clone();
        let osd_size = slider(50., 250., 5., panel.size * 100., cx);
        let osd_back = slider(0., 100., 5., panel.back * 100., cx);
        let osd_stays = slider(50., 500., 25., panel.stays * 100., cx);
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("192.168.1.20"));
        let device = hub.read(cx).engine.my_name();
        let own = config(cx).name.clone();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(device).default_value(own));
        let preset_name = cx.new(|cx| InputState::new(window, cx).placeholder("Name of this preset"));
        let volume = |e: &Entity<SliderState>, mine: bool, cx: &mut Context<Self>| {
            cx.subscribe(e, move |this, _, e: &SliderEvent, cx| {
                let SliderEvent::Change(v) = e else { return };
                let v = v.start() / 100.;
                if let Some(peer) = this.hub.read(cx).link().map(|l| l.peer.clone()) {
                    let c = if mine { Command::Volume { peer, v } } else { Command::TheirVolume { peer, v } };
                    send(cx, c);
                }
            })
        };
        let shown = |e: &Entity<SliderState>, set: fn(&mut hub::Look, f32), cx: &mut Context<Self>| {
            cx.subscribe(e, move |_, _, e: &SliderEvent, cx| {
                if let SliderEvent::Change(v) = e {
                    let v = v.start() / 100.;
                    cx.defer(move |cx| edit_look(cx, |l| set(l, v)));
                }
            })
        };
        let press = cx.focus_handle();
        let _subs = vec![
            // Clicked elsewhere instead.
            cx.on_blur(&press, window, |_, _, cx| press_keys(None, cx)),
            volume(&here, true, cx),
            volume(&there, false, cx),
            shown(&float_size, |l, v| l.float.size = v, cx),
            shown(&float_back, |l, v| l.float.back = v, cx),
            shown(&osd_size, |l, v| l.osd.size = v, cx),
            shown(&osd_back, |l, v| l.osd.back = v, cx),
            shown(&osd_stays, |l, v| l.osd.stays = v, cx),
            cx.observe_window_activation(window, |this, window, cx| this.arrange(window, cx)),
            cx.subscribe(&scale, |_, _, e: &SliderEvent, cx| {
                // While dragging, the slider would move away under the pointer.
                if let SliderEvent::Release(v) = e {
                    let v = v.start() / 100.;
                    cx.defer(move |cx| edit_look(cx, |l| l.scale = v));
                }
            }),
            cx.subscribe(&address, |this, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.open_address(cx);
                }
            }),
            cx.subscribe(&name, |_, e, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    let v = e.read(cx).value().to_string();
                    cx.defer(move |cx| edit(cx, |c| c.name = v));
                }
            }),
            cx.subscribe(&preset_name, |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.renamed(cx);
                }
            }),
            cx.observe_in(&hub, window, |this, _, window, cx| this.follow(window, cx)),
        ];
        let show = !look(cx).seen_welcome;
        Self {
            me: cx.weak_entity(),
            room: Room::of(77.5, true, true),
            page: Page::Home,
            stage: cx.new(|cx| {
                let mut s = Stage::new(cx);
                s.show = show;
                s
            }),
            knobs: cx.new(|cx| Knobs::new(window, cx)),
            here,
            there,
            scale,
            float_size,
            float_back,
            osd_size,
            osd_back,
            osd_stays,
            address,
            name,
            preset_name,
            renaming: None,
            qr: None,
            unfolded: None,
            more: false,
            connect: Going::at(1.),
            tall: Rc::default(),
            step: 0,
            noticed: 0,
            seconds: 10,
            pane: (Going::at(look(cx).pane as u8 as f32), Size::default()),
            turned: (Page::Home, 0, Instant::now()),
            press,
            hub,
            _subs,
        }
    }

    /// Something changed: move what is on screen along.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let h = self.hub.read(cx);
        let volumes = h.link().map(|l| (l.volume * 100., l.their_volume.unwrap_or(1.) * 100.));
        let link = h.snap.me.link.clone();
        let new: Vec<_> = h.snap.notices.iter().filter(|n| n.id > self.noticed).cloned().collect();
        if let Some((a, b)) = volumes {
            for (s, v) in [(&self.here, a), (&self.there, b)] {
                if (s.read(cx).value().start() - v).abs() > 1. {
                    s.update(cx, |s, cx| s.set_value(v, window, cx));
                }
            }
        }
        if self.qr.as_ref().is_none_or(|q| q.0 != link) {
            self.qr = qrcode::QrCode::with_error_correction_level(&link, qrcode::EcLevel::L)
                .ok()
                .map(|q| (link, q));
        }
        self.move_on(cx);
        for n in new {
            self.noticed = n.id;
            use gpui_kit::component::notification::Notification;
            let m = if n.bad { Notification::error(n.text) } else { Notification::info(n.text) };
            window.push_notification(m, cx);
            send(cx, Command::Seen { notice: n.id });
        }
        cx.notify();
    }

    /// The floating numbers can be seen while their settings are.
    fn arrange(&self, window: &Window, cx: &mut Context<Self>) {
        let on = self.page == Page::Settings && window.is_window_active();
        self.hub.update(cx, |h, cx| {
            if h.arranging != on {
                h.arranging = on;
                cx.notify();
            }
        });
    }

    fn open_address(&mut self, cx: &mut Context<Self>) {
        let at = self.address.read(cx).value().trim().to_owned();
        if !at.is_empty() {
            let way = look(cx).mode.way();
            send(cx, Command::Open { at, way });
        }
    }

    fn title_bar(&self, cx: &App) -> impl IntoElement {
        let k = skin(cx);
        let fits = self.room.page > 40.;
        // Room around the levels: neither at the buttons of the window nor at what is below.
        TitleBar::new().bg(transparent_black()).border_b_0().h(rems(3.5)).child(
            h_flex()
                .flex_1()
                .justify_between()
                .pr_5()
                .child(
                    h_flex()
                        .gap_2()
                        .pl_2()
                        .child(logo(1.5, cx))
                        .when(self.room.page > 27., |d| {
                            d.child(div().font_weight(FontWeight::BOLD).child("zrStream"))
                        })
                        .when(look(cx).seen_welcome && self.page == Page::Home, |d| {
                            let out = look(cx).pane;
                            let button = match out {
                                true => tool("pane-hide", IconName::PanelLeftClose, "Hide the devices", cx),
                                false => tool("pane-show", IconName::PanelLeftOpen, "Show the devices", cx),
                            };
                            let button = button
                                .occlude()
                                .on_click(move |_, _, cx| edit_look(cx, |l| l.pane = !out))
                                .test_support();
                            d.child(reveal("pane-in", div().child(button), cx))
                        }),
                )
                .when(look(cx).seen_welcome, |d| {
                    d.child(
                        div()
                            .id("level")
                            // Windows takes a click on the title bar for moving the window, unless
                            // something covers the bar there.
                            .occlude()
                            .child(segmented(
                                "levels",
                                [
                                    (Level::Basic, fits.then_some(IconName::Leaf), "Basic".into()),
                                    (Level::More, fits.then_some(IconName::SlidersHorizontal), "More".into()),
                                    (Level::Power, fits.then_some(IconName::Zap), "Power".into()),
                                ],
                                level(cx),
                                cx,
                                |v, _, cx| edit(cx, |c| c.level = v),
                            ))
                            .tip("How much of zrStream you see"),
                    )
                })
                .text_color(k.text),
        )
    }

    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let k = skin(cx);
        let narrow = self.room.narrow;
        let all = if narrow {
            h_flex().w_full().max_w(rems(30.)).mx_auto().pt_1()
        } else {
            v_flex().w(rems(4.75)).pt_2()
        };
        let spots = Spots::default();
        let now = PAGES.iter().position(|p| p.0 == self.page);
        let mark = spots.mark("rail", now, k.accent.opacity(0.22), cx);
        all.flex_none().items_center().gap_1().child(mark).children(PAGES.into_iter().enumerate().map(
            |(at, (p, name, i))| {
                let on = self.page == p;
                let face = div().px_4().py(px(5.)).child(spots.at(at)).child(icon(i).size(rems(1.15)));
                v_flex()
                    .id(name)
                    .map(|d| if narrow { d.flex_1().min_w_0() } else { d.w_full() })
                    .items_center()
                    .gap_1()
                    .py_1p5()
                    .cursor_pointer()
                    .text_color(if on { k.text } else { k.muted })
                    .hover(|d| d.text_color(k.text))
                    .child(turn(("face", at), on, face, cx, move |d, t| {
                        // Off it has the colour of its name, also under the pointer.
                        if t > 0. { d.text_color(mix(k.muted, k.accent, t)) } else { d }
                    }))
                    .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(name))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.page = p;
                        this.arrange(window, cx);
                        if p != Page::Home {
                            hub::look_for_devices(cx);
                        }
                        cx.notify();
                    }))
                    .test_support()
            },
        ))
    }

    // ---- Devices

    fn device(&self, d: &Found, cx: &App) -> impl IntoElement + use<> {
        let k = skin(cx);
        let id = d.id.clone();
        let picked = self.hub.read(cx).link().is_some_and(|l| l.peer == d.id);
        let calling = self.hub.read(cx).snap.calling.as_ref().is_some_and(|c| c.id.as_ref() == Some(&d.id));
        let on = d.linked;
        let place = d.roads.first().map(|r| road(r.0));
        let state = match (on, calling, d.online) {
            (true, ..) => "Connected".into(),
            (_, true, _) => "Connecting…".into(),
            (_, _, true) => place.as_ref().map_or("Ready".to_owned(), |p| p.1.to_owned()),
            _ => "Not here now".into(),
        };
        let more = level(cx) >= Level::More && d.friend;
        let auto = d.auto;
        let (forget, star) = (id.clone(), id.clone());
        let hang_up = |peer: String| {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                send(cx, Command::Disconnect { peer: peer.clone() });
            }
        };
        h_flex()
            .id(SharedString::from(format!("device-{id}")))
            .w_full()
            .p_2p5()
            .gap_3()
            .rounded(px(16.))
            .cursor_pointer()
            .bg(if picked && on { k.accent.opacity(0.16) } else { k.surface })
            .hover(|s| s.bg(if picked && on { k.accent.opacity(0.22) } else { k.raised }))
            .opacity(if d.online || on { 1. } else { 0.6 })
            .child(
                div()
                    .id("face")
                    .flex()
                    .flex_none()
                    .size(rems(2.4))
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(if on { k.accent } else { k.raised })
                    .text_color(if on { k.on_accent } else { k.text })
                    .child(icon(kind_icon(d.kind, d.laptop)).size(rems(1.15)))
                    .when(on, |f| f.hover(|f| f.opacity(0.8)).tip("Disconnect").on_click(hang_up(id.clone())))
                    .test_support(),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).truncate().child(d.name.clone()))
                    .child(div().text_xs().text_color(if on { k.accent } else { k.muted }).child(state)),
            )
            .when(on, |s| {
                let leave = tool("leave", IconName::Unplug, "Disconnect", cx);
                s.child(leave.on_click(hang_up(id.clone())).test_support())
            })
            .when(more, |s| {
                s.child(
                    tool(
                        "auto",
                        if auto { IconName::Zap } else { IconName::ZapOff },
                        if auto {
                            "Connects by itself. Click to stop that"
                        } else {
                            "Connect by itself when it is here"
                        },
                        cx,
                    )
                    .when(auto, |d| d.text_color(k.accent))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        edit(cx, |c| {
                            if let Some(f) = c.friend_mut(&star) {
                                f.auto = !auto;
                            }
                        });
                    }),
                )
                .when(!on, |s| {
                    s.child(tool("forget", IconName::Trash, "Forget this device", cx).on_click(
                        move |_, _, cx| {
                            cx.stop_propagation();
                            send(cx, Command::Forget { id: forget.clone() });
                        },
                    ))
                })
            })
            .on_click(move |_, _, cx| {
                if on {
                    let id = id.clone();
                    hub(cx).update(cx, |h, cx| {
                        h.picked = Some(id);
                        cx.notify();
                    });
                } else {
                    hub::connect(id.clone(), cx);
                }
            })
    }

    /// What to do for sound over Bluetooth, and the devices this one is paired with.
    fn over_bluetooth(&self, cx: &App) -> Div {
        const WINDOWS: &str = "ms-settings:bluetooth";
        let k = skin(cx);
        let snap = &self.hub.read(cx).snap;
        let blue = &snap.blue;
        let card = v_flex().w_full().p_3().gap_3().rounded(px(16.)).bg(k.surface);
        if blue.radio != Radio::On {
            return card
                .child(step(
                    1,
                    "Turn Bluetooth on in Windows' settings. If it is not there, this PC has none.",
                    cx,
                ))
                .child(
                    Button::new("bluetooth-on")
                        .primary()
                        .small()
                        .icon(icon(IconName::Bluetooth))
                        .label("Open Windows' settings")
                        .on_click(|_, _, cx| cx.open_url(WINDOWS)),
                );
        }
        let row = |p: &Paired| {
            let addr = p.addr.clone();
            let here = snap.links.iter().any(|l| l.road == Road::Bluetooth && l.addr == addr);
            h_flex()
                .id(SharedString::from(format!("paired-{addr}")))
                .p_2()
                .gap_3()
                .rounded(px(12.))
                .bg(k.raised)
                .cursor_pointer()
                .hover(|d| d.bg(k.accent.opacity(0.22)))
                .child(icon(kind_icon(p.kind, p.laptop)).size(rems(1.1)))
                .child(div().flex_1().min_w_0().text_sm().truncate().child(p.name.clone()))
                .when(here, |d| d.child(icon(IconName::Check).size(rems(1.)).text_color(k.accent)))
                .on_click(move |_, _, cx| {
                    if !here {
                        hub::bluetooth(addr.clone(), cx);
                    }
                })
                .test_support()
        };
        let pair = |label: &'static str| {
            Button::new("pair")
                .small()
                .icon(icon(IconName::Plus))
                .label(label)
                .on_click(|_, _, cx| cx.open_url(WINDOWS))
        };
        let open = "Open zrStream on the phone and tap Bluetooth there.";
        if blue.paired.is_empty() {
            return card
                .child(step(1, "Pair the phone with this PC. Once is enough.", cx))
                .child(pair("Pair in Windows' settings").primary())
                .child(step(2, open, cx))
                .child(step(3, "Then pick it here.", cx));
        }
        card.child(step(1, open, cx))
            .child(step(2, "Pick it here:", cx))
            .child(v_flex().gap_1().children(blue.paired.iter().map(row)))
            .child(pair("Pair another one"))
    }

    fn over_cable(&self, cx: &App) -> Div {
        let k = skin(cx);
        let said = match &self.hub.read(cx).cable {
            Some(Ok(())) => Some(their("Looking for the phone…", cx)),
            Some(Err(e)) => Some(e.clone().into()),
            None => None,
        };
        v_flex()
            .w_full()
            .p_3()
            .gap_3()
            .rounded(px(16.))
            .bg(k.surface)
            .child(step(1, "Plug the phone into this PC and open zrStream there.", cx))
            .child(step(2, "Turn on USB debugging on it, in Android's developer options.", cx))
            .child(
                Button::new("cable")
                    .primary()
                    .small()
                    .icon(icon(IconName::Usb))
                    .label("Connect")
                    .on_click(|_, _, cx| hub::use_cable(cx)),
            )
            .children(said.map(|s| div().text_xs().text_color(k.accent).child(s)))
            .child(div().text_xs().text_color(k.muted).child(their(
                "No developer options? Turn on USB tethering on the phone instead. It then shows up here by itself.",
                cx,
            )))
    }

    fn over_network(&self, cx: &App) -> Div {
        let k = skin(cx);
        v_flex()
            .w_full()
            .p_3()
            .gap_3()
            .rounded(px(16.))
            .bg(k.surface)
            .child(step(1, "Open zrStream on the phone, on the same Wi-Fi or with its hotspot on.", cx))
            .child(step(2, "Pick it here when it shows up, or scan this with its camera.", cx))
            .children(self.qr.as_ref().map(|(_, q)| h_flex().justify_center().child(qr_code(q))))
    }

    /// One line that shows more when it is clicked. Only one of them is open.
    fn fold(&self, id: &'static str, i: IconName, name: String, rest: Div, cx: &mut Context<Self>) -> Div {
        let k = skin(cx);
        let open = self.unfolded == Some(id);
        let head = h_flex()
            .id(id)
            .p_3()
            .gap_3()
            .cursor_pointer()
            .text_color(k.muted)
            .hover(|d| d.text_color(k.text))
            .child(icon(i).size(rems(1.)))
            .child(div().flex_1().min_w_0().text_sm().truncate().child(name))
            .child(icon(if open { IconName::ChevronUp } else { IconName::ChevronDown }).size(rems(1.)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.unfolded = (!open).then_some(id);
                cx.notify();
            }))
            .test_support();
        let card = v_flex().w_full().rounded(px(16.)).bg(k.surface).child(head);
        card.when(open, |d| d.child(reveal(SharedString::from(format!("in-{id}")), rest, cx)))
    }

    fn by_address(&self, cx: &mut Context<Self>) -> Div {
        let k = skin(cx);
        let snap = &self.hub.read(cx).snap;
        let port = snap.me.port;
        let nets = snap.nets.iter().take(4).map(|n| {
            let (i, name) = road(n.road);
            h_flex()
                .gap_2()
                .text_xs()
                .text_color(k.muted)
                .child(icon(i).size(rems(0.85)))
                .child(format!("{name}: {}:{port}", n.ip))
        });
        let here =
            v_flex().gap_1().child(div().text_xs().text_color(k.muted).child("This PC is at")).children(nets);
        v_flex()
            .px_3()
            .pb_3()
            .gap_2()
            .child(
                h_flex().gap_2().child(Input::new(&self.address).small()).child(
                    Button::new("open")
                        .primary()
                        .small()
                        .icon(icon(IconName::ArrowRight))
                        .label("Go")
                        .on_click(cx.listener(|this, _, _, cx| this.open_address(cx))),
                ),
            )
            .when(level(cx) != Level::Basic, |d| d.child(here))
    }

    /// Which way to connect: one of them at a time, so that there are only its steps to read.
    fn ways(&self, by: By, cx: &App) -> Div {
        let k = skin(cx);
        let all: Vec<By> = self.ways_here(cx);
        let spots = Spots::default();
        let now = all.iter().position(|b| *b == by);
        let tiles = all.into_iter().enumerate().map(|(at, b)| {
            let on = b == by;
            let (id, i, name) = b.face();
            let el = v_flex()
                .id(id)
                .flex_1()
                .min_w_0()
                .py_2()
                .gap_1()
                .items_center()
                .rounded(px(13.))
                .cursor_pointer()
                .when(!on, |d| d.hover(|d| d.text_color(k.text)))
                .child(spots.at(at))
                .child(icon(i).size(rems(1.15)))
                .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(name))
                .on_click(move |_, _, cx| edit_look(cx, |l| l.by = b))
                .test_support();
            turn(("way", at), on, el, cx, move |d, t| d.text_color(mix(k.muted, k.on_accent, t)))
        });
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .p(px(3.))
                    .gap(px(2.))
                    .rounded(px(16.))
                    .bg(k.surface)
                    .child(spots.mark("ways", now, k.accent, cx).round(px(13.)))
                    .children(tiles),
            )
            .child(div().px_2().text_xs().text_color(k.muted).child(by.line()))
    }

    /// Where the system has no Bluetooth that we know of, it is not offered.
    fn ways_here(&self, cx: &App) -> Vec<By> {
        let none = self.hub.read(cx).snap.blue.radio == Radio::None;
        BYS.into_iter().filter(|b| *b != By::Bluetooth || !none).collect()
    }

    /// In their pane, or in a narrow window among the rest.
    fn devices(&self, aside: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let k = skin(cx);
        let h = self.hub.read(cx);
        let calling = h.snap.calling.as_ref().and_then(|c| c.id.clone());
        let list: Vec<_> = h.snap.devices.clone();
        let by = Some(look(cx).by).filter(|b| self.ways_here(cx).contains(b)).unwrap_or(By::Wifi);
        // What is connected stays in sight, whichever way is open.
        let (now, rest): (Vec<_>, Vec<_>) =
            list.into_iter().partition(|d| d.linked || calling.as_ref() == Some(&d.id));
        let (here, away): (Vec<_>, Vec<_>) = rest.into_iter().partition(|d| d.online);
        let usb = |d: &Found| d.roads.iter().any(|r| matches!(r.0, Road::Usb | Road::Adb));
        let here: Vec<_> = match by {
            By::Wifi => here,
            By::Cable => here.into_iter().filter(usb).collect(),
            By::Bluetooth => vec![],
        };
        let linked = now.iter().any(|d| d.linked);
        let none = by == By::Wifi && here.is_empty() && (linked || now.is_empty());
        let show = |d: &Found, cx: &App| {
            let key = |what: &str| SharedString::from(format!("{what}-{}", d.id));
            glide(key("place"), reveal(key("new"), div().w_full().child(self.device(d, cx)), cx), cx)
        };
        let now: Vec<_> = now.iter().map(|d| show(d, cx)).collect();
        let here: Vec<_> = here.iter().map(|d| show(d, cx)).collect();
        let steps = match by {
            By::Wifi => self.over_network(cx),
            By::Bluetooth => self.over_bluetooth(cx),
            By::Cable => self.over_cable(cx),
        };
        let mut more = vec![];
        if by == By::Wifi {
            if !away.is_empty() {
                let name = format!("Not here now ({})", away.len());
                let all = away.iter().map(|d| div().w_full().child(self.device(d, cx)));
                let all = v_flex().px_1().pb_1().children(all);
                more.push(self.fold("away", IconName::Clock, name, all, cx));
            }
            let address = self.by_address(cx);
            more.push(self.fold("address", IconName::Link, "By address".into(), address, cx));
        }
        let (open, moving) = self.connect.now();
        let all = (open > 0.).then(|| {
            let tall = self.tall.clone();
            let note = canvas(move |b, _, _| tall.set(b.size.height.into()), |_, _, _, _| ());
            let all = v_flex()
                .w_full()
                .flex_none()
                .gap_2()
                .child(note.absolute().inset_0())
                .child(self.ways(by, cx))
                .children(here)
                .when(none, |d| {
                    d.child(
                        h_flex()
                            .px_3()
                            .py_2()
                            .gap_3()
                            .text_xs()
                            .text_color(k.muted)
                            .child(icon(IconName::Radar).size(rems(1.1)).text_color(k.accent))
                            .child(div().flex_1().min_w_0().child("Looking for devices…")),
                    )
                })
                .child(reveal(("steps", by as usize), steps, cx))
                .children(more);
            // As much of it as there is room for by now.
            div()
                .w_full()
                .flex_none()
                .child(all)
                .when(moving, |d| d.h(px(self.tall.get() * open)).overflow_hidden().opacity(open))
        });
        let head = h_flex()
            .id("connect-more")
            .p_3()
            .gap_3()
            .rounded(px(16.))
            .bg(k.surface)
            .cursor_pointer()
            .text_color(k.muted)
            .hover(|d| d.text_color(k.text))
            .child(icon(IconName::Plus).size(rems(1.)))
            .child(div().flex_1().min_w_0().text_sm().truncate().child("Connect more"))
            .child(icon(if self.more { IconName::ChevronUp } else { IconName::ChevronDown }).size(rems(1.)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.more = !this.more;
                cx.notify();
            }))
            .test_support();
        v_flex()
            .id("devices")
            .gap_2()
            .map(|d| {
                if aside {
                    d.w(rems(PANE)).flex_none().h_full().pr_1().overflow_y_scroll()
                } else {
                    d.w_full()
                }
            })
            .children(now)
            .when(linked, |d| d.child(reveal("connect-in", div().w_full().child(head), cx)))
            .children(all)
    }

    // ---- Home

    fn modes(&self, cx: &App) -> impl IntoElement + use<> {
        let k = skin(cx);
        let link = self.hub.read(cx).link();
        let now = link.map_or(Some(look(cx).mode), Mode::of);
        let shown = MODES.into_iter().filter(|m| *m != Mode::Talk || level(cx) == Level::Power);
        let spots = Spots::default();
        let at = shown.clone().position(|m| now == Some(m));
        // As many beside each other as leave room for the words.
        h_flex()
            .w_full()
            .gap_2()
            .flex_wrap()
            .items_stretch()
            .child(spots.mark("modes", at, k.accent, cx).back(k.surface).round(px(18.)))
            .children(shown.enumerate().map(|(i, m)| {
                let on = now == Some(m);
                let tile = v_flex()
                    .id(m.name())
                    .flex_1()
                    .min_w(rems(7.8))
                    .p_3()
                    .gap_1()
                    .rounded(px(18.))
                    .cursor_pointer()
                    .when(!on, |d| d.hover(|d| d.bg(k.raised)))
                    .child(spots.at(i))
                    .child(icon(m.icon()).size(rems(1.3)))
                    .child(div().pt_1().text_sm().font_weight(FontWeight::SEMIBOLD).child(m.name()))
                    .child(div().text_xs().opacity(0.75).child(their(m.line(), cx)))
                    .on_click(move |_, _, cx| hub::choose(m, cx))
                    .test_support();
                turn(("mode", i), on, tile, cx, move |d, t| d.text_color(mix(k.text, k.on_accent, t)))
            }))
            .child(
                v_flex()
                    .id("video")
                    .flex_1()
                    .min_w(rems(7.8))
                    .p_3()
                    .gap_1()
                    .rounded(px(18.))
                    .border_1()
                    .border_dashed()
                    .border_color(k.border)
                    .text_color(k.muted.opacity(0.7))
                    .child(icon(IconName::Video).size(rems(1.3)))
                    .child(div().pt_1().text_sm().font_weight(FontWeight::SEMIBOLD).child("Video"))
                    .child(div().text_xs().child("On the roadmap"))
                    .tip("Not there yet. Sound comes first"),
            )
    }

    /// Whether the presets on Home are those for microphones.
    fn presets(&self, voice: bool, cx: &App) -> impl IntoElement + use<> {
        let k = skin(cx);
        let now = tuned(config(cx), voice).clone();
        let all = presets(cx);
        let spots = Spots::default();
        let at = all.iter().position(|p| p.0 == now);
        let mark = spots.mark("presets", at, k.accent.opacity(0.16), cx).edge(k.accent).back(k.surface);
        h_flex().w_full().gap_2().flex_wrap().child(mark).children(all.into_iter().enumerate().map(
            |(i, (id, name, line, t))| {
                let on = id == now;
                let bits = t.network_kbps();
                let tip = format!(
                    "{line}. {} to {} ms held back, {}",
                    t.buffer_ms,
                    if t.auto_buffer { t.max_ms } else { t.buffer_ms },
                    if bits >= 1000 {
                        format!("{:.1} Mbit/s", bits as f32 / 1000.)
                    } else {
                        format!("{bits} kbit/s")
                    }
                );
                let own = id.starts_with(CUSTOM);
                let (key, me) = (id.clone(), self.me.clone());
                let chip = h_flex()
                    .id(SharedString::from(format!("preset-{id}")))
                    .flex_none()
                    .gap_2()
                    .px(px(14.))
                    .py(px(10.))
                    .rounded_full()
                    .cursor_pointer()
                    .text_sm()
                    .when(!on, |d| d.hover(|d| d.bg(k.raised)))
                    .child(spots.at(i))
                    .child(turn(
                        ("face", i),
                        on,
                        div().child(icon(preset_icon(&id)).size(rems(1.))),
                        cx,
                        move |d, t| d.text_color(mix(k.muted, k.accent, t)),
                    ))
                    .child(div().font_weight(FontWeight::MEDIUM).child(name))
                    .on_click(move |_, _, cx| {
                        let id = id.clone();
                        edit(cx, |c| if voice { c.voice = id } else { c.music = id })
                    });
                if !own {
                    return chip.tip(tip).test_support().into_any_element();
                }
                // No hint on these: it would cover the menu.
                let menu = chip.test_support().context_menu(move |m, _, _| {
                    let (me, id, gone) = (me.clone(), key.clone(), key.clone());
                    m.item(PopupMenuItem::new("Rename").icon(icon(IconName::UserPen)).on_click(
                        move |_, window, cx| {
                            let _ = me.update(cx, |s, cx| s.rename(&id, window, cx));
                        },
                    ))
                    .item(
                        PopupMenuItem::new("Remove")
                            .icon(icon(IconName::Trash))
                            .on_click(move |_, _, cx| edit(cx, |c| c.remove_own(&gone))),
                    )
                });
                div().flex_none().child(menu).into_any_element()
            },
        ))
    }

    fn controls(&self, l: &LinkView, cx: &App) -> impl IntoElement + use<> {
        let k = skin(cx);
        let paused = l.paused;
        let key = |id: &'static str, i: IconName, key: MediaKey, tip: &'static str| {
            let peer = l.peer.clone();
            tool(id, i, tip, cx).on_click(move |_, _, cx| send(cx, Command::Key { peer: peer.clone(), key }))
        };
        let (pause, stop, record) = (l.peer.clone(), l.peer.clone(), l.peer.clone());
        let recording = l.recording;
        // Which microphone, if one is on its way.
        let mic = |lane: &Option<LaneView>| lane.as_ref().is_some_and(|l| l.lane.source.has_mic());
        let mic = mic(&l.give) || mic(&l.take);
        let muted = config(cx).mic.muted;
        let lit = |d: Stateful<Div>, on: bool| d.when(on, |d| d.bg(k.bad.opacity(0.18)).text_color(k.bad));
        let hears = l.take.is_some();
        let volume = |s: &Entity<SliderState>, i: IconName, name: &'static str, v: f32| {
            h_flex()
                .flex_1()
                .min_w(rems(13.5))
                .gap_3()
                .child(icon(i).size(rems(1.1)).text_color(k.muted))
                .child(
                    v_flex()
                        .flex_1()
                        .gap_1()
                        .child(
                            div().text_xs().text_color(k.muted).child(format!("{name} · {:.0} %", v * 100.)),
                        )
                        .child(Slider::new(s)),
                )
        };
        h_flex()
            .w_full()
            .p_3()
            .gap_4()
            .flex_wrap()
            .rounded(px(22.))
            .bg(k.surface)
            .child(
                Button::new("pause")
                    .primary()
                    .large()
                    .rounded(px(24.))
                    .icon(icon(if paused { IconName::Play } else { IconName::Pause }))
                    .label(if paused { "Go on" } else { "Pause" })
                    .on_click(move |_, _, cx| {
                        send(cx, Command::Pause { peer: pause.clone(), on: !paused });
                    }),
            )
            .when(hears && level(cx) >= Level::More, |d| {
                d.child(
                    h_flex()
                        .child(key(
                            "prev",
                            IconName::SkipBack,
                            MediaKey::Previous,
                            "The other device: previous",
                        ))
                        .child(key(
                            "toggle",
                            IconName::Play,
                            MediaKey::Toggle,
                            "The other device: play or pause",
                        ))
                        .child(key("next", IconName::SkipForward, MediaKey::Next, "The other device: next")),
                )
            })
            .when(mic, |d| {
                let (i, tip) = if muted {
                    (IconName::MicOff, "The microphone is muted. Let it be heard")
                } else {
                    (IconName::Mic, "Mute the microphone")
                };
                d.child(
                    lit(tool("mute-mic", i, tip, cx), muted)
                        .on_click(|_, _, cx| edit(cx, |c| c.mic.muted = !c.mic.muted))
                        .test_support(),
                )
            })
            .when(level(cx) >= Level::More || recording.is_some(), |d| {
                let tip = match recording {
                    Some(_) => "Stop, and save it in your music folder",
                    None => "Record to a file",
                };
                let button = tool("record", IconName::CircleDot, tip, cx);
                d.child(
                    lit(button, recording.is_some())
                        // As wide as the time that then stands beside it.
                        .when_some(recording, |d, n| {
                            d.w_auto()
                                .px_3()
                                .gap_1p5()
                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(clock(n)))
                        })
                        .on_click(move |_, _, cx| {
                            send(cx, Command::Record { peer: record.clone(), on: recording.is_none() });
                        })
                        .test_support(),
                )
            })
            // Before the sliders: what wraps then fills its row, rather than one button alone in it.
            .child(tool("stop", IconName::Unplug, "Disconnect", cx).on_click(move |_, _, cx| {
                send(cx, Command::Disconnect { peer: stop.clone() });
            }))
            .when(hears, |d| {
                let name = if l.give.is_some() { "Volume here" } else { "Volume" };
                d.child(volume(&self.here, IconName::Volume2, name, l.volume))
            })
            .when(l.give.is_some(), |d| {
                let v = l.their_volume.unwrap_or(1.);
                let name = if hears { "Volume there" } else { "Volume" };
                d.child(volume(&self.there, kind_icon(l.kind, l.laptop), name, v))
            })
            .when(l.recorded, |d| {
                let text = format!("{} records this", l.name);
                d.child(h_flex().w_full().child(chip(Some(IconName::CircleDot), text, k.bad)))
            })
    }

    /// The virtual cable that other apps take the phone's voice from.
    fn mic_help(&self, cx: &App) -> Option<AnyElement> {
        let link = self.hub.read(cx).link();
        let m = link.map_or(Some(look(cx).mode), Mode::of)?;
        if !m.has_mic() {
            return None;
        }
        let k = skin(cx);
        let h = self.hub.read(cx);
        let to = config(cx).mic_speaker.clone();
        let all = &h.devices.speakers;
        let cable = to.filter(|t| all.iter().any(|d| d.id == *t && d.cable));
        // The other place it could go to: the speakers, or a cable that is there but not used.
        let other = match &cable {
            Some(_) => all.iter().find(|d| d.default && !d.cable).or(all.iter().find(|d| !d.cable)),
            None => all.iter().find(|d| d.cable),
        };
        let other = other.map(|d| d.id.clone());
        let (i, c, text) = match (&cable, &other) {
            (Some(n), _) => (
                IconName::CircleCheck,
                k.good,
                format!(
                    "You do not hear it here: the phone's voice goes into {n}, for other apps. In Discord, \
                     Teams or OBS, choose its output as the microphone."
                ),
            ),
            (None, Some(_)) => {
                (IconName::Volume2, k.good, "The phone's voice plays on your speakers.".to_owned())
            }
            (None, None) => (
                IconName::Info,
                k.warn,
                "The phone's voice plays on your speakers. For other apps to use it as a microphone, \
                 install the free VB-CABLE."
                    .to_owned(),
            ),
        };
        let used = cable.is_some();
        let none = !used && other.is_none();
        let text = their(&text, cx);
        Some(
            h_flex()
                .w_full()
                .p_3()
                .gap_3()
                .rounded(px(16.))
                .bg(c.opacity(0.12))
                .child(icon(i).size(rems(1.2)).text_color(c))
                .child(div().flex_1().min_w_0().text_sm().child(text))
                .when_some(other, |d, to| {
                    d.child(
                        Button::new("instead")
                            .small()
                            .icon(icon(if used { IconName::Volume2 } else { IconName::Mic }))
                            .label(if used { "Hear it here instead" } else { "Use it as a microphone" })
                            .on_click(move |_, _, cx| edit(cx, |c| c.mic_speaker = Some(to.clone()))),
                    )
                })
                .when(none, |d| {
                    d.child(
                        Button::new("vb")
                            .small()
                            .icon(icon(IconName::Download))
                            .label("Get VB-CABLE")
                            .on_click(|_, _, cx| cx.open_url("https://vb-audio.com/Cable/")),
                    )
                    .child(
                        Button::new("again").small().ghost().icon(icon(IconName::RefreshCw)).on_click(
                            |_, _, cx| {
                                hub::look_for_devices(cx);
                                hub::choose(look(cx).mode, cx);
                            },
                        ),
                    )
                })
                .into_any_element(),
        )
    }

    /// The enhancements of Windows can be heard in what is sent. Changed only when that is wanted.
    fn crackle(&self, cx: &App) -> Option<AnyElement> {
        if !self.hub.read(cx).may_crackle() {
            return None;
        }
        let k = skin(cx);
        // Only then is it still here with that switch on.
        let by_hand = self.hub.read(cx).look.plain;
        let text = if by_hand {
            "Audio enhancements are on for this computer's speaker, and Windows does not let zrStream turn \
             them off. If you hear a soft crackle, set them to Off in Windows."
        } else {
            "Audio enhancements are on for this computer's speaker. They can add a soft crackle to what you \
             send. zrStream can turn them off while a device is connected."
        };
        let el = h_flex()
            .w_full()
            .p_3()
            .gap_3()
            .flex_wrap()
            .rounded(px(16.))
            .bg(k.warn.opacity(0.12))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(rems(13.))
                    .gap_3()
                    .child(icon(IconName::Info).size(rems(1.2)).flex_none().text_color(k.warn))
                    .child(div().flex_1().min_w_0().text_sm().child(text)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .when(!by_hand, |d| {
                        d.child(
                            Button::new("plain-now")
                                .small()
                                .primary()
                                .icon(icon(IconName::Sparkles))
                                .label("Turn them off")
                                .on_click(|_, _, cx| edit_look(cx, |l| l.plain = true)),
                        )
                    })
                    .when(by_hand, |d| {
                        d.child(
                            Button::new("enhancements")
                                .small()
                                .icon(icon(IconName::Settings))
                                .label("Open sound settings")
                                .on_click(|_, _, cx| cx.open_url(crate::effects::page())),
                        )
                    })
                    .child(
                        tool("crackle-known", IconName::X, "Do not say this again", cx)
                            .on_click(|_, _, cx| edit_look(cx, |l| l.crackle_known = true))
                            .test_support(),
                    ),
            );
        Some(el.into_any_element())
    }

    fn numbers(&self, l: &LinkView, cx: &App) -> impl IntoElement + use<> {
        let k = skin(cx);
        let lane = l.take.as_ref().filter(|t| t.report.playing).or(l.give.as_ref()).or(l.take.as_ref());
        let r = lane.map(|l| l.report).unwrap_or_default();
        let rate = lane.map_or(0., |l| l.kbps);
        let cell = |i: IconName, name: &'static str, v: String, tip: &'static str| {
            v_flex()
                .id(name)
                .flex_auto()
                .min_w(rems(5.))
                .whitespace_nowrap()
                .child(
                    h_flex().gap_1().text_xs().text_color(k.muted).child(icon(i).size(rems(0.8))).child(name),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).child(v))
                .tip(tip)
        };
        let power = level(cx) == Level::Power;
        let codec = lane.map(|l| {
            let t = l.lane.tuning;
            let (kbps, copies) = l.now.unwrap_or((t.kbps, t.copies));
            let name = match t.codec {
                Codec::Opus if copies > 0 => format!("Opus {kbps} x{}", copies + 1),
                Codec::Opus => format!("Opus {kbps}"),
                Codec::Pcm16 => "PCM 16".into(),
                Codec::Pcm24 => "PCM 24".into(),
            };
            format!("{name}, {} ms", t.frame_us() as f32 / 1000.)
        });
        h_flex()
            .w_full()
            .p_4()
            .gap_4()
            .flex_wrap()
            .rounded(px(20.))
            .bg(k.surface)
            .child(cell(
                part_icon("held"),
                "Held back",
                format!("{} ms", ms(r.held_ms)),
                "The buffer that hides the network",
            ))
            .child(cell(
                part_icon("jitter"),
                "Jitter",
                format!("{} ms", ms(r.jitter_ms)),
                "How uneven packets arrive",
            ))
            .child(cell(
                part_icon("lost"),
                "Lost",
                format!("{:.1} %", r.loss),
                "Before repair, in the last second",
            ))
            .child(cell(
                part_icon("glitches"),
                "Dropouts",
                r.glitches.to_string(),
                "Holes in the sound since connecting, or since the preset was changed",
            ))
            .child(cell(
                part_icon("rate"),
                "Traffic",
                format!("{rate:.0} kbit/s"),
                "With headers and encryption",
            ))
            .when(power, |d| {
                d.child(cell(
                    IconName::Repeat,
                    "Round trip",
                    format!("{} ms", ms(l.rtt_ms)),
                    "There and back again",
                ))
                .child(cell(
                    IconName::Disc,
                    "Codec",
                    codec.unwrap_or_default(),
                    "How the sound travels now, and how much of it is in a packet",
                ))
                .child(cell(
                    IconName::MapPin,
                    "Address",
                    l.addr.clone(),
                    "Where the other device is",
                ))
            })
            .when(l.past.len() > 2, |d| {
                d.child(div().w_full().h(rems(2.6)).child(spark(l.past.clone(), k.accent)))
            })
    }

    /// The page as cards, in as many columns as there is room for.
    fn page(&self, window: &Window, cx: &App) -> Shelves {
        // Right after the window opened the first frames may not be seen yet.
        let fresh = (self.turned.2.elapsed().as_secs_f32() < 1.5).then_some(0.03);
        shelves(self.room.columns, rems(self.room.page).to_pixels(window.rem_size()), fresh, cx)
    }

    fn home(&self, window: &Window, cx: &mut Context<Self>) -> Shelves {
        let link = self.hub.read(cx).link().cloned();
        let calling = self.hub.read(cx).snap.calling.is_some();
        let hidden = !look(cx).pane;
        let k = skin(cx);
        let stage = v_flex()
            .w_full()
            .map(|d| if self.room.narrow { d.p_3() } else { d.p_5() })
            .rounded(px(26.))
            .bg(k.surface.opacity(0.6))
            .child(self.stage.clone())
            .when(hidden && link.is_none() && !calling, |d| {
                d.child(
                    h_flex().justify_center().pt_2().child(
                        Button::new("pane-back")
                            .small()
                            .icon(icon(IconName::PanelLeftOpen))
                            .label("Show the devices")
                            .on_click(|_, _, cx| edit_look(cx, |l| l.pane = true)),
                    ),
                )
            })
            .when(calling, |d| {
                d.child(
                    h_flex().justify_center().pt_2().child(
                        Button::new("cancel")
                            .small()
                            .icon(icon(IconName::X))
                            .label("Cancel")
                            .on_click(|_, _, cx| send(cx, Command::Stop)),
                    ),
                )
            });
        // Without a pane of their own the devices come first until one is connected.
        let mut devices = (!self.room.aside && !hidden).then(|| self.devices(false, cx));
        let first = if link.is_none() { devices.take() } else { None };
        self.page(window, cx)
            .across("stage", stage)
            .when_some(first, |d, el| d.put("devices", el))
            .across("modes", self.modes(cx))
            .when_some(self.mic_help(cx), |d, h| d.across("help", h))
            .when_some(self.crackle(cx), |d, c| d.across("crackle", c))
            .across("presets", self.presets(hub::for_voice(cx), cx))
            .when_some(link, |d, l| {
                d.across("controls", self.controls(&l, cx))
                    .when(level(cx) >= Level::More, |d| d.across("numbers", self.numbers(&l, cx)))
            })
            .when_some(devices, |d, el| d.put("devices", el))
    }

    // ---- Sound

    fn sound(&self, window: &Window, cx: &mut Context<Self>) -> Shelves {
        let c = config(cx).clone();
        // Of the device that plays, or changing it would do nothing.
        let (heard, there) = (hub::sound(cx), hub::sound_there(cx));
        let k = skin(cx);
        let lv = level(cx);
        let knobs = self.knobs.read(cx);
        let h = self.hub.read(cx);
        let (d, plain, stubborn) = (h.devices.clone(), h.look.plain, h.stubborn);
        let spots = Spots::default();
        let all = [
            (IconName::Minus, "Flat", [0.; 10]),
            (IconName::Drum, "Bass", [6., 5.5, 4., 2., 0., 0., 0., 0., 0., 0.]),
            (IconName::Sparkles, "Clear", [-1., -1., 0., 0., 0., 1., 2.5, 3.5, 4., 4.]),
            (IconName::Speech, "Voices", [-6., -4., -2., 1., 3., 4., 4., 2., 0., -2.]),
            (IconName::Moon, "Late night", [-5., -4., -2., 0., 1.5, 2., 2., 1., 0., -1.]),
            (IconName::Speaker, "Small speaker", [-9., -5., 3., 4., 1., 0., 1., 2., 3., 2.]),
        ];
        // Turned off is flat, whatever it was.
        let now = if heard.eq_on { all.iter().position(|e| e.2 == heard.eq) } else { Some(0) };
        let mark = spots.mark("eq", now, k.accent, cx).back(k.raised);
        let eq = |(at, (i, name, g)): (usize, (IconName, &'static str, [f32; 10]))| {
            let chip = h_flex()
                .id(name)
                .gap_1p5()
                .px_3()
                .py_1()
                .rounded_full()
                .text_sm()
                .cursor_pointer()
                .child(spots.at(at))
                .child(icon(i).size(rems(0.95)))
                .child(name)
                .on_click(move |_, _, cx| {
                    hub::edit_sound(cx, |s| {
                        s.eq = g;
                        s.eq_on = g.iter().any(|g| *g != 0.);
                    })
                });
            let on = now == Some(at);
            turn(("face", at), on, chip, cx, move |d, t| d.text_color(mix(k.text, k.on_accent, t)))
        };
        let whose = |what: &str| -> SharedString {
            if there { their(&format!("{what} on the phone"), cx) } else { what.to_owned().into() }
        };
        self.page(window, cx)
            .put("equaliser",
                card("Equaliser", IconName::SlidersVertical, cx)
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(mark)
                            .children(all.into_iter().enumerate().map(eq)),
                    )
                    .when(lv >= Level::More, |d| {
                        d.child(h_flex().w_full().h(rems(9.5)).gap_1().children((0..10).map(|i| {
                            const ID: [&str; 10] =
                                ["eq0", "eq1", "eq2", "eq3", "eq4", "eq5", "eq6", "eq7", "eq8", "eq9"];
                            let hz = BANDS[i];
                            v_flex()
                                .flex_1()
                                .h_full()
                                .items_center()
                                .gap_1()
                                .child(
                                    div().text_xs().text_color(k.muted).child(format!("{:+.0}", heard.eq[i])),
                                )
                                .child(div().flex_1().child(knobs.slider(ID[i]).vertical()))
                                .child(div().text_xs().text_color(k.muted).child(if hz >= 1000. {
                                    format!("{:.0}k", hz / 1000.)
                                } else {
                                    format!("{hz:.0}")
                                }))
                        })))
                        .child(div().text_xs().text_color(k.muted).child(
                            if there {
                                their("For the phone, as that is where it plays now", cx)
                            } else {
                                "For what plays on this computer".into()
                            },
                        ))
                    }),
            )
            .put("where",
                card("Where it plays", IconName::Speaker, cx)
                    .child(device_row(
                        IconName::Speaker, "Speaker",
                        their("For the phone's sound", cx),
                        "speaker",
                        &d.speakers,
                        &c.speaker,
                        cx,
                        |c, v| c.speaker = v,
                    ))
                    .child(device_row(
                        IconName::Mic, their("Phone's microphone", cx),
                        "A virtual cable makes it a microphone for other apps",
                        "mic-speaker",
                        &d.speakers,
                        &c.mic_speaker,
                        cx,
                        |c, v| c.mic_speaker = v,
                    ))
                    .when(lv >= Level::More, |s| {
                        s.child(device_row(
                            IconName::AudioLines, "Sound to send",
                            if cfg!(windows) {
                                "All programs, or what one speaker plays, with its effects".into()
                            } else {
                                their("What plays on this speaker goes to the phone", cx)
                            },
                            "capture",
                            &d.speakers,
                            &c.capture,
                            cx,
                            |c, v| c.capture = v,
                        ))
                    })
                    .children(self.crackle(cx).map(|c| reveal("crackle-in", div().w_full().child(c), cx)))
                    // One piece, so that it glides when the notice above it comes and goes.
                    .child(glide("below-crackle", v_flex().gap_3()
                    .when(lv >= Level::More, |s| {
                        s.child(device_row(
                            IconName::MicVocal, "Microphone here",
                            their("For sending this room to the phone", cx),
                            "microphone",
                            &d.microphones,
                            &c.microphone,
                            cx,
                            |c, v| c.microphone = v,
                        ))
                    })
                    .child(row(
                        IconName::VolumeX, "Quiet here while sending",
                        if cfg!(windows) {
                            their("This computer's speakers stay silent. Its volume keys and slider set how loud the phone plays", cx)
                        } else {
                            "Windows only".into()
                        },
                        switch("mute", c.mute_here, |v, _, cx| edit(cx, |c| c.mute_here = v)),
                        cx,
                    ))
                    .when(c.mute_here && lv >= Level::More, |d| {
                        d.child(row(
                            IconName::BellOff, "Stay silent afterwards",
                            "When sending ends or the connection breaks, nothing plays here until you turn the sound on again",
                            switch("mute-after", c.mute_after, |v, _, cx| edit(cx, |c| c.mute_after = v)),
                            cx,
                        ))
                    })
                    .when(lv >= Level::More || plain, |d| {
                        d.child(row(
                            IconName::Sparkles, "Audio enhancements off while connected",
                            if !cfg!(windows) {
                                "Windows only"
                            } else if stubborn {
                                "Windows does not let zrStream change them. Turn them off in its sound settings"
                            } else {
                                "Those of Windows, for this computer's speaker. They can add a crackle, and come back when the device disconnects"
                            },
                            switch("plain", plain, |v, _, cx| edit_look(cx, |l| l.plain = v)),
                            cx,
                        ))
                    })
                    .child(row(
                        IconName::Bell, "Test sound",
                        "Two notes left, two right",
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("chime")
                                    .small()
                                    .icon(icon(own_icon(cx)))
                                    .label("Here")
                                    .on_click(|_, _, cx| send(cx, Command::Chime { peer: None })),
                            )
                            .children(self.hub.read(cx).link().map(|l| {
                                let p = l.peer.clone();
                                Button::new("chime-there").small().icon(icon(kind_icon(l.kind, l.laptop))).label(their("On the phone", cx)).on_click(
                                    move |_, _, cx| send(cx, Command::Chime { peer: Some(p.clone()) }),
                                )
                            })),
                        cx,
                    ))
                    .when(lv >= Level::More, |d| {
                        d.child(row(
                            IconName::MoveHorizontal, whose("Balance"),
                            "",
                            knobs.line("balance", 12., cx),
                            cx,
                        ))
                        .child(row(
                            IconName::Merge, whose("One channel"),
                            "The same on both sides",
                            switch("mono", heard.mono, |v, _, cx| hub::edit_sound(cx, |s| s.mono = v)),
                            cx,
                        ))
                    }), cx)),
            )
            .when(lv >= Level::More, |s| {
                s.put("recordings", card("Recordings", IconName::CircleDot, cx).child(row(
                    IconName::FolderOpen, "In your music folder, under zrStream",
                    "What comes in and what goes out, each in a file of its own. The button is on Home",
                    Button::new("recordings").small().icon(icon(IconName::FolderOpen)).label("Open folder").on_click(|_, _, cx| {
                        if let Some(dir) = crate::sound::recordings()
                            && std::fs::create_dir_all(&dir).is_ok()
                        {
                            cx.open_with_system(&dir);
                        }
                    }),
                    cx,
                )))
            })
            .when(lv == Level::Power, |s| {
                s.put("microphone",
                    card("This computer's microphone", IconName::Mic, cx)
                        .child(row(
                            IconName::Wind, "Take out noise",
                            "Fans, keys and traffic. Adds 10 ms",
                            switch("denoise", c.mic.denoise, |v, _, cx| edit(cx, |c| c.mic.denoise = v)),
                            cx,
                        ))
                        .child(row(
                            IconName::Volume1, "Louder",
                            format!("{:+.0} dB", c.mic.gain_db),
                            knobs.line("mic_gain", 12., cx),
                            cx,
                        ))
                        .child(row(
                            IconName::MicOff, "Silence between words",
                            format!("Below {:.0} dB", c.mic.gate_db),
                            h_flex().gap_3().child(knobs.line("gate", 9., cx)).child(
                                switch("gate", c.mic.gate_on, |v, _, cx| edit(cx, |c| c.mic.gate_on = v)),
                            ),
                            cx,
                        )),
                )
            })
    }

    // ---- Quality

    fn quality(&self, window: &Window, cx: &mut Context<Self>) -> Shelves {
        let k = skin(cx);
        let voice = self.knobs.read(cx).voice;
        let knobs = self.knobs.read(cx);
        let c = config(cx).clone();
        let id = tuned(&c, voice).clone();
        let t = c.tuning(&id);
        let lv = level(cx);
        let own = id.starts_with(CUSTOM);
        let slide = |id: &'static str| knobs.line(id, 15., cx);
        let set = move |f: fn(&mut Tuning, bool)| {
            move |v: bool, _: &mut Window, cx: &mut App| edit(cx, |c| retune(c, voice, |t| f(t, v)))
        };
        let this = cx.entity();
        let which = segmented(
            "which",
            [(false, IconName::Music, "Music and all"), (true, IconName::Mic, "Microphones")].map(faced),
            voice,
            cx,
            move |v, _, cx| {
                this.update(cx, |s, cx| {
                    s.knobs.update(cx, |k, _| k.voice = v);
                    cx.notify();
                })
            },
        );
        let bits = t.network_kbps();
        let named = |i: IconName, name: &'static str| {
            h_flex().gap_1().text_xs().text_color(k.muted).child(icon(i).size(rems(0.8))).child(name)
        };
        let bar = |i: IconName, name: &'static str, v: f32, color: Hsla| {
            v_flex().flex_1().min_w(rems(6.)).gap_1().child(named(i, name)).child(
                div().h(px(8.)).w_full().rounded_full().bg(k.raised).child(run(
                    name,
                    v.clamp(0.03, 1.),
                    div().h_full().rounded_full().bg(color),
                    cx,
                )),
            )
        };
        // What this choice is about, in three bars. The phone's slower way takes about 80 ms.
        let slow = if t.fast_path { 0. } else { 80. };
        let quick = 1. - ((t.buffer_ms as f32 + t.frame_us() as f32 / 1000. + slow) / 250.).sqrt();
        let nice = match t.codec {
            Codec::Opus => (t.kbps as f32 / 400.).powf(0.6).min(0.92),
            Codec::Pcm16 => 0.96,
            Codec::Pcm24 => 1.,
        };
        let steady = (t.buffer_ms as f32 / 150.).sqrt().min(1.) * 0.6
            + (t.on_time as f32 - 950.) / 50. * 0.2
            + t.copies as f32 * 0.1
            + if t.resend { 0.1 } else { 0. };
        self.page(window, cx)
            .across(
                "which",
                h_flex().gap_2().flex_wrap().justify_between().child(which).child(
                    div().text_xs().text_color(k.muted).child(if own {
                        "Your own preset. Right-click it to rename or remove it"
                    } else {
                        "Change anything and it becomes your own preset"
                    }),
                ),
            )
            .across("presets", self.presets(voice, cx))
            .across(
                "expect",
                card("What to expect", IconName::Gauge, cx).child(
                    h_flex()
                        .gap_x_6()
                        .gap_y_2()
                        .flex_wrap()
                        .child(bar(IconName::Zap, "Quick", quick, k.accent))
                        .child(bar(IconName::Music, "Good sound", nice, k.incoming))
                        .child(bar(IconName::ShieldCheck, "Steady", steady, k.good))
                        .child(v_flex().child(named(part_icon("rate"), "Traffic")).child(
                            div().text_sm().font_weight(FontWeight::SEMIBOLD).child(if bits >= 1000 {
                                format!("{:.1} Mbit/s", bits as f32 / 1000.)
                            } else {
                                format!("{bits} kbit/s")
                            }),
                        )),
                ),
            )
            .when(lv == Level::Basic, |d| {
                d.put(
                    "enough",
                    h_flex()
                        .p_4()
                        .gap_3()
                        .rounded(px(20.))
                        .bg(k.surface)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .text_color(k.muted)
                                .child("A preset is all you need. To turn every knob yourself, show more."),
                        )
                        .child(
                            Button::new("more")
                                .small()
                                .icon(icon(IconName::SlidersHorizontal))
                                .label("Show more")
                                .on_click(|_, _, cx| edit(cx, |c| c.level = Level::More)),
                        ),
                )
            })
            .when(lv >= Level::More, |d| {
                d.put(
                    "sound",
                    card("Sound", IconName::Music, cx)
                        .child(row(
                            IconName::Disc,
                            "Kind",
                            "Opus is small and hard to tell from the original. PCM is the original",
                            segmented(
                                "codec",
                                [
                                    (Codec::Opus, IconName::Feather, "Opus"),
                                    (Codec::Pcm16, IconName::Disc, "PCM 16"),
                                    (Codec::Pcm24, IconName::Gem, "PCM 24"),
                                ]
                                .map(faced),
                                t.codec,
                                cx,
                                move |v, _, cx| edit(cx, |c| retune(c, voice, |t| t.codec = v)),
                            ),
                            cx,
                        ))
                        .when(t.codec == Codec::Opus, |d| {
                            d.child(row(
                                IconName::Binary,
                                "Bitrate",
                                format!("{} kbit/s", t.kbps),
                                slide("kbps"),
                                cx,
                            ))
                        })
                        .child(row(
                            IconName::Headphones,
                            "Stereo",
                            "",
                            switch("stereo", t.stereo, set(|t, v| t.stereo = v)),
                            cx,
                        ))
                        .when(!voice, |d| {
                            d.child(row(
                                IconName::Sparkles,
                                their("The phone's own sound effects", cx),
                                "Dolby and its equaliser, as in other apps. Adds about 0.1 s",
                                switch("effects", !t.fast_path, set(|t, v| t.fast_path = !v)),
                                cx,
                            ))
                        }),
                )
                .put(
                    "delay",
                    card("Delay", IconName::Timer, cx)
                        .child(row(
                            IconName::Route,
                            "Follow the network",
                            "Holds back just enough, all the time",
                            switch("auto", t.auto_buffer, set(|t, v| t.auto_buffer = v)),
                            cx,
                        ))
                        .child(row(
                            IconName::Hourglass,
                            if t.auto_buffer { "At least" } else { "Always" },
                            format!("{} ms", t.buffer_ms),
                            slide("buffer"),
                            cx,
                        ))
                        .when(t.auto_buffer, |d| {
                            d.child(row(
                                IconName::Hourglass,
                                "At most",
                                format!("{} ms", t.max_ms),
                                slide("max"),
                                cx,
                            ))
                        })
                        .when(lv == Level::Power, |d| {
                            let sizes = [(120, "2.5 ms"), (240, "5 ms"), (480, "10 ms"), (960, "20 ms")];
                            // What does not fit is not on offer, or a tap would do nothing.
                            let fit = sizes.into_iter().filter(|s| s.0 <= t.codec.longest());
                            let fit: Vec<_> =
                                fit.map(|(n, name)| (n, None, SharedString::from(name))).collect();
                            d.child(row(
                                IconName::Package,
                                "Packet",
                                match t.codec {
                                    Codec::Opus => "Short ones are quicker, long ones save power",
                                    Codec::Pcm16 => "Longer ones only fit with Opus",
                                    Codec::Pcm24 => "2.5 ms. Longer ones only fit with Opus or PCM 16",
                                },
                                div().when(fit.len() > 1, |d| {
                                    d.child(segmented("frame", fit, t.frame, cx, move |v, _, cx| {
                                        edit(cx, |c| retune(c, voice, |t| t.frame = v))
                                    }))
                                }),
                                cx,
                            ))
                            .child(row(
                                IconName::Clock,
                                "In time",
                                format!("{:.1} % of all packets", t.on_time as f32 / 10.),
                                slide("on_time"),
                                cx,
                            ))
                            .child(row(
                                IconName::FastForward,
                                "Catch up quickly",
                                "Cuts tiny pieces after a hiccup. Off: only plays a little faster",
                                switch("quick", t.quick, set(|t, v| t.quick = v)),
                                cx,
                            ))
                        }),
                )
            })
            .when(lv == Level::Power, |d| {
                d.put(
                    "networks",
                    card("Bad networks", IconName::ShieldCheck, cx)
                        .child(row(
                            IconName::Copy,
                            "Copies in every packet",
                            if t.codec == Codec::Opus {
                                "Repairs losses at once, for more traffic"
                            } else {
                                "None. PCM is too large for that, choose Opus to use it"
                            },
                            div().when(t.codec == Codec::Opus, |d| {
                                d.child(segmented(
                                    "copies",
                                    [
                                        (0, IconName::Ban, "None"),
                                        (1, IconName::Copy, "One"),
                                        (2, IconName::Layers, "Two"),
                                    ]
                                    .map(faced),
                                    t.copies,
                                    cx,
                                    move |v, _, cx| edit(cx, |c| retune(c, voice, |t| t.copies = v)),
                                ))
                            }),
                            cx,
                        ))
                        .child(row(
                            IconName::Repeat,
                            "Ask again",
                            "Costs nothing until something is lost",
                            switch("resend", t.resend, set(|t, v| t.resend = v)),
                            cx,
                        ))
                        .child(row(
                            IconName::TrendingDown,
                            "Give way",
                            "Less quality and more copies while the network struggles",
                            switch("adapt", t.adapt, set(|t, v| t.adapt = v)),
                            cx,
                        )),
                )
                .put(
                    "hardware",
                    card("Devices", IconName::Cpu, cx)
                        .child(row(
                            IconName::Wifi,
                            their("Keep the phone's Wi-Fi awake", cx),
                            if t.wake_ms == 0 { "Never".into() } else { format!("Every {} ms", t.wake_ms) },
                            slide("wake"),
                            cx,
                        ))
                        .child(row(
                            IconName::Gauge,
                            "Opus effort",
                            t.effort.to_string(),
                            slide("effort"),
                            cx,
                        )),
                )
            })
    }

    fn rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = config(cx).own.iter().find(|o| o.id == id).map(|o| o.name.clone()) else { return };
        self.preset_name.update(cx, |i, cx| {
            i.set_value(name, window, cx);
            i.focus(window, cx);
        });
        self.renaming = Some(id.into());
        cx.notify();
    }

    fn renamed(&mut self, cx: &mut Context<Self>) {
        let name = self.preset_name.read(cx).value().trim().to_owned();
        if let Some(id) = self.renaming.take().filter(|_| !name.is_empty()) {
            cx.defer(move |cx| {
                edit(cx, |c| {
                    if let Some(o) = c.own.iter_mut().find(|o| o.id == id) {
                        o.name = name;
                    }
                })
            });
        }
        cx.notify();
    }

    fn name_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let k = skin(cx);
        let card = v_flex()
            .w(rems(22.))
            .max_w_full()
            .p_5()
            .gap_3()
            .rounded(px(24.))
            .bg(k.surface)
            .shadow_lg()
            .child(div().font_weight(FontWeight::BOLD).child("What should it be called?"))
            .child(Input::new(&self.preset_name))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("name-no").ghost().icon(icon(IconName::X)).label("Cancel").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.renaming = None;
                            cx.notify();
                        }),
                    ))
                    .child(
                        Button::new("name-yes")
                            .primary()
                            .icon(icon(IconName::Check))
                            .label("Save")
                            .on_click(cx.listener(|this, _, _, cx| this.renamed(cx))),
                    ),
            );
        self.over("naming", div().child(card), cx)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    this.renaming = None;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// In the middle, over everything else.
    fn over(&self, id: impl Into<SharedString>, el: Div, cx: &App) -> Stateful<Div> {
        let id = id.into();
        div()
            .id(id.clone())
            .absolute()
            .inset_0()
            .occlude()
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.5))
            .child(reveal(id, el.max_w_full(), cx))
    }

    // ---- Test

    fn test(&self, window: &Window, cx: &mut Context<Self>) -> Shelves {
        let k = skin(cx);
        let h = self.hub.read(cx);
        let link = h.link().cloned();
        let t = h.snap.test.clone();
        let running = t.as_ref().filter(|t| t.done.is_none());
        let done = t.as_ref().and_then(|t| t.done.clone());
        let now = tuned(config(cx), hub::for_voice(cx)).clone();
        let seconds = self.seconds;
        let this = cx.entity();
        // Room for three beside each other, on a very wide screen.
        let columns = if self.room.page >= 96. { 3 } else { self.room.columns };
        self.page(window, cx)
            .columns(columns)
            .across("test",
                card("Test the connection", IconName::Activity, cx)
                    .child(div().text_sm().text_color(k.muted).child(
                        "Sends packets like those of real sound both ways, then plays what arrived back against \
                         every preset. You see which one holds, and how quick it is. Nothing needs to play.",
                    ))
                    .map(|d| match (link, running) {
                        (None, _) => d.child(
                            h_flex()
                                .gap_2()
                                .text_sm()
                                .text_color(k.warn)
                                .child(icon(IconName::Unplug))
                                .child("Connect to a device first"),
                        ),
                        (_, Some(t)) => d.child(
                            v_flex()
                                .gap_2()
                                .child(div().text_sm().child(format!("Testing the way to {}…", t.name)))
                                .child(Progress::new("test").value(t.progress * 100.)),
                        ),
                        (Some(l), None) => d.child(
                            h_flex()
                                .gap_3()
                                .child(
                                    Button::new("test")
                                        .primary()
                                        .icon(icon(if done.is_some() { IconName::RotateCcw } else { IconName::Play }))
                                        .label(if done.is_some() { "Test again" } else { "Start" })
                                        .on_click(move |_, _, cx| {
                                            send(cx, Command::Test { peer: l.peer.clone(), seconds })
                                        }),
                                )
                                .child(segmented(
                                    "seconds",
                                    [(5, IconName::Zap, "Quick, 5 s"), (10, IconName::Timer, "10 s"), (45, IconName::Hourglass, "Long, 45 s")].map(faced),
                                    seconds,
                                    cx,
                                    move |v, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.seconds = v;
                                            cx.notify();
                                        })
                                    },
                                )),
                        ),
                    }),
            )
            .when_some(done, |d, r| self.result(d, &r, &now, cx))
    }

    fn result(&self, page: Shelves, r: &TestResult, now: &str, cx: &App) -> Shelves {
        let k = skin(cx);
        let color = move |score: u32| match score {
            90.. => k.good,
            60..90 => k.warn,
            _ => k.bad,
        };
        let word = |score: u32| match score {
            97.. => "Perfect",
            90..97 => "Good",
            60..90 => "Some dropouts",
            _ => "Many dropouts",
        };
        let voice = hub::for_voice(cx);
        let mine = r.presets.iter().find(|v| v.preset == now).cloned().unwrap_or_default();
        let best = r.best.clone().unwrap_or_default();
        let best_name =
            r.presets.iter().find(|v| v.preset == best).map(|v| v.name.clone()).unwrap_or_default();
        // Another result is drawn anew.
        let mark = format!("{}-{}-{}", r.rtt_ms, r.down.most, r.up.most);
        let key = |what: &str| SharedString::from(format!("{what}-{mark}"));

        let cell = |i: IconName, name: &'static str, v: String| {
            v_flex()
                .flex_1()
                .items_center()
                .child(
                    h_flex().gap_1().text_xs().text_color(k.muted).child(icon(i).size(rems(0.8))).child(name),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(v))
        };
        let (score, tone) = (mine.score, color(mine.score));
        let verdict = v_flex()
            .p_4()
            .gap_1()
            .items_center()
            .rounded(px(20.))
            .bg(tone.opacity(0.14))
            .child(div().size(rems(6.5)).child(drawn(key("ring"), 900, cx, move |t| {
                ring(score as f32 / 100. * t, tone, k.raised, (score as f32 * t).round() as u32)
            })))
            .child(div().text_lg().font_weight(FontWeight::BOLD).child(word(mine.score)))
            .child(div().text_sm().text_color(k.muted).child(format!(
                "{} · about {} ms",
                mine.name,
                ms(mine.delay_ms)
            )))
            .child(
                h_flex()
                    .w_full()
                    .pt_2()
                    .child(cell(IconName::Repeat, "Round trip", format!("{} ms", ms(r.rtt_ms))))
                    .child(cell(IconName::CloudOff, "Lost", format!("{:.1} %", r.down.loss.max(r.up.loss))))
                    .child(cell(
                        IconName::Hourglass,
                        "Latest",
                        format!("{} ms", ms(r.down.worst.max(r.up.worst))),
                    )),
            )
            .when(best != now && !best.is_empty(), |d| {
                let id = best.clone();
                d.child(
                    div().pt_2().child(
                        Button::new("take")
                            .primary()
                            .small()
                            .icon(icon(preset_icon(&best)))
                            .label(format!("Use {best_name}"))
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                edit(cx, |c| if voice { c.voice = id } else { c.music = id })
                            }),
                    ),
                )
            });

        let every = card("Every preset on this connection", IconName::ListChecks, cx).children(
            r.presets.iter().map(|v| {
                let share = (v.score as f32 / 100.).max(0.02);
                let bar = div().h_full().rounded_full().bg(color(v.score));
                h_flex()
                    .gap_3()
                    .text_sm()
                    .child(icon(preset_icon(&v.preset)).size(rems(1.)).text_color(if v.preset == now {
                        k.accent
                    } else {
                        k.muted
                    }))
                    .child(div().w(rems(5.8)).truncate().child(v.name.clone()))
                    .child(div().flex_1().h(px(8.)).rounded_full().bg(k.raised).child(animate(
                        key(&v.preset),
                        700,
                        bar.w(relative(share)),
                        cx,
                        move |d, t| d.w(relative(share * t)),
                    )))
                    .child(
                        div()
                            .w(rems(3.6))
                            .text_right()
                            .text_color(k.muted)
                            .child(format!("{} ms", ms(v.delay_ms))),
                    )
                    .when(level(cx) == Level::Power, |d| {
                        d.child(
                            div()
                                .w(rems(5.4))
                                .text_right()
                                .text_xs()
                                .text_color(k.muted)
                                .child(format!("{:.1} holes/min", v.dropouts)),
                        )
                    })
            }),
        );

        let legend = |name: &'static str, c: Hsla| {
            h_flex()
                .gap_1p5()
                .text_xs()
                .text_color(k.muted)
                .child(div().w(px(14.)).h(px(3.)).rounded_full().bg(c))
                .child(name)
        };
        let ways =
            || h_flex().gap_4().child(legend("To here", k.incoming)).child(legend("From here", k.accent));
        // To where nearly all are there. Single late ones would squeeze the rest to a line.
        let latest = r.down.worst.max(r.up.worst);
        let span = (r.down.most.max(r.up.most) * 2.5).min(latest).max(8.).ceil();
        let lines = [(in_time(&r.down.line, span), k.incoming), (in_time(&r.up.line, span), k.accent)];
        let time = card("How long to wait for packets", IconName::ChartLine, cx)
            .child(div().text_xs().text_color(k.muted).child(format!(
                "How much of the test was complete after that time. The steeper it climbs, the steadier the \
                 network. {} ms are enough for 95 of 100 packets.",
                ms(r.down.most.max(r.up.most))
            )))
            .child(
                h_flex()
                    .gap_2()
                    .items_stretch()
                    .h(rems(7.))
                    .child(
                        v_flex()
                            .justify_between()
                            .items_end()
                            .text_xs()
                            .text_color(k.muted)
                            .children(["100 %", "50 %", "0 %"]),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(drawn(key("time"), 900, cx, move |t| climb(lines.clone(), t, k.border))),
                    ),
            )
            .child(
                h_flex()
                    .justify_between()
                    .text_xs()
                    .text_color(k.muted)
                    .child(ways())
                    .child(format!("0 to {span:.0} ms late")),
            );

        let way = |name: &'static str, m: &zrstream_core::linktest::Measured, c: Hsla| {
            let line = m.line.clone();
            v_flex()
                .flex_1()
                .min_w(rems(15.))
                .gap_1()
                .child(
                    h_flex()
                        .gap_x_2()
                        .flex_wrap()
                        .justify_between()
                        .child(div().text_sm().child(name))
                        .child(div().text_xs().text_color(k.muted).child(format!(
                            "{:.1} % lost · 95 of 100 within {} ms · worst {} ms",
                            m.loss,
                            ms(m.most),
                            ms(m.worst)
                        ))),
                )
                .child(div().h(rems(4.5)).w_full().rounded(px(12.)).bg(k.well).p_2().child(drawn(
                    key(name),
                    900,
                    cx,
                    move |t| trace(line.clone(), t, c, k.bad),
                )))
        };
        let arrived = card("How packets arrived", IconName::ChartNoAxesColumn, cx)
            .child(div().text_xs().text_color(k.muted).child(
                "From the start of the test to its end. Tall ones came late, full red ones never did.",
            ))
            .child(h_flex().gap_4().flex_wrap().child(way("To here", &r.down, k.incoming)).child(way(
                "From here",
                &r.up,
                k.accent,
            )));
        page.put("verdict", verdict)
            .put("every", every)
            .put("quick", self.how_quick(r, now, color, cx))
            .put("time", time)
            .double("arrived", arrived)
    }

    /// Every preset on one line of time, above what that delay is good for.
    fn how_quick(&self, r: &TestResult, now: &str, color: impl Fn(u32) -> Hsla, cx: &App) -> Card {
        let k = skin(cx);
        let mut all: Vec<_> = r.presets.iter().collect();
        all.sort_by(|a, b| a.delay_ms.total_cmp(&b.delay_ms));
        let most = all.last().map_or(0., |v| v.delay_ms * 1.12).max(160.);
        // One as wide as a sign, in the narrowest card there is. Those too close stand higher.
        const SIGN: f32 = 0.115;
        let mut rows: Vec<f32> = vec![];
        let signs: Vec<_> = all
            .into_iter()
            .map(|v| {
                let x = (v.delay_ms / most).clamp(SIGN / 2., 1. - SIGN / 2.);
                let row = rows.iter().position(|end| x - end >= SIGN).unwrap_or(rows.len());
                if row == rows.len() {
                    rows.push(x)
                } else {
                    rows[row] = x
                }
                (x, row, v)
            })
            .collect();
        let high = rows.len().max(2) as f32 * 1.9 + 0.3;
        let zone = |i: IconName, name: &'static str, from: f32, to: f32, shade: f32| {
            v_flex()
                .h_full()
                .w(relative((to - from) / most))
                .justify_end()
                .items_center()
                .overflow_hidden()
                .bg(k.muted.opacity(shade))
                .child(
                    h_flex()
                        .gap_1()
                        .pb_1()
                        .text_xs()
                        .text_color(k.muted)
                        .child(icon(i).size(rems(0.8)).flex_none())
                        .child(name),
                )
        };
        let tick = |at: f32| {
            div()
                .absolute()
                .left(relative(at / most))
                .ml(rems(-1.5))
                .w(rems(3.))
                .text_center()
                .child(format!("{at:.0} ms"))
        };
        card("How quick each preset is", IconName::Gauge, cx)
            .child(div().text_xs().text_color(k.muted).child(
                "Further left is quicker. Green ones hold on this connection, the others drop out. Point at \
                 one to see which it is.",
            ))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(rems(high + 1.6))
                    .rounded(px(12.))
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .size_full()
                            .child(zone(IconName::Gamepad2, "Games", 0., 45., 0.05).rounded_l(px(12.)))
                            .child(zone(IconName::Clapperboard, "Films", 45., 120., 0.10))
                            .child(zone(IconName::Music, "Music", 120., most, 0.15).rounded_r(px(12.))),
                    )
                    .children(signs.into_iter().enumerate().map(|(i, (x, row, v))| {
                        let c = color(v.score);
                        let sign = div()
                            .id(("sign", i))
                            .size(rems(1.7))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(mix(k.surface, c, 0.28))
                            .border_2()
                            .border_color(if v.preset == now { k.accent } else { c.opacity(0.) })
                            .child(icon(preset_icon(&v.preset)).size(rems(0.95)).text_color(c))
                            .tip(format!("{}: {} ms, {} of 100", v.name, ms(v.delay_ms), v.score));
                        div()
                            .absolute()
                            .left(relative(x))
                            .ml(rems(-0.85))
                            .bottom(rems(1.6 + row as f32 * 1.9))
                            .child(sign)
                    })),
            )
            .child(
                div().relative().h(rems(1.)).text_xs().text_color(k.muted).child(tick(45.)).child(tick(120.)),
            )
    }

    // ---- Settings

    fn settings(&self, window: &Window, cx: &mut Context<Self>) -> Shelves {
        let c = config(cx).clone();
        let l = look(cx).clone();
        let k = skin(cx);
        let lv = level(cx);
        let swatches = |id: &'static str,
                        all: Vec<(&'static str, Hsla)>,
                        now: String,
                        set: fn(&mut hub::Look, String)| {
            let spots = Spots::default();
            let at = all.iter().position(|c| c.0 == now);
            let mark = spots.mark(id, at, transparent_black(), cx).edge(k.accent);
            h_flex().gap_2().flex_wrap().child(mark).children(all.into_iter().enumerate().map(
                move |(i, (name, color))| {
                    div()
                        .id((id, i))
                        .p(px(5.))
                        .rounded_full()
                        .cursor_pointer()
                        .child(spots.at(i))
                        .child(
                            div()
                                .size(rems(1.5))
                                .rounded_full()
                                .bg(color)
                                .border_1()
                                .border_color(k.muted.opacity(0.35)),
                        )
                        .tip(name)
                        .on_click(move |_, _, cx| edit_look(cx, |l| set(l, name.into())))
                },
            ))
        };
        let tone = |a: &(&'static str, u32, u32)| (a.0, rgb(if k.dark { a.1 } else { a.2 }).into());
        self.page(window, cx)
            .when_some(self.hub.read(cx).snap.update.clone(), |d, v| {
                let new = row(
                    IconName::Download,
                    format!("zrStream {v} is out"),
                    "Save it over the old one. All settings stay",
                    Button::new("update")
                        .small()
                        .primary()
                        .icon(icon(IconName::Download))
                        .label("Update")
                        .on_click(|_, _, cx| cx.open_url(zrstream_core::news::GET)),
                    cx,
                );
                d.put("update", div().px_4().py_2().rounded(px(20.)).bg(k.surface).child(new))
            })
            .put(
                "look",
                card("Look", IconName::Palette, cx)
                    .child(row(
                        IconName::SunMoon,
                        "Light or dark",
                        "",
                        segmented(
                            "mood",
                            [
                                (Mood::System, IconName::Monitor, "System"),
                                (Mood::Light, IconName::Sun, "Light"),
                                (Mood::Dark, IconName::Moon, "Dark"),
                            ]
                            .map(faced),
                            l.mood,
                            cx,
                            |v, _, cx| edit_look(cx, |l| l.mood = v),
                        ),
                        cx,
                    ))
                    .child(row(
                        IconName::Palette,
                        "Colour",
                        "",
                        swatches("accent", ACCENTS.iter().map(tone).collect(), l.accent.clone(), |l, v| {
                            l.accent = v
                        }),
                        cx,
                    ))
                    .child(row(
                        IconName::AudioWaveform,
                        "Sound as",
                        if l.animations {
                            "In the picture on Home"
                        } else {
                            "Motion is off, so nothing moves there"
                        },
                        resting(
                            !l.animations,
                            segmented(
                                "visual",
                                VISUALS.map(|v| {
                                    faced(match v {
                                        Visual::Waves => (v, IconName::AudioWaveform, "Waves"),
                                        Visual::Bars => (v, IconName::ChartNoAxesColumn, "Bars"),
                                        Visual::Dots => (v, IconName::Grip, "Dots"),
                                        Visual::Calm => (v, IconName::Minus, "Still"),
                                    })
                                }),
                                l.visual,
                                cx,
                                |v, _, cx| edit_look(cx, |l| l.visual = v),
                            ),
                        ),
                        cx,
                    ))
                    .when(lv >= Level::More, |d| {
                        d.child(row(
                            IconName::PaintBucket,
                            "Background",
                            "",
                            swatches("base", BASES.iter().map(tone).collect(), l.base.clone(), |l, v| {
                                l.base = v
                            }),
                            cx,
                        ))
                        .child(row(
                            IconName::AppWindow,
                            "Window",
                            "",
                            segmented(
                                "window",
                                [(false, IconName::Square, "Solid"), (true, IconName::Snowflake, "Frosted")]
                                    .map(faced),
                                l.frosted,
                                cx,
                                |v, _, cx| edit_look(cx, |l| l.frosted = v),
                            ),
                            cx,
                        ))
                        .child(row(
                            IconName::Scaling,
                            "Size",
                            format!("{:.0} %", l.scale * 100.),
                            h_flex()
                                .gap_2()
                                .child(reset("scale", l.scale != 1., cx, {
                                    let scale = self.scale.clone();
                                    move |window, cx| {
                                        scale.update(cx, |s, cx| s.set_value(100., window, cx));
                                        edit_look(cx, |l| l.scale = 1.);
                                    }
                                }))
                                .child(div().w(rems(12.)).child(Slider::new(&self.scale))),
                            cx,
                        ))
                        .child(row(
                            IconName::Activity,
                            "Motion",
                            "Off saves a little power. Home then only shows whether there is sound",
                            switch("motion", l.animations, |v, _, cx| edit_look(cx, |l| l.animations = v)),
                            cx,
                        ))
                    }),
            )
            .put(
                "computer",
                card("This computer", own_icon(cx), cx)
                    .child(row(
                        IconName::Tag,
                        "Name",
                        "What other devices see",
                        div().w(rems(14.)).child(Input::new(&self.name)),
                        cx,
                    ))
                    .child(row(
                        IconName::Eye,
                        "Let others find it",
                        "Off: only by address or code",
                        switch("visible", c.visible, |v, _, cx| edit(cx, |c| c.visible = v)),
                        cx,
                    ))
                    .child(row(
                        IconName::RefreshCw,
                        "Reconnect",
                        "When the connection breaks",
                        switch("reconnect", c.reconnect, |v, _, cx| edit(cx, |c| c.reconnect = v)),
                        cx,
                    ))
                    .when(lv >= Level::More, |d| {
                        d.child(row(
                            IconName::BatteryMedium,
                            "Batteries",
                            "Devices show each other how full they are, and the earbuds on them",
                            switch("batteries", c.batteries, |v, _, cx| edit(cx, |c| c.batteries = v)),
                            cx,
                        ))
                    })
                    .when(crate::tray::THERE, |d| {
                        d.child(row(
                            IconName::Moon,
                            "Go on in the background",
                            "Closing the window leaves an icon beside the clock",
                            switch("tray", l.tray, |v, _, cx| edit_look(cx, |l| l.tray = v)),
                            cx,
                        ))
                        .child(row(
                            IconName::Power,
                            "Start with Windows",
                            "Out of sight, as the icon beside the clock",
                            // Without the icon it would come up with its window every time.
                            switch("start", l.tray && crate::tray::starts(), |v, _, cx| {
                                crate::tray::start(v);
                                edit_look(cx, |l| l.tray |= v);
                            }),
                            cx,
                        ))
                    }),
            )
            .when(float::THERE, |d| d.put("floating", self.floating(cx)))
            .when(osd::THERE, |d| d.put("panel", self.volume_panel(cx)))
            .when(lv >= Level::More && keys::THERE, |d| d.put("shortcuts", self.shortcuts(cx)))
            .when(!c.friends.is_empty(), |d| {
                d.put(
                    "known",
                    card("Known devices", IconName::ShieldCheck, cx).children(c.friends.iter().map(|f| {
                        let (listen, forget) = (f.id.clone(), f.id.clone());
                        let may = f.may_listen;
                        h_flex()
                            .gap_3()
                            .child(icon(kind_icon(f.kind, f.laptop)).text_color(k.muted))
                            .child(div().flex_1().min_w_0().text_sm().child(f.name.clone()))
                            .when(lv >= Level::More, |d| {
                                d.child(div().text_xs().text_color(k.muted).child("May use the microphone"))
                                    .child(
                                        Switch::new(SharedString::from(format!("may-{}", f.id)))
                                            .checked(may)
                                            .on_click(move |v, _, cx| {
                                                edit(cx, |c| {
                                                    if let Some(f) = c.friend_mut(&listen) {
                                                        f.may_listen = *v;
                                                    }
                                                })
                                            }),
                                    )
                            })
                            .child(
                                Button::new(SharedString::from(format!("forget-{}", f.id)))
                                    .small()
                                    .ghost()
                                    .icon(icon(IconName::Trash))
                                    .label("Forget")
                                    .on_click(move |_, _, cx| {
                                        send(cx, Command::Forget { id: forget.clone() })
                                    }),
                            )
                    })),
                )
            })
            .put(
                "about",
                card("About", IconName::Info, cx)
                    .child(row(
                        IconName::Info,
                        "zrStream",
                        format!(
                            "Version {}. Free, no account, no ads, your sound never leaves your network",
                            env!("CARGO_PKG_VERSION")
                        ),
                        Button::new("page")
                            .small()
                            .icon(icon(IconName::ExternalLink))
                            .label("Project page")
                            .on_click(|_, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY"))),
                        cx,
                    ))
                    .child(row(
                        IconName::BellRing,
                        "Updates of zrStream",
                        "Releases only. Asks GitHub once a day, and tells it nothing about you",
                        switch("updates", c.updates, |v, _, cx| edit(cx, |c| c.updates = v)),
                        cx,
                    ))
                    .child(row(
                        IconName::Footprints,
                        "First steps",
                        "The welcome from the start",
                        Button::new("steps").small().icon(icon(IconName::Play)).label("Show").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.step = 0;
                                cx.defer(|cx| edit_look(cx, |l| l.seen_welcome = false));
                            }),
                        ),
                        cx,
                    )),
            )
    }

    /// The delay on top of everything.
    fn floating(&self, cx: &mut Context<Self>) -> Card {
        let k = skin(cx);
        let f = look(cx).float.clone();
        type Set = Rc<dyn Fn(&mut float::Float)>;
        let chip = |id: String, i: Option<IconName>, name: SharedString, on: bool, set: Set| {
            let key = SharedString::from(format!("turn-{id}"));
            let el = h_flex()
                .gap_1p5()
                .id(SharedString::from(format!("float-{id}")))
                .px_3()
                .py(px(4.))
                .rounded_full()
                .text_sm()
                .cursor_pointer()
                .when(!on, |d| d.hover(|d| d.text_color(k.text)))
                .children(i.map(|i| icon(i).size(rems(0.95))))
                .child(name)
                .on_click(move |_, _, cx| edit_look(cx, |l| set(&mut l.float)))
                .test_support();
            turn(key, on, el, cx, move |d, t| {
                d.bg(mix(k.raised, k.accent, t)).text_color(mix(k.muted, k.on_accent, t))
            })
        };
        let parts = PARTS.map(|(id, name)| {
            chip(
                id.into(),
                Some(part_icon(id)),
                name.into(),
                f.has(id),
                Rc::new(move |f| float::flip(&mut f.parts, id)),
            )
        });
        let whose: Vec<_> = float::WHOSE
            .into_iter()
            .map(|id| {
                let (i, name) = match id {
                    "there" => (IconName::Smartphone, their("The phone", cx)),
                    "worn" => (IconName::Headphones, "Its earbuds".into()),
                    _ => (own_icon(cx), "This PC".into()),
                };
                let on = f.whose.iter().any(|w| w == id);
                let set: Set = Rc::new(move |f| float::flip(&mut f.whose, id));
                chip(format!("whose-{id}"), Some(i), name, on, set)
            })
            .collect();
        let quick: Vec<_> = float::presets(config(cx))
            .into_iter()
            .map(|(id, name)| {
                let on = f.quick.contains(&id);
                let key = format!("quick-{id}");
                chip(
                    key,
                    Some(preset_icon(&id)),
                    name.into(),
                    on,
                    Rc::new(move |f| float::flip(&mut f.quick, &id)),
                )
            })
            .collect();
        let several =
            |i: IconName, name: &'static str, help: &'static str, all: Vec<AnyElement>| {
                v_flex()
                    .gap_2()
                    .child(h_flex().gap_3().child(icon(i).size(rems(1.05)).text_color(k.muted)).child(
                        v_flex().child(div().text_sm().child(name)).when(!help.is_empty(), |d| {
                            d.child(div().text_xs().text_color(k.muted).child(help))
                        }),
                    ))
                    .child(h_flex().flex_wrap().gap_2().children(all))
            };
        let usual = float::Float::default();
        let lv = level(cx);
        let rows = v_flex()
            .gap_3()
            .child(row(
                IconName::MapPin,
                "Place",
                "On the screen of the window in front",
                places("float-place", f.place, |l, at| l.float.place = at, cx),
                cx,
            ))
            .child(row(
                IconName::Scaling,
                "Size",
                format!("{:.0} %", f.size * 100.),
                measure("float-size", &self.float_size, f.size, usual.size, cx),
                cx,
            ))
            .when(lv >= Level::More, |d| {
                d.child(several(IconName::ListChecks, "Also show", "", parts.into()))
                    .when(f.has("battery"), |d| {
                        let rows = v_flex()
                            .gap_3()
                            .child(several(IconName::BatteryMedium, "Batteries of", "", whose))
                            .child(row(
                                IconName::BatteryCharging,
                                "Battery as",
                                "",
                                segmented(
                                    "float-cells",
                                    float::CELLS.map(|(c, n)| {
                                        let i = match c {
                                            float::Cells::Both => IconName::BatteryCharging,
                                            float::Cells::Percent => IconName::Percent,
                                            float::Cells::Icon => IconName::BatteryMedium,
                                        };
                                        faced((c, i, n))
                                    }),
                                    f.cells,
                                    cx,
                                    |v, _, cx| edit_look(cx, |l| l.float.cells = v),
                                ),
                                cx,
                            ));
                        d.child(reveal("float-battery", rows, cx))
                    })
                    .child(several(
                        IconName::Zap,
                        "Quick presets",
                        "Go through these with the shortcut Next preset, also in a game",
                        quick,
                    ))
                    .child(row(
                        IconName::MousePointerClick,
                        "Click it for the next preset",
                        "Off: clicks go to what is below",
                        switch("float-clicks", f.clicks, |v, _, cx| edit_look(cx, |l| l.float.clicks = v)),
                        cx,
                    ))
                    .child(row(
                        IconName::Palette,
                        "Colour",
                        "",
                        segmented(
                            "float-tint",
                            TINTS.map(|(t, n)| {
                                let i = match t {
                                    float::Tint::Delay => IconName::Gauge,
                                    float::Tint::Accent => IconName::Palette,
                                    float::Tint::White => IconName::Circle,
                                };
                                faced((t, i, n))
                            }),
                            f.tint,
                            cx,
                            |v, _, cx| edit_look(cx, |l| l.float.tint = v),
                        ),
                        cx,
                    ))
            })
            .when(lv == Level::Power, |d| {
                d.child(row(
                    IconName::Shapes,
                    "Shape",
                    "",
                    segmented(
                        "float-shape",
                        [(false, IconName::Rows3, "Stacked"), (true, IconName::Minus, "One line")].map(faced),
                        f.flat,
                        cx,
                        |v, _, cx| edit_look(cx, |l| l.float.flat = v),
                    ),
                    cx,
                ))
                .child(row(
                    IconName::Contrast,
                    "Dark behind it",
                    format!("{:.0} %", f.back * 100.),
                    measure("float-back", &self.float_back, f.back, usual.back, cx),
                    cx,
                ))
            });
        card("Floating numbers", IconName::Gauge, cx)
            .child(row(
                IconName::PictureInPicture2,
                "Show the delay on top",
                "Over every program, also games. If a game hides it, set that game to borderless",
                switch("float", f.on, |v, _, cx| edit_look(cx, |l| l.float.on = v)),
                cx,
            ))
            .when(f.on, |d| d.child(reveal("float-rows", rows, cx)))
    }

    /// How loud it is now, over everything else, when that changes.
    fn volume_panel(&self, cx: &mut Context<Self>) -> Card {
        let (o, usual) = (look(cx).osd.clone(), osd::Osd::default());
        let lv = level(cx);
        let rows = v_flex()
            .gap_3()
            .child(row(
                IconName::MapPin,
                "Place",
                "On the screen of the window in front",
                places("osd-place", o.place, |l, at| l.osd.place = at, cx),
                cx,
            ))
            .child(row(
                IconName::Scaling,
                "Size",
                format!("{:.0} %", o.size * 100.),
                measure("osd-size", &self.osd_size, o.size, usual.size, cx),
                cx,
            ))
            .when(lv >= Level::More, |d| {
                d.child(row(
                    IconName::Shapes,
                    "Shape",
                    "",
                    segmented(
                        "osd-shape",
                        SHAPES.map(|(s, n)| {
                            let i = match s {
                                osd::Shape::Bar => IconName::RectangleHorizontal,
                                osd::Shape::Tall => IconName::RectangleVertical,
                                osd::Shape::Ring => IconName::Circle,
                            };
                            faced((s, i, n))
                        }),
                        o.shape,
                        cx,
                        |v, _, cx| edit_look(cx, |l| l.osd.shape = v),
                    ),
                    cx,
                ))
                .child(row(
                    IconName::Palette,
                    "Colour",
                    "",
                    segmented(
                        "osd-tint",
                        [(true, IconName::Palette, "Accent"), (false, IconName::Circle, "White")].map(faced),
                        o.accent,
                        cx,
                        |v, _, cx| edit_look(cx, |l| l.osd.accent = v),
                    ),
                    cx,
                ))
            })
            .when(lv == Level::Power, |d| {
                d.when(o.shape != osd::Shape::Tall, |d| {
                    d.child(row(
                        IconName::Tag,
                        "Say whose volume it is",
                        "The name of the device that is turned",
                        switch("osd-name", o.name, |v, _, cx| edit_look(cx, |l| l.osd.name = v)),
                        cx,
                    ))
                })
                .child(row(
                    IconName::Contrast,
                    "Dark behind it",
                    format!("{:.0} %", o.back * 100.),
                    measure("osd-back", &self.osd_back, o.back, usual.back, cx),
                    cx,
                ))
                .child(row(
                    IconName::Timer,
                    "Stays for",
                    format!("{} s", (o.stays * 100.).round() / 100.),
                    measure("osd-stays", &self.osd_stays, o.stays, usual.stays, cx),
                    cx,
                ))
            });
        card("Volume panel", IconName::Volume2, cx)
            .child(row(
                IconName::PictureInPicture2,
                "Show the volume when it changes",
                their("While this computer is quiet and its volume is the phone's. Otherwise Windows shows its own", cx),
                switch("osd", o.on, |v, _, cx| edit_look(cx, |l| l.osd.on = v)),
                cx,
            ))
            .when(o.on, |d| d.child(reveal("osd-rows", rows, cx)))
    }

    /// Keys that work while another program is in front.
    fn shortcuts(&self, cx: &mut Context<Self>) -> Card {
        let k = skin(cx);
        let h = self.hub.read(cx);
        let (pressing, refused) = (h.pressing, h.refused.clone());
        let set = look(cx).keys.clone();
        let rows: Vec<AnyElement> = keys::ACTS
            .into_iter()
            .map(|(act, id, name, help)| {
                let i = match act {
                    keys::Act::Pause => IconName::Pause,
                    keys::Act::Mic => IconName::MicOff,
                    keys::Act::Record => IconName::CircleDot,
                    keys::Act::Float => IconName::Gauge,
                    keys::Act::Preset => IconName::SlidersHorizontal,
                    keys::Act::Window => IconName::AppWindow,
                };
                let now = set.get(id).cloned();
                let help = match &now {
                    _ if pressing == Some(id) => "Esc leaves it as it is",
                    Some(_) if refused.iter().any(|r| r == id) => {
                        "Another program has these keys. Choose others"
                    }
                    _ => help,
                };
                let choose = SharedString::from(format!("keys-{id}"));
                let control = if pressing == Some(id) {
                    div()
                        .id(choose)
                        .track_focus(&self.press)
                        .on_key_down(cx.listener(move |_, e: &KeyDownEvent, _, cx| {
                            cx.stop_propagation();
                            let k = &e.keystroke;
                            if k.key == "escape" {
                                return press_keys(None, cx);
                            }
                            if let Some(new) = keys::of(k) {
                                cx.defer(move |cx| {
                                    edit_look(cx, |l| {
                                        // The same keys cannot do two things.
                                        l.keys.retain(|_, v| *v != new);
                                        l.keys.insert(id.into(), new);
                                    });
                                    press_keys(None, cx);
                                });
                            }
                        }))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(k.accent)
                        .text_sm()
                        .text_color(k.accent)
                        .child("Ctrl, Alt or Win and a key")
                        .into_any_element()
                } else {
                    let label = now.as_deref().map_or("Choose".to_owned(), keys::words);
                    let focus = self.press.clone();
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new(choose).small().icon(icon(IconName::Keyboard)).label(label).on_click(
                                move |_, window, cx| {
                                    press_keys(Some(id), cx);
                                    focus.focus(window, cx);
                                },
                            ),
                        )
                        .when(now.is_some(), |d| {
                            let clear = SharedString::from(format!("no-keys-{id}"));
                            d.child(Button::new(clear).small().ghost().icon(icon(IconName::X)).on_click(
                                move |_, _, cx| {
                                    edit_look(cx, |l| {
                                        l.keys.remove(id);
                                    })
                                },
                            ))
                        })
                        .into_any_element()
                };
                row(i, name, help, control, cx)
            })
            .collect();
        card("Shortcuts", IconName::Keyboard, cx)
            .child(
                div()
                    .text_xs()
                    .text_color(k.muted)
                    .child("They work in every program, also in a game, while zrStream runs."),
            )
            .children(rows)
    }

    // ---- Questions

    fn question(&self, a: &Ask, cx: &App) -> AnyElement {
        let k = skin(cx);
        let id = a.id;
        let answer = move |yes: bool, always: bool| {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                send(cx, Command::Answer { ask: id, yes, always });
            }
        };
        let card = v_flex()
            .w(rems(25.))
            .max_w_full()
            .p_6()
            .gap_3()
            .items_center()
            .rounded(px(28.))
            .bg(k.surface)
            .shadow_lg()
            .child(
                div().p_3().rounded_full().bg(k.accent.opacity(0.18)).text_color(k.accent).child(
                    icon(if a.source.is_some() { IconName::Mic } else { kind_icon(a.kind, false) })
                        .size(rems(1.6)),
                ),
            )
            .map(|d| match &a.code {
                Some(code) => d
                    .child(div().text_lg().font_weight(FontWeight::BOLD).child(format!("Let {} in?", a.name)))
                    .child(
                        div()
                            .text_size(rems(2.2))
                            .font_weight(FontWeight::BOLD)
                            .text_color(k.accent)
                            .child(code.clone()),
                    )
                    .child(div().text_sm().text_center().text_color(k.muted).child(
                        "Say yes only if it shows the same code. You are asked once for each device.",
                    )),
                None => d
                    .child(
                        div()
                            .text_lg()
                            .text_center()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Let {} listen?", a.name)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(k.muted)
                            .child("It wants to hear this computer's microphone."),
                    ),
            })
            .child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .child(
                        Button::new("no").icon(icon(IconName::X)).label("No").on_click(answer(false, false)),
                    )
                    .when(a.source.is_some(), |d| {
                        d.child(
                            Button::new("always")
                                .icon(icon(IconName::CheckCheck))
                                .label("Always")
                                .on_click(answer(true, true)),
                        )
                    })
                    .child(
                        Button::new("yes")
                            .primary()
                            .icon(icon(IconName::Check))
                            .label("Yes")
                            .on_click(answer(true, false)),
                    ),
            );
        self.over(format!("ask-{id}"), div().child(card), cx).into_any_element()
    }
}

/// One of a few things to do, with its number.
fn step(n: usize, text: &str, cx: &App) -> Div {
    let k = skin(cx);
    let number = div()
        .flex()
        .flex_none()
        .size(rems(1.4))
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(k.accent.opacity(0.22))
        .text_color(k.accent)
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .child(n.to_string());
    h_flex()
        .gap_3()
        .items_start()
        .child(number)
        .child(div().flex_1().min_w_0().text_sm().child(their(text, cx)))
}

/// A small screen with six places to click.
fn places(id: &'static str, now: usize, set: fn(&mut hub::Look, usize), cx: &App) -> Div {
    let k = skin(cx);
    let spots = Spots::default();
    let mark = spots.mark(id, Some(now), k.accent, cx).round(px(7.));
    div().p(px(3.)).rounded(px(10.)).bg(k.raised).child(mark).child(v_flex().gap(px(3.)).children(
        (0..2).map(|y| {
            h_flex().gap(px(3.)).children((0..3).map(|x| {
                let at = y * 3 + x;
                div()
                    .id((id, at))
                    .w(rems(2.6))
                    .h(rems(1.5))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(at != now, |d| d.hover(|d| d.bg(k.muted.opacity(0.3))))
                    .child(spots.at(at))
                    .tip(["Top left", "Top", "Top right", "Bottom left", "Bottom", "Bottom right"][at])
                    .on_click(move |_, _, cx| edit_look(cx, |l| set(l, at)))
                    .test_support()
            }))
        }),
    ))
}

/// A slider for how something looks, in hundredths, and before it a way back once it was moved.
fn measure(id: &'static str, s: &Entity<SliderState>, now: f32, usual: f32, cx: &App) -> Div {
    let state = s.clone();
    h_flex()
        .gap_2()
        .child(reset(id, (now - usual).abs() > 1e-3, cx, move |window, cx| {
            state.update(cx, |s, cx| s.set_value(usual * 100., window, cx));
            edit_look(cx, |l| {
                *match id {
                    "float-size" => &mut l.float.size,
                    "float-back" => &mut l.float.back,
                    "osd-size" => &mut l.osd.size,
                    "osd-back" => &mut l.osd.back,
                    _ => &mut l.osd.stays,
                } = usual;
            });
        }))
        .child(div().w(rems(12.)).child(Slider::new(s)))
}

/// Wait for the keys of this shortcut, or for none.
fn press_keys(id: Option<&'static str>, cx: &mut App) {
    hub(cx).update(cx, |h, cx| {
        if h.pressing != id {
            h.pressing = id;
            cx.notify();
        }
    });
}

/// Minutes and seconds.
fn clock(n: u32) -> String {
    format!("{}:{:02}", n / 60, n % 60)
}

/// The mark of the app: two waves, one each way.
pub fn logo(size: f32, cx: &App) -> impl IntoElement + use<> {
    let k = skin(cx);
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let w = f32::from(b.size.width);
            for (y, c) in [(0.36, k.accent), (0.68, k.incoming)] {
                let line_width = w * 0.13;
                let mut p =
                    PathBuilder::stroke(px(line_width)).with_style(PathStyle::Stroke(StrokeOptions {
                        line_width,
                        line_cap: LineCap::Round,
                        ..Default::default()
                    }));
                for i in 0..=20 {
                    let t = i as f32 / 20.;
                    let up = -(t * std::f32::consts::TAU).sin() * w * 0.13;
                    let at = point(b.left() + px(w * (0.08 + 0.84 * t)), b.top() + px(w * y + up));
                    if i == 0 { p.move_to(at) } else { p.line_to(at) }
                }
                if let Ok(path) = p.build() {
                    window.paint_path(path, c);
                }
            }
        },
    )
    .size(rems(size))
    .flex_none()
}

/// The code to scan. Always dark on white, or cameras do not see it.
pub fn qr_code(q: &qrcode::QrCode) -> impl IntoElement + use<> {
    let n = q.width();
    let dark: Vec<bool> = q.to_colors().iter().map(|c| *c == qrcode::Color::Dark).collect();
    div().p_2().rounded(px(12.)).bg(white()).child(
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let side = (f32::from(b.size.width) / n as f32).max(1.);
                for (i, _) in dark.iter().enumerate().filter(|d| *d.1) {
                    let (x, y) = ((i % n) as f32 * side, (i / n) as f32 * side);
                    let at = Bounds::new(
                        point(b.left() + px(x), b.top() + px(y)),
                        size(px(side + 0.3), px(side + 0.3)),
                    );
                    window.paint_quad(fill(at, black()));
                }
            },
        )
        .size(rems(10.)),
    )
}

fn line(b: Bounds<Pixels>, v: &[f32], top: f32, width: f32) -> Option<Path> {
    let mut p = PathBuilder::stroke(px(width));
    for (i, y) in v.iter().enumerate() {
        let x = i as f32 / (v.len() - 1).max(1) as f32;
        let at = point(b.left() + b.size.width * x, b.bottom() - b.size.height * (y / top).clamp(0.02, 1.));
        if i == 0 { p.move_to(at) } else { p.line_to(at) }
    }
    p.build().ok()
}

/// The delay of the last minute.
fn spark(v: Vec<f32>, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let top = v.iter().copied().fold(20f32, f32::max) * 1.25;
            if let Some(p) = line(b, &v, top, 2.) {
                window.paint_path(p, color);
            }
        },
    )
    .size_full()
}

/// How late packets were over time. Lost ones are marks at the bottom.
fn trace(v: Vec<f32>, t: f32, color: Hsla, bad: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let top = v.iter().copied().fold(8f32, f32::max) * 1.1;
            let w = f32::from(b.size.width) / v.len().max(1) as f32;
            for (i, y) in v.iter().enumerate() {
                let x = b.left() + px(i as f32 * w);
                let (tall, c) = if *y < 0. {
                    (b.size.height * t, bad.opacity(0.7))
                } else {
                    (b.size.height * (y / top).clamp(0.03, 1.) * t, color)
                };
                let at = Bounds::new(point(x, b.bottom() - tall), size(px((w * 0.7).max(1.)), tall));
                window.paint_quad(fill(at, c).corner_radii(px(1.5)));
            }
        },
    )
    .size_full()
}

/// The share of all pieces of the test that were there after each bit of `span`, in ms. What
/// was lost never comes, so then it stays below 1.
fn in_time(line: &[f32], span: f32) -> Vec<f32> {
    const STEPS: usize = 48;
    let there = |by: f32| line.iter().filter(|v| (0. ..=by).contains(*v)).count();
    let all = line.len().max(1) as f32;
    (0..=STEPS).map(|i| there(span * i as f32 / STEPS as f32) as f32 / all).collect()
}

/// Lines that climb from none to all, drawn up to `t`.
fn climb(lines: [(Vec<f32>, Hsla); 2], t: f32, grid: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            for y in [0., 0.5, 1.] {
                let at = point(b.left(), b.top() + (b.size.height - px(1.)) * y);
                window.paint_quad(fill(Bounds::new(at, size(b.size.width, px(1.))), grid.opacity(0.6)));
            }
            let mask =
                Bounds::new(b.origin - point(px(0.), px(2.)), size(b.size.width * t, b.size.height + px(4.)));
            window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                for (v, c) in &lines {
                    if let Some(p) = line(b, v, 1., 2.) {
                        window.paint_path(p, *c);
                    }
                }
            });
        },
    )
    .size_full()
}

/// A score as a ring that fills up.
fn ring(share: f32, color: Hsla, rest: Hsla, score: u32) -> impl IntoElement {
    div()
        .relative()
        .size(rems(6.5))
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let r = f32::from(b.size.width) / 2. - 7.;
                    for (share, c) in [(1., rest), (share.clamp(0.01, 1.), color)] {
                        let mut p =
                            PathBuilder::stroke(px(10.)).with_style(PathStyle::Stroke(StrokeOptions {
                                line_width: 10.,
                                line_cap: LineCap::Round,
                                ..Default::default()
                            }));
                        const N: usize = 72;
                        for i in 0..=N {
                            let a = i as f32 / N as f32 * share * std::f32::consts::TAU;
                            let c = b.center();
                            let at = point(c.x + px(a.sin() * r), c.y - px(a.cos() * r));
                            if i == 0 { p.move_to(at) } else { p.line_to(at) }
                        }
                        if let Ok(p) = p.build() {
                            window.paint_path(p, c);
                        }
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(rems(1.8))
                .font_weight(FontWeight::BOLD)
                .child(score.to_string()),
        )
}

/// Choose a speaker or microphone from a menu.
#[allow(clippy::too_many_arguments)]
fn device_row(
    i: IconName,
    name: impl Into<SharedString>,
    help: impl Into<SharedString>,
    id: &'static str,
    all: &[Device],
    now: &Option<String>,
    cx: &App,
    set: fn(&mut zrstream_core::store::Config, Option<String>),
) -> AnyElement {
    use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
    let all = all.to_vec();
    let own = all.iter().find(|d| d.default).map(|d| d.name.clone());
    // Not a speaker at all, see apps.rs.
    let programs = id == "capture" && cfg!(windows);
    let own = if programs { Some("All programs".to_owned()) } else { own.map(|n| format!("{n} (system)")) };
    let label = now.clone().unwrap_or_else(|| own.unwrap_or("The system's".into()));
    let now = now.clone();
    let button = Button::new(id).small().label(label).dropdown_menu(move |mut m, _, _| {
        let item = |label: String, v: Option<String>, on: bool| {
            PopupMenuItem::new(label).checked(on).on_click(move |_, _, cx| {
                let v = v.clone();
                edit(cx, |c| set(c, v))
            })
        };
        m = m.item(item(
            if programs { "All programs" } else { "What the system uses" }.into(),
            None,
            now.is_none(),
        ));
        for d in &all {
            let label = if d.cable { format!("{} · virtual cable", d.name) } else { d.name.clone() };
            m = m.item(item(label, Some(d.id.clone()), now.as_ref() == Some(&d.id)));
        }
        m
    });
    row(i, name, help, div().max_w(rems(18.)).child(button), cx)
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = skin(cx);
        window.set_rem_size(px(16. * look(cx).scale));
        let scene = scene(cx);
        if (self.turned.0, self.turned.1) != (self.page, scene.opened) {
            self.turned = (self.page, scene.opened, Instant::now());
        }
        let (view, seen) = (window.viewport_size(), look(cx).seen_welcome);
        let wide = view.width / window.rem_size();
        let room = Room::of(wide, self.page == Page::Home, look(cx).pane);
        // The pane slides. In a window of another size it is where it belongs at once.
        let to = room.aside as u8 as f32;
        let stays = self.pane.1 == view && look(cx).animations;
        self.pane = (if stays { self.pane.0.towards(to) } else { Going::at(to) }, view);
        let (pane, moving) = self.pane.0.now();
        if moving {
            window.request_animation_frame();
        }
        self.room = room.fit(wide, pane);
        // Out of the way once something is connected, and back when nothing is.
        let alone = !self.hub.read(cx).snap.devices.iter().any(|d| d.linked);
        self.more &= !alone;
        let to = (alone || self.more) as u8 as f32;
        self.connect = if look(cx).animations { self.connect.towards(to) } else { Going::at(to) };
        if self.connect.now().1 {
            window.request_animation_frame();
        }
        let room = self.room;
        self.stage.update(cx, |s, _| {
            let pad = if room.narrow { 1.5 } else { 2.5 };
            s.room = if seen { room.page - pad } else { (room.page + 3.).min(56.) - pad };
        });
        let ask = self.hub.read(cx).snap.asks.first().cloned();
        let page = match self.page {
            Page::Home => self.home(window, cx),
            Page::Sound => self.sound(window, cx),
            Page::Quality => self.quality(window, cx),
            Page::Test => self.test(window, cx),
            Page::Settings => self.settings(window, cx),
        };
        let key = SharedString::from(format!("{:?}", self.page));
        let naming = self.renaming.is_some().then(|| self.name_card(cx));
        // Opened again it is new, and comes in anew.
        let shown = SharedString::from(format!("{key}-{}", scene.opened));
        let opened = |what: &str| SharedString::from(format!("{what}-{}", scene.opened));
        let bar = div().flex_none().child(self.title_bar(cx));
        let bar = arrive(opened("bar"), bar, 0., Point::default(), cx);
        if !look(cx).seen_welcome {
            let welcome = div().flex_1().min_h_0().child(self.welcome(cx));
            let all = v_flex().size_full().child(bar).child(arrive(
                opened("welcome"),
                welcome,
                0.03,
                point(px(0.), px(18.)),
                cx,
            ));
            return v_flex()
                .relative()
                .size_full()
                .bg(k.backdrop())
                .text_color(k.text)
                .font_family(UI_FONT)
                .child(all.when(scene.away, |d| d.opacity(0.)))
                .children(ask.map(|a| self.question(&a, cx)));
        }
        let side = point(px(-18.), px(0.));
        let rail = arrive(opened("rail"), div().flex_none().child(self.rail(cx)), 0., side, cx);
        let devices = (pane > 0.).then(|| {
            let el = self.devices(true, cx);
            div()
                .flex_none()
                .h_full()
                .overflow_hidden()
                .w(rems(PANE * pane))
                // Its gap goes with it.
                .mr(rems(GAP * (pane - 1.)))
                .child(
                    div()
                        .relative()
                        .left(rems(PANE * (pane - 1.)))
                        .w(rems(PANE))
                        .h_full()
                        .opacity(pane)
                        .child(arrive(opened("devices"), div().h_full().child(el), 0.05, side, cx)),
                )
        });
        let page = div().id(shown).w_full().max_w(rems(room.page)).mx_auto().child(page);
        let all = if room.narrow {
            v_flex()
                .size_full()
                .child(bar)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .px_3()
                        .pb_3()
                        .child(div().id(key).size_full().overflow_y_scroll().child(page)),
                )
                .child(div().px_3().pb_2().child(rail))
        } else {
            v_flex().size_full().child(bar).child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .gap(rems(GAP))
                    .px_3()
                    .pb_3()
                    .child(rail)
                    .children(devices)
                    .child(div().id(key).flex_1().min_w_0().h_full().overflow_y_scroll().child(page)),
            )
        };
        v_flex()
            .relative()
            .size_full()
            .bg(k.backdrop())
            .text_color(k.text)
            .font_family(UI_FONT)
            .child(all.when(scene.away, |d| d.opacity(0.)))
            .children(naming)
            .children(ask.map(|a| self.question(&a, cx)))
    }
}
