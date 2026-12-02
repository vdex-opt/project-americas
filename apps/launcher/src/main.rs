//! A desktop launcher front end for the native runtime.
//!
//! Shows the game library down the left, a key-art hero with a Play button, a
//! mod-menu importer, and a scrollable settings page whose Advanced section
//! mirrors the in-game F1 menu. Play starts `victory` (the sibling
//! `victory.exe`, or `cargo run -p victory` in a dev tree).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use serde::{Deserialize, Serialize};
use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Layout, Mesh, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, UiBuilder, Vec2, pos2, vec2,
};

const BG: Color32 = Color32::from_rgb(8, 9, 11);
const SIDEBAR: Color32 = Color32::from_rgb(14, 15, 19);
const SIDEBAR_SEL: Color32 = Color32::from_rgb(30, 32, 40);
const PANEL: Color32 = Color32::from_rgb(25, 27, 33);
const HAIRLINE: Color32 = Color32::from_rgb(38, 40, 48);
const TEXT: Color32 = Color32::from_rgb(242, 243, 246);
const MUTED: Color32 = Color32::from_rgb(140, 143, 152);
const RSTAR_YELLOW: Color32 = Color32::from_rgb(252, 185, 30);
/// GTA VI-flavoured pink accent (nav underline, toggles, highlights).
const ACCENT: Color32 = Color32::from_rgb(236, 72, 150);
/// Aspect ratio of the 16:9 key-art images.
const HERO_IA: f32 = 2000.0 / 1116.0;
/// The title executable `victory play` loads (`apps/victory/src/play.rs`).
const GAME_EXE: &str = "game_scarlett_master.exe";
/// Which `victory` build PLAY launches (index into this list is persisted).
const BUILDS: &[&str] = &["Release", "Diagnostics", "Release + mimalloc"];

const STORY: &str = "Jason and Lucia have always known the deck is stacked against them. But when an easy score goes wrong, they find themselves on the darkest side of the sunniest place in America, in the middle of a criminal conspiracy stretching across the state of Leonida \u{2014} forced to rely on each other more than ever if they want to make it out alive.";

/// The Advanced group mirrors the in-game F1 menu verbatim
/// (`crates/victory-gpu/src/host/menu.rs`, `const ITEMS`): label, the env var
/// the runtime reads, and the `(value, display)` pairs in menu order. The first
/// value is the default. Writing `var=value` into `victory-settings.txt` is
/// exactly what the F1 menu does, and `victory play` applies it at every start.
type OptList = &'static [(&'static str, &'static str)];
// The F1 menu minus the five options surfaced in the GRAPHICS group
// (VICTORY_MENU_DLSS, VICTORY_DLSS_PRESET, VICTORY_MENU_FRAMEGEN,
// VICTORY_MENU_CONSOLE, VICTORY_BVH_BUILDER) — nothing shown twice. 27 rows.
const ADV_ITEMS: &[(&str, &str, OptList)] = &[
    ("FRAME GEN TYPE", "VICTORY_MENU_FG_TYPE", &[("auto", "AUTO"), ("dlss", "DLSS"), ("fsr", "FSR 3 (OLDER CARDS)")]),
    ("MFG UNLOCKER (MOD, RTX 20/30)", "VICTORY_MFG_UNLOCKER", &[("", "OFF"), ("1", "ON")]),
    ("FRAME RATE CAP", "VICTORY_MENU_FPS", &[("1000", "NONE"), ("120", "120"), ("60", "60"), ("30", "30 (THE GAME)")]),
    ("FPS AT THE TOP", "VICTORY_FPS_LINE", &[("1", "ON"), ("0", "OFF")]),
    ("STATS PANEL (F3)", "VICTORY_PANEL", &[("0", "OFF"), ("1", "ON")]),
    ("FULLSCREEN (NO BORDER)", "VICTORY_FULLSCREEN", &[("", "OFF"), ("1", "ON")]),
    ("MOUSE CAPTURE", "VICTORY_MOUSE_CAPTURE", &[("", "OFF"), ("1", "ON")]),
    ("ENGLISH KEYBOARD", "VICTORY_IME_ENGLISH", &[("", "OFF"), ("1", "ON")]),
    ("SERIES X PICTURE", "VICTORY_MENU_RES", &[("1440", "2560X1440"), ("1080to1440", "1080P TO 1440P"), ("4k", "3840X2160")]),
    ("SERIES S PICTURE", "VICTORY_MENU_S_RES", &[("1080", "1920X1080 (DLAA)"), ("720", "1280X720 (GAME)"), ("626", "1113X626"), ("540", "960X540 (FASTEST)")]),
    ("LIGHT ESTIMATE", "VICTORY_AMBIENT", &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "OFF")]),
    ("REFLECTION ESTIMATE", "VICTORY_AMBIENT_SPECULAR", &[("1", "ON"), ("", "OFF")]),
    ("FOG CAP", "VICTORY_AMBIENT_AIR", &[("1.5", "1.5"), ("1", "1"), ("2", "2"), ("", "NONE")]),
    ("WATER LIGHT", "VICTORY_WATER_LIGHT", &[("", "ON"), ("0", "OFF")]),
    ("HEAT HAZE AND DECAL DEFRAG", "VICTORY_LEAVE_OUT", &[("02384a60fda6f2d0,731a39171b568298", "LEFT OUT"), ("", "RUN (SLOWER)")]),
    ("EARLY DEPTH TEST", "VICTORY_EARLY_DEPTH", &[("1", "ON"), ("", "OFF")]),
    ("SKIP BIG COPY-BACKS", "VICTORY_WC_NO_BACK", &[("1", "ON"), ("", "OFF")]),
    ("SOFT VIEWS (NO CUT FREEZES)", "VICTORY_SOFT_VIEWS", &[("copies", "ON"), ("", "OFF")]),
    ("TEXTURE NO WAIT", "VICTORY_TEXTURE_NO_WAIT", &[("1", "ON"), ("", "OFF")]),
    ("RELAY (SPEED, TRIANGLES)", "VICTORY_RELAY", &[("2", "2"), ("1", "1"), ("0", "0 OFF")]),
    ("CARD STEPS", "VICTORY_CARD_STEPS", &[("2", "2"), ("1", "1"), ("0", "0 OFF")]),
    ("INDIRECT BATCH", "VICTORY_INDIRECT_BATCH", &[("2", "2"), ("1", "1"), ("0", "0 OFF")]),
    ("CARD COMPARES FROM (KB)", "VICTORY_CARD_BUFFERS_MIN_KB", &[("64", "64"), ("1024", "1024")]),
    ("CONSTANTS HEAP IN PLACE", "VICTORY_PORT_CONSTANTS", &[("", "OFF"), ("1", "ON")]),
    ("THIN LISTS (HEADS MAY BE MISSING)", "VICTORY_THIN", &[("1", "ON"), ("", "OFF")]),
    ("JOIN PARTS", "VICTORY_JOIN_PARTS", &[("8", "8"), ("", "1 (OFF)")]),
    ("ASYNC SUBMIT (FRAME GEN WITHOUT THIN)", "VICTORY_ASYNC_SUBMIT", &[("", "OFF"), ("1", "ON")]),
];

/// Heavier display family (loaded from a system bold font); falls back to the
/// proportional family.
fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

fn applogo() -> egui::ImageSource<'static> {
    egui::include_image!("../assets/applogo.jpg")
}

fn gameicon() -> egui::ImageSource<'static> {
    egui::include_image!("../assets/gameicon.webp")
}

/// The window/taskbar icon (AR logo), decoded + resized to 256x256 RGBA.
fn load_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/applogo.jpg")).ok()?;
    let rgba = img.resize_exact(256, 256, image::imageops::FilterType::Triangle).to_rgba8();
    Some(egui::IconData { rgba: rgba.into_raw(), width: 256, height: 256 })
}

/// Install a clean UI font + bold display font from the Windows font folder.
fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let read = |p: &str| std::fs::read(p).ok();

    let ui_face = read(r"C:\Windows\Fonts\segoeui.ttf").or_else(|| read(r"C:\Windows\Fonts\arial.ttf"));
    if let Some(bytes) = ui_face {
        defs.font_data.insert("ui".into(), Arc::new(egui::FontData::from_owned(bytes)));
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
    }

    let bold = read(r"C:\Windows\Fonts\segoeuib.ttf")
        .or_else(|| read(r"C:\Windows\Fonts\seguisb.ttf"))
        .or_else(|| read(r"C:\Windows\Fonts\arialbd.ttf"));
    let mut strong_stack = Vec::new();
    if let Some(bytes) = bold {
        defs.font_data.insert("strong".into(), Arc::new(egui::FontData::from_owned(bytes)));
        strong_stack.push("strong".to_owned());
    }
    strong_stack.extend(defs.families[&FontFamily::Proportional].clone());
    defs.families.insert(FontFamily::Name("strong".into()), strong_stack);

    ctx.set_fonts(defs);
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 680.0])
        .with_min_inner_size([980.0, 560.0])
        .with_decorations(false)
        .with_transparent(false)
        .with_title("Project Americas");
    // Taskbar / title-bar icon: the AR logo (skipped if it can't be decoded).
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "americas-launcher",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(Launcher::new()))
        }),
    )
}

/// A library entry.
struct Game {
    title: &'static str,
    accent: Color32,
}

/// An on/off setting row.
struct Toggle {
    label: &'static str,
    help: &'static str,
    on: bool,
}

/// A pick-one setting row.
struct Choice {
    label: &'static str,
    help: &'static str,
    options: &'static [&'static str],
    idx: usize,
}

/// One mirrored F1-menu entry.
struct AdvItem {
    label: &'static str,
    var: &'static str,
    options: OptList,
    idx: usize,
}

/// A mod imported by the user.
#[derive(Clone, Serialize, Deserialize)]
struct InstalledMod {
    name: String,
    path: String,
    on: bool,
    /// The proxy-DLL slot beside victory.exe this mod occupies, if enabled.
    #[serde(default)]
    slot: Option<String>,
}

/// Proxy-DLL names the runtime loads beside victory.exe, in priority order
/// (`apps/victory/src/play.rs::mod_dlls`). A mod menu is enabled by dropping
/// its DLL in beside the exe under one of these names.
const PROXY_SLOTS: [&str; 7] = ["winmm.dll", "version.dll", "dxgi.dll", "d3d12.dll", "xinput1_4.dll", "dinput8.dll", "winhttp.dll"];

/// Built-in single-player perks (label, cheats.toml key, help). No runtime hook
/// exists yet, so these are STAGED: written to `cheats.toml` for a trainer DLL.
const PERKS: &[(&str, &str, &str)] = &[
    ("Extra starting cash", "extra_starting_cash", "Begin with a large bankroll."),
    ("God mode", "god_mode", "Take no health damage."),
    ("Infinite ammo", "infinite_ammo", "Weapons never run dry."),
    ("Never wanted", "never_wanted", "Police never pursue you."),
    ("Super jump", "super_jump", "Leap far higher than normal."),
    ("Fast sprint", "fast_sprint", "Run much faster on foot."),
    ("All weapons unlocked", "all_weapons", "Every weapon available from the start."),
    ("Spawn any vehicle", "spawn_vehicle", "Summon any vehicle on demand."),
    ("Slow-mo aim", "slow_mo_aim", "Time slows while you aim."),
    ("No fall damage", "no_fall_damage", "Falls never hurt."),
];

/// The persisted launcher state (`americas-launcher.toml`).
#[derive(Default, Serialize, Deserialize)]
struct LauncherConfig {
    #[serde(default)]
    settings: Vec<bool>,
    #[serde(default)]
    choices: Vec<usize>,
    #[serde(default)]
    advanced: Vec<usize>,
    #[serde(default)]
    tweaks: Vec<bool>,
    #[serde(default)]
    dump_dir: String,
    #[serde(default)]
    exe_path: String,
    #[serde(default)]
    mods: Vec<InstalledMod>,
    #[serde(default)]
    perks: Vec<bool>,
    #[serde(default)]
    build: usize,
}

struct Launcher {
    games: Vec<Game>,
    selected: usize,
    heroes: Vec<egui::ImageSource<'static>>,
    hero_idx: usize,
    hero_since: f64,
    /// Which top-nav tab is shown: 0 Games, 1 Mods, 2 Settings.
    tab: usize,
    last_tab: usize,
    tab_fade: f32,
    sidebar_collapsed: bool,
    settings: Vec<Toggle>,
    choices: Vec<Choice>,
    advanced: Vec<AdvItem>,
    advanced_open: bool,
    mods: Vec<Toggle>,
    perks: Vec<Toggle>,
    installed_mods: Vec<InstalledMod>,
    dump_dir: String,
    exe_path: String,
    build_idx: usize,
    status: Option<(String, bool)>,
    /// What the last press of "Recommended" found and why it chose as it did.
    rec_notes: Vec<String>,
    config_path: PathBuf,
    last_saved: String,
}

impl Launcher {
    fn new() -> Self {
        let games = vec![Game { title: "Grand Theft Auto VI", accent: ACCENT }];
        let heroes = vec![
            egui::include_image!("../assets/art38.jpg"),
            egui::include_image!("../assets/art39.jpg"),
            egui::include_image!("../assets/art40.jpg"),
            egui::include_image!("../assets/art41.jpg"),
            egui::include_image!("../assets/art42.jpg"),
            egui::include_image!("../assets/art43.jpg"),
        ];
        // GRAPHICS toggles: index 0 Ray tracing, index 1 Preload. DLSS / frame
        // gen / console are the choice pickers below.
        // GRAPHICS: the only toggle left is Preload; everything else is a choice.
        let settings = vec![Toggle { label: "Preload shaders on launch", help: "Translate every shader before the title starts.", on: false }];
        // GRAPHICS choices, in render order: 0 Ray tracing, 1 DLSS mode,
        // 2 DLSS model, 3 Frame generation, 4 Console model.
        let choices = vec![
            Choice { label: "Ray tracing", help: "Hardware DXR, the software light estimate, or off.", options: &["Off", "Software", "Hardware"], idx: 2 },
            // Balanced by default (foxhound v0.8.2; "Recommended" picks by card memory).
            Choice { label: "DLSS mode", help: "Super-resolution quality preset.", options: &["Off", "Quality", "Balanced", "Performance"], idx: 2 },
            Choice { label: "DLSS model", help: "DLSS preset model (K is the title's tuning).", options: &["Default", "K", "J", "M", "L"], idx: 0 },
            Choice { label: "Frame generation", help: "DLSS / FSR 3 generated frames.", options: &["Off", "2\u{00d7}", "3\u{00d7}", "4\u{00d7}"], idx: 0 },
            Choice { label: "Console model", help: "Device the title is told it runs on.", options: &["Series X", "Series S"], idx: 0 },
        ];
        let advanced = ADV_ITEMS.iter().map(|(label, var, options)| AdvItem { label, var, options, idx: 0 }).collect();
        let mods = vec![
            Toggle { label: "No intro videos", help: "Skip the startup logos.", on: true },
            Toggle { label: "Native camera tweaks", help: "Wider FOV and smoother follow camera.", on: false },
            Toggle { label: "Console unlock", help: "Enable the developer console (F8).", on: false },
        ];
        let perks = PERKS.iter().map(|(l, _, h)| Toggle { label: l, help: h, on: false }).collect();

        let tab = match std::env::var("LAUNCHER_TAB").as_deref() {
            Ok("mods") => 1,
            Ok("settings") => 2,
            _ => 0,
        };
        let sidebar_collapsed = std::env::var_os("LAUNCHER_COLLAPSED").is_some();
        let advanced_open = std::env::var_os("LAUNCHER_ADV").is_some();
        let mut me = Self {
            games,
            selected: 0,
            heroes,
            hero_idx: 0,
            hero_since: -2.0,
            tab,
            last_tab: tab,
            tab_fade: 1.0,
            sidebar_collapsed,
            settings,
            choices,
            advanced,
            advanced_open,
            mods,
            perks,
            installed_mods: Vec::new(),
            dump_dir: String::new(),
            exe_path: String::new(),
            build_idx: 0,
            status: None,
            rec_notes: Vec::new(),
            config_path: config_file_path(),
            last_saved: String::new(),
        };
        // Restore persisted state, if any (ignore a missing/corrupt file).
        if let Ok(text) = std::fs::read_to_string(&me.config_path) {
            if let Ok(cfg) = toml::from_str::<LauncherConfig>(&text) {
                me.apply_config(cfg);
            }
        }
        me.last_saved = toml::to_string(&me.to_config()).unwrap_or_default();
        // Persist defaults on first run so the file exists.
        if !me.config_path.exists() {
            if let Some(dir) = me.config_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&me.config_path, &me.last_saved);
        }
        // Debug hook: dump the resolved launch plan + mod/cheat state so it can
        // be inspected headless. Never writes victory-settings.txt.
        if std::env::var_os("LAUNCHER_DUMP_ENV").is_some() {
            me.sync_mods();
            me.write_cheats();
            let plan = me.plan_launch();
            let mut out = String::new();
            out.push_str(&format!("program: {}\n", plan.program));
            out.push_str(&format!("args: {:?}\n", plan.args));
            out.push_str(&format!("env: {:?}\n", plan.env));
            out.push_str(&format!("cwd: {:?}\n", plan.cwd));
            out.push_str(&format!("# sibling victory.exe dir: {:?}\n", victory_sibling_dir()));
            for m in &me.installed_mods {
                out.push_str(&format!("# mod {} on={} slot={:?}\n", m.name, m.on, m.slot));
            }
            let _ = std::fs::write(me.config_path.with_file_name("americas-launcher.debug.txt"), out);
        }
        me
    }

    /// Snapshot the user-settable state for persistence.
    fn to_config(&self) -> LauncherConfig {
        LauncherConfig {
            settings: self.settings.iter().map(|t| t.on).collect(),
            choices: self.choices.iter().map(|c| c.idx).collect(),
            advanced: self.advanced.iter().map(|a| a.idx).collect(),
            tweaks: self.mods.iter().map(|t| t.on).collect(),
            dump_dir: self.dump_dir.clone(),
            exe_path: self.exe_path.clone(),
            mods: self.installed_mods.clone(),
            perks: self.perks.iter().map(|t| t.on).collect(),
            build: self.build_idx,
        }
    }

    /// Apply a loaded config over the defaults, migrating the pre-rework layout
    /// (`settings = [ray_tracing_bool, preload]`, 4 choices) to the current one
    /// (`settings = [preload]`, 5 choices with Ray tracing as choice 0).
    fn apply_config(&mut self, c: LauncherConfig) {
        if c.choices.len() == self.choices.len() {
            // Current layout.
            for (t, v) in self.settings.iter_mut().zip(c.settings) {
                t.on = v;
            }
            for (ch, v) in self.choices.iter_mut().zip(c.choices) {
                ch.idx = v.min(ch.options.len().saturating_sub(1));
            }
        } else {
            // Old layout: RT was settings[0] (bool), Preload settings[1];
            // choices were [DLSS mode, DLSS model, Frame gen, Console].
            // RT on -> Hardware (2), off -> Software (1).
            self.choices[0].idx = if c.settings.first().copied().unwrap_or(true) { 2 } else { 1 };
            for (ch, v) in self.choices[1..].iter_mut().zip(c.choices) {
                ch.idx = v.min(ch.options.len().saturating_sub(1));
            }
            self.settings[0].on = c.settings.get(1).copied().unwrap_or(false);
        }
        for (a, v) in self.advanced.iter_mut().zip(c.advanced) {
            a.idx = v.min(a.options.len().saturating_sub(1));
        }
        for (t, v) in self.mods.iter_mut().zip(c.tweaks) {
            t.on = v;
        }
        for (t, v) in self.perks.iter_mut().zip(c.perks) {
            t.on = v;
        }
        self.dump_dir = c.dump_dir;
        self.exe_path = c.exe_path;
        self.installed_mods = c.mods;
        self.build_idx = c.build.min(BUILDS.len() - 1);
    }

    /// Write the config file when anything changed. Never panics on failure.
    fn autosave(&mut self) {
        let now = toml::to_string(&self.to_config()).unwrap_or_default();
        if now != self.last_saved {
            if let Some(dir) = self.config_path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match std::fs::write(&self.config_path, &now) {
                Ok(()) => self.last_saved = now,
                Err(e) => self.status = Some((format!("Could not save settings: {e}"), false)),
            }
        }
    }
}

impl eframe::App for Launcher {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    // Don't carry egui memory (e.g. scroll offset) across runs.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        {
            static ROUND: std::sync::Once = std::sync::Once::new();
            ROUND.call_once(round_window_corners);
        }

        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BG;
        visuals.extreme_bg_color = Color32::from_rgb(13, 14, 18);
        visuals.selection.bg_fill = Color32::from_rgb(120, 40, 80);
        visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        ctx.set_visuals(visuals);

        let target = if self.sidebar_collapsed { 56.0 } else { 258.0 };
        let w = ctx.animate_value_with_time(Id::new("sidebar_w"), target, 0.16);
        egui::SidePanel::left("sidebar")
            .exact_width(w)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(SIDEBAR))
            .show(ctx, |ui| self.sidebar(ui, w < 150.0));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| self.center(ctx, ui));

        self.autosave();
    }
}

impl Launcher {
    fn sidebar(&mut self, ui: &mut egui::Ui, collapsed: bool) {
        let pr = ui.max_rect();

        if collapsed {
            let cx = pr.center().x;
            let eb = Rect::from_center_size(pos2(cx, pr.top() + 36.0), vec2(30.0, 26.0));
            let er = ui.interact(eb, ui.id().with("expand"), Sense::click());
            if er.hovered() {
                ui.painter().rect_filled(eb, CornerRadius::same(6), Color32::from_white_alpha(20));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            icon_collapse(ui.painter(), Rect::from_center_size(eb.center(), vec2(18.0, 16.0)), if er.hovered() { TEXT } else { MUTED });
            if er.clicked() {
                self.sidebar_collapsed = false;
            }
            let lr = Rect::from_center_size(pos2(cx, pr.top() + 94.0), vec2(38.0, 38.0));
            egui::Image::new(applogo()).corner_radius(10).fit_to_exact_size(lr.size()).paint_at(ui, lr);
            let gt = Rect::from_center_size(pos2(cx, pr.top() + 150.0), vec2(40.0, 34.0));
            let gr = ui.interact(gt, ui.id().with("railgame"), Sense::click());
            if gr.hovered() {
                ui.painter().rect_filled(gt, CornerRadius::same(8), Color32::from_white_alpha(14));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let ib = Rect::from_center_size(gt.center(), vec2(34.0, 22.0));
            egui::Image::new(gameicon()).maintain_aspect_ratio(true).fit_to_exact_size(ib.size()).paint_at(ui, ib);
            if gr.clicked() {
                self.tab = 0;
            }
            return;
        }

        // Expanded header: app logo + wordmark + collapse button.
        let lr = Rect::from_min_size(pos2(pr.left() + 20.0, pr.top() + 22.0), vec2(44.0, 44.0));
        egui::Image::new(applogo()).corner_radius(11).fit_to_exact_size(lr.size()).paint_at(ui, lr);
        ui.painter().text(pos2(lr.right() + 12.0, lr.center().y - 9.0), Align2::LEFT_CENTER, "PROJECT", strong(16.0), TEXT);
        ui.painter().text(pos2(lr.right() + 12.0, lr.center().y + 9.0), Align2::LEFT_CENTER, "AMERICAS", FontId::proportional(12.0), MUTED);
        let cb = Rect::from_min_size(pos2(pr.right() - 40.0, pr.top() + 32.0), vec2(28.0, 24.0));
        let cr = ui.interact(cb, ui.id().with("collapse"), Sense::click());
        if cr.hovered() {
            ui.painter().rect_filled(cb, CornerRadius::same(6), Color32::from_white_alpha(20));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        icon_collapse(ui.painter(), Rect::from_center_size(cb.center(), vec2(18.0, 16.0)), if cr.hovered() { TEXT } else { MUTED });
        if cr.clicked() {
            self.sidebar_collapsed = true;
        }

        ui.add_space(92.0);
        section_label(ui, "MY LIBRARY");
        let mut clicked = None;
        let titles: Vec<&'static str> = self.games.iter().map(|g| g.title).collect();
        for (i, title) in titles.iter().enumerate() {
            if library_row(ui, gameicon(), title, i == self.selected && self.tab == 0).clicked() {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            self.selected = i;
            self.tab = 0;
            self.status = None;
        }
    }

    fn center(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();

        // Tab-change fade.
        if self.tab != self.last_tab {
            self.tab_fade = 0.0;
            self.last_tab = self.tab;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        self.tab_fade = (self.tab_fade + dt / 0.22).min(1.0);
        let fade = self.tab_fade;

        if self.tab == 0 {
            // Crossfading key-art slideshow.
            let now = ui.input(|i| i.time);
            let n = self.heroes.len();
            if now - self.hero_since > 7.0 {
                self.hero_idx = (self.hero_idx + 1) % n;
                self.hero_since = now;
            }
            let cf = ((now - self.hero_since) as f32 / 1.0).clamp(0.0, 1.0);
            let prev = (self.hero_idx + n - 1) % n;
            cover_image(ui, self.heroes[prev].clone(), full, HERO_IA, 255);
            cover_image(ui, self.heroes[self.hero_idx].clone(), full, HERO_IA, (cf * 255.0) as u8);
            hgrad(ui.painter(), full, Color32::from_black_alpha(205), Color32::from_black_alpha(0));
            vgrad(ui.painter(), Rect::from_min_max(pos2(full.left(), full.bottom() - 300.0), full.max), Color32::from_black_alpha(0), Color32::from_black_alpha(232));
            self.games_view(ui, full);
            if cf < 1.0 {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64((7.0 - (now - self.hero_since)).max(0.05)));
            }
        } else {
            ui.painter().rect_filled(full, CornerRadius::ZERO, BG);
            // Scroll area spans the FULL width so its bar sits at the window edge;
            // the content inside is left-padded and width-capped.
            let region = Rect::from_min_max(pos2(full.left(), full.top() + 54.0), pos2(full.right(), full.bottom() - 8.0));
            ui.scope_builder(UiBuilder::new().max_rect(region), |ui| {
                ui.style_mut().spacing.scroll.bar_width = 9.0;
                ui.style_mut().spacing.scroll.bar_inner_margin = 2.0;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(44.0);
                        ui.vertical(|ui| {
                            let cw = (ui.available_width() - 28.0).min(640.0);
                            ui.set_min_width(cw);
                            ui.set_max_width(cw);
                            if self.tab == 1 {
                                self.mods_content(ui);
                            } else {
                                self.settings_content(ui);
                            }
                        });
                    });
                });
            });
        }

        // Fade the content in on a tab switch (does not cover the nav/toast).
        if fade < 1.0 {
            ui.painter().rect_filled(full, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(8, 9, 11, ((1.0 - fade) * 255.0) as u8));
            ctx.request_repaint();
        }

        self.top_bar(ctx, ui, full);
        self.toast(ui, full);
    }

    fn games_view(&mut self, ui: &mut egui::Ui, full: Rect) {
        let accent = self.games[self.selected].accent;
        let x = full.left() + 56.0;
        let story_col = Color32::from_rgb(222, 224, 230);
        let galley = ui.fonts(|f| f.layout(STORY.to_owned(), FontId::proportional(14.5), story_col, 540.0));
        let story_h = galley.size().y;

        // One block: text wordmark + kicker + story + Play, centred on the
        // vertical midline of the content area, left-aligned at `x`.
        let title_font = strong(56.0);
        let line_h = ui.fonts(|f| f.layout("A".to_owned(), title_font.clone(), TEXT, f32::INFINITY)).size().y;
        let title_h = line_h * 2.0;
        let (g1, amer_h, g2, g3, play_h) = (10.0, 20.0, 22.0, 26.0, 56.0);
        let block_h = title_h + g1 + amer_h + g2 + story_h + g3 + play_h;
        let top_area = full.top() + 52.0;
        let start_y = (top_area + ((full.bottom() - top_area) - block_h) / 2.0).max(top_area + 8.0);

        // "PROJECT AMERICAS" on two bold lines, with a soft drop shadow.
        for (i, line) in ["PROJECT", "AMERICAS"].into_iter().enumerate() {
            let ty = start_y + i as f32 * line_h;
            ui.painter().text(pos2(x + 2.0, ty + 3.0), Align2::LEFT_TOP, line, title_font.clone(), Color32::from_black_alpha(150));
            ui.painter().text(pos2(x, ty), Align2::LEFT_TOP, line, title_font.clone(), TEXT);
        }
        let amer_y = start_y + title_h + g1;
        tracked_text(ui.painter(), pos2(x, amer_y), "THE AMERICAS", strong(15.0), accent, 4.0);
        let story_y = amer_y + amer_h + g2;
        ui.painter().galley(pos2(x, story_y), galley, story_col);
        let play_y = story_y + story_h + g3;
        let btn = Rect::from_min_size(pos2(x, play_y), vec2(270.0, play_h));
        if play_button(ui, btn, "PLAY").clicked() {
            self.on_play();
        }
    }

    fn settings_content(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("Settings").font(strong(30.0)).color(TEXT));
        ui.label(RichText::new("Runtime options for the native build").size(14.0).color(MUTED));
        ui.add_space(18.0);

        caps(ui, "GRAPHICS");
        ui.add_space(8.0);
        group(ui, |ui| {
            // Ray tracing / DLSS mode / DLSS model / Frame gen / Console (choices).
            let nc = self.choices.len();
            for i in 0..nc {
                let (l, h, opts, key) = (self.choices[i].label, self.choices[i].help, self.choices[i].options, self.choices[i].label);
                let mut idx = self.choices[i].idx;
                row(ui, l, h, |ui| choice_control(ui, key, opts, &mut idx));
                self.choices[i].idx = idx;
                hairline(ui);
            }
            // Preload shaders (toggle, last).
            {
                let (l, h) = (self.settings[0].label, self.settings[0].help);
                let mut on = self.settings[0].on;
                row(ui, l, h, |ui| toggle(ui, &mut on));
                self.settings[0].on = on;
            }
        });

        // Launch: which victory build PLAY starts.
        ui.add_space(22.0);
        caps(ui, "LAUNCH");
        ui.add_space(8.0);
        group(ui, |ui| {
            let mut idx = self.build_idx;
            row(ui, "Runtime build", "Which victory build the Play button starts.", |ui| choice_control(ui, "build", BUILDS, &mut idx));
            self.build_idx = idx;
        });

        // Advanced (collapsible) — the full F1 menu.
        ui.add_space(22.0);
        let chev = ui.ctx().animate_bool_with_time(Id::new("adv_chev"), self.advanced_open, 0.18);
        let hdr = ui
            .horizontal(|ui| {
                ui.set_min_height(36.0);
                ui.add_space(2.0);
                ui.label(RichText::new("Advanced").font(strong(15.0)).color(TEXT));
                ui.label(RichText::new("\u{2014}  mirrors the in-game F1 menu").size(12.5).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::hover());
                    icon_chevron(ui.painter(), r.center(), 5.0, MUTED, chev);
                });
            })
            .response
            .interact(Sense::click());
        if hdr.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hdr.clicked() {
            self.advanced_open = !self.advanced_open;
        }
        if self.advanced_open {
            ui.add_space(6.0);
            group(ui, |ui| {
                let na = self.advanced.len();
                for i in 0..na {
                    let (label, opts, cur) = (self.advanced[i].label, self.advanced[i].options, self.advanced[i].idx);
                    let is_toggle = opts.len() == 2 && opts.iter().all(|o| o.1 == "ON" || o.1 == "OFF");
                    if is_toggle {
                        let on_idx = opts.iter().position(|o| o.1 == "ON").unwrap_or(1);
                        let mut on = cur == on_idx;
                        row(ui, label, "", |ui| toggle(ui, &mut on));
                        self.advanced[i].idx = if on { on_idx } else { 1 - on_idx };
                    } else {
                        let mut idx = cur;
                        adv_choice_row(ui, label, opts, &mut idx);
                        self.advanced[i].idx = idx;
                    }
                    if i + 1 < na {
                        hairline(ui);
                    }
                }
            });
        }

        // Paths.
        ui.add_space(22.0);
        caps(ui, "PATHS");
        ui.add_space(8.0);
        group(ui, |ui| {
            let mut dump = std::mem::take(&mut self.dump_dir);
            row(ui, "Full dump folder", "Folder of the extracted game dump.", |ui| {
                if pill_button(ui, "Browse").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        dump = p.display().to_string();
                    }
                }
                ui.add_space(8.0);
                ui.add(egui::TextEdit::singleline(&mut dump).desired_width(280.0).hint_text("C:\\\u{2026}\\dump"));
            });
            self.dump_dir = dump;
            hairline(ui);
            let mut exe = std::mem::take(&mut self.exe_path);
            row(ui, "Game EXE", "The title executable to launch.", |ui| {
                if pill_button(ui, "Browse").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("exe", &["exe"]).pick_file() {
                        exe = p.display().to_string();
                    }
                }
                ui.add_space(8.0);
                ui.add(egui::TextEdit::singleline(&mut exe).desired_width(280.0).hint_text("\u{2026}\\game_scarlett_master.exe"));
            });
            self.exe_path = exe;
        });

        // Config + actions.
        ui.add_space(22.0);
        caps(ui, "CONFIG");
        ui.add_space(6.0);
        let cfg = workspace_root().map(|r| r.join("victory.toml"));
        let path_txt = cfg.as_ref().map_or_else(|| "victory.toml (beside victory.exe)".to_owned(), |p| p.display().to_string());
        ui.label(RichText::new(ellipsize(&path_txt, 80)).size(13.0).color(Color32::from_rgb(200, 203, 210)));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if pill_button(ui, "Open victory.toml").clicked() {
                match &cfg {
                    Some(p) if p.exists() => {
                        open_path(p);
                        self.status = Some((format!("Opening {}", p.display()), true));
                    }
                    _ => self.status = Some(("No victory.toml found next to the launcher.".into(), false)),
                }
            }
            ui.add_space(10.0);
            if pill_button(ui, "Recommended").clicked() {
                let pc = detect_pc();
                let screen_h = ui.ctx().input(|i| i.viewport().monitor_size.map_or(0.0, |s| s.y * i.pixels_per_point));
                let rec = recommend(&pc, screen_h.round() as u32);
                self.apply_recommended(&rec);
                self.status = Some((rec.summary, true));
            }
            ui.add_space(10.0);
            if pill_button(ui, "Reset defaults").clicked() {
                for (t, v) in self.settings.iter_mut().zip([false]) {
                    t.on = v;
                }
                for (c, v) in self.choices.iter_mut().zip([2usize, 2, 0, 0, 0]) {
                    c.idx = v;
                }
                for a in self.advanced.iter_mut() {
                    a.idx = 0;
                }
                self.rec_notes.clear();
                self.status = Some(("Settings reset to defaults.".into(), true));
            }
        });
        if !self.rec_notes.is_empty() {
            ui.add_space(12.0);
            for n in &self.rec_notes {
                ui.label(RichText::new(format!("\u{2022}  {n}")).size(12.5).color(MUTED));
            }
        }
        ui.add_space(24.0);
    }

    /// Set the GRAPHICS choices and the Advanced rows a recommendation names;
    /// ray tracing, the DLSS model and everything else stay as they are.
    fn apply_recommended(&mut self, rec: &Recommended) {
        self.choices[1].idx = rec.dlss;
        self.choices[3].idx = rec.framegen;
        self.choices[4].idx = usize::from(rec.series_s);
        for a in self.advanced.iter_mut() {
            let want = match a.var {
                "VICTORY_MENU_RES" => if rec.four_k { "4k" } else { "1440" },
                // A steady 30 for everyone (60 stays a hand choice).
                "VICTORY_MENU_FPS" => "30",
                // v0.8.2 fixed the water's dark blocks: its lighting on for everyone.
                "VICTORY_WATER_LIGHT" => "",
                _ => continue,
            };
            if let Some(i) = a.options.iter().position(|o| o.0 == want) {
                a.idx = i;
            }
        }
        self.rec_notes = rec.notes.clone();
    }

    fn mods_content(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("Mods").font(strong(30.0)).color(TEXT));
        ui.label(RichText::new("Import mod menus and tweaks for Grand Theft Auto VI").size(14.0).color(MUTED));
        ui.add_space(16.0);

        ui.horizontal(|ui| {
            if pill_button(ui, "Import mod").clicked() {
                if let Some(files) = rfd::FileDialog::new().add_filter("mod DLL", &["dll", "asi"]).pick_files() {
                    for f in files {
                        let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "mod".into());
                        self.installed_mods.push(InstalledMod { name, path: f.display().to_string(), on: true, slot: None });
                    }
                    self.sync_mods();
                }
            }
            ui.add_space(10.0);
            if pill_button(ui, "Open mods folder").clicked() {
                self.status = Some(("Imported mods load from a `mods` folder beside victory.exe.".into(), false));
            }
        });

        ui.add_space(16.0);
        caps(ui, "INSTALLED MODS");
        ui.add_space(8.0);
        if self.installed_mods.is_empty() {
            group(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(56.0);
                    ui.add_space(16.0);
                    ui.label(RichText::new("No mods imported yet \u{2014} click Import mod to add one.").color(MUTED).size(13.5));
                });
            });
        } else {
            let mut remove = None;
            let mut changed = false;
            let dev = victory_sibling_dir().is_none();
            group(ui, |ui| {
                let n = self.installed_mods.len();
                for i in 0..n {
                    let name = self.installed_mods[i].name.clone();
                    let on0 = self.installed_mods[i].on;
                    let where_str = match (&self.installed_mods[i].slot, dev) {
                        (Some(s), _) => format!("loaded as {s}"),
                        (None, true) => "mods/ folder (dev tree)".to_owned(),
                        (None, false) => if on0 { "no free proxy slot".to_owned() } else { "disabled".to_owned() },
                    };
                    let sub = format!("{where_str}  \u{00b7}  {}", ellipsize(&self.installed_mods[i].path, 34));
                    let mut on = on0;
                    row(ui, &name, &sub, |ui| {
                        if pill_button(ui, "Remove").clicked() {
                            remove = Some(i);
                        }
                        ui.add_space(8.0);
                        toggle(ui, &mut on);
                    });
                    if on != on0 {
                        self.installed_mods[i].on = on;
                        changed = true;
                    }
                    if i + 1 < n {
                        hairline(ui);
                    }
                }
            });
            if let Some(i) = remove {
                // Delete the file we placed, then drop the entry.
                if let Some(d) = victory_sibling_dir() {
                    if let Some(s) = self.installed_mods[i].slot.clone() {
                        let _ = std::fs::remove_file(d.join(s));
                    }
                } else {
                    let _ = std::fs::remove_file(mods_dir().join(file_name_of(&self.installed_mods[i].path)));
                }
                self.installed_mods.remove(i);
                changed = true;
            }
            if changed {
                self.sync_mods();
            }
        }

        // Perks: built-in single-player cheats (staged to cheats.toml).
        ui.add_space(20.0);
        caps(ui, "PERKS");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Single-player cheats \u{2014} staged to cheats.toml for a trainer; not yet live in the base runtime.").size(12.0).color(MUTED));
        });
        ui.add_space(8.0);
        let mut perks_changed = false;
        group(ui, |ui| {
            let n = self.perks.len();
            for i in 0..n {
                let (l, h) = (self.perks[i].label, self.perks[i].help);
                let mut on = self.perks[i].on;
                row(ui, l, h, |ui| toggle(ui, &mut on));
                if on != self.perks[i].on {
                    self.perks[i].on = on;
                    perks_changed = true;
                }
                if i + 1 < n {
                    hairline(ui);
                }
            }
        });
        if perks_changed {
            self.write_cheats();
        }

        ui.add_space(20.0);
        caps(ui, "TWEAKS");
        ui.add_space(8.0);
        group(ui, |ui| {
            let n = self.mods.len();
            for i in 0..n {
                let (l, h) = (self.mods[i].label, self.mods[i].help);
                let mut on = self.mods[i].on;
                row(ui, l, h, |ui| toggle(ui, &mut on));
                self.mods[i].on = on;
                if i + 1 < n {
                    hairline(ui);
                }
            }
        });
        ui.add_space(24.0);
    }

    fn toast(&self, ui: &mut egui::Ui, full: Rect) {
        if let Some((msg, ok)) = &self.status {
            let font = FontId::proportional(13.5);
            let tw = ui.painter().layout_no_wrap(msg.clone(), font.clone(), TEXT).size().x;
            let w = (tw + 44.0).clamp(140.0, full.width() - 40.0);
            let r = Rect::from_min_size(pos2(full.center().x - w / 2.0, full.bottom() - 56.0), vec2(w, 40.0));
            ui.painter().rect_filled(r, CornerRadius::same(10), Color32::from_rgb(24, 25, 31));
            ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0_f32, if *ok { ACCENT } else { HAIRLINE }), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, msg, font, TEXT);
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, full: Rect) {
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 52.0));
        let drag = ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag());
        if drag.is_pointer_button_down_on() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }

        let tabs = ["GAMES", "MODS", "SETTINGS"];
        let font = strong(14.0);
        let track = 1.6;
        let tab_w: Vec<f32> = tabs.iter().map(|t| tracked_width(ui.painter(), t, font.clone(), track)).collect();
        let gap = 30.0;
        let total: f32 = tab_w.iter().sum::<f32>() + gap * (tabs.len() as f32 - 1.0);
        let mut x = full.right() - 196.0 - total;
        for (i, t) in tabs.iter().enumerate() {
            let w = tab_w[i];
            let r = Rect::from_min_size(pos2(x - 2.0, bar.top() + 14.0), vec2(w + 4.0, 30.0));
            let resp = ui.interact(r, ui.id().with(("tab", i)), Sense::click());
            let col = if i == self.tab || resp.hovered() { TEXT } else { MUTED };
            tracked_text(ui.painter(), pos2(x, bar.center().y - 7.0), t, font.clone(), col, track);
            if i == self.tab {
                ui.painter().line_segment([pos2(x, bar.bottom() - 9.0), pos2(x + w, bar.bottom() - 9.0)], Stroke::new(2.5_f32, ACCENT));
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.tab = i;
                self.status = None;
            }
            x += w + gap;
        }

        window_controls(ctx, ui, full);
    }

    fn on_play(&mut self) {
        self.autosave();
        self.sync_mods();
        self.write_cheats();
        let plan = self.plan_launch();
        // The resolved command goes to the log, never the toast.
        eprintln!("americas-launcher: launch {} {}", plan.program, plan.args.join(" "));
        let mut cmd = Command::new(&plan.program);
        cmd.args(&plan.args);
        for (k, v) in &plan.env {
            cmd.env(k, v);
        }
        if let Some(dir) = &plan.cwd {
            cmd.current_dir(dir);
        }
        match cmd.spawn() {
            Ok(_) => {
                let tag = if self.build_idx == 0 { String::new() } else { format!("  \u{00b7}  {}", BUILDS[self.build_idx.min(BUILDS.len() - 1)]) };
                self.status = Some((format!("Launching Grand Theft Auto VI{tag}\u{2026}"), true));
            }
            Err(e) => self.status = Some((format!("Could not launch: {e}"), false)),
        }
    }

    /// Resolve how PLAY starts the game. Preferred: run the fork's real launch
    /// script `scripts\play-americas.ps1` (hardware DXR build) with the user's
    /// settings mapped to its params — it sets the ~30 tuned vars and respects
    /// the in-game F1 menu, which the launcher no longer clobbers. Fallbacks:
    /// a sibling `victory.exe play`, then `cargo run`.
    fn plan_launch(&self) -> LaunchPlan {
        // Title exe to pass (EXE field, else dump/GAME_EXE) and the dump folder.
        let exe_field = self.exe_path.trim();
        let dump_field = self.dump_dir.trim();
        let (exe_opt, dump): (Option<String>, String) = if !exe_field.is_empty() {
            (Some(exe_field.to_owned()), std::path::Path::new(exe_field).parent().map(|p| p.display().to_string()).unwrap_or_default())
        } else if !dump_field.is_empty() {
            (Some(std::path::Path::new(dump_field).join(GAME_EXE).display().to_string()), dump_field.to_owned())
        } else {
            (None, String::new())
        };

        // Ray tracing: 0 Off, 1 Software (stand-in estimate), 2 Hardware (DXR).
        let rt = self.choices[0].idx;
        let rt_hardware = rt == 2;
        let rt_off = rt == 0;
        let dlss = ["off", "quality", "balanced", "performance"][self.choices[1].idx];
        let preset_idx = self.choices[2].idx;
        let framegen_idx = self.choices[3].idx; // 0 off, 1 2x, 2 3x, 3 4x
        let console_s = self.choices[4].idx == 1;
        let preload = self.settings.first().map(|t| t.on).unwrap_or(false);
        let build_release = self.build_idx != 1; // 1 = diag; "Release + mimalloc" uses release

        // -Set: DLSS preset (when not Default), Series S, and changed Advanced rows.
        let mut sets: Vec<String> = Vec::new();
        if preset_idx != 0 {
            sets.push(format!("VICTORY_DLSS_PRESET={}", ["", "k", "j", "m", "l"][preset_idx]));
        }
        if console_s {
            sets.push("VICTORY_MENU_CONSOLE=series-s".to_owned());
        }
        for a in &self.advanced {
            let v = a.options[a.idx].0;
            if a.idx != 0 && !v.is_empty() {
                sets.push(format!("{}={}", a.var, v));
            }
        }
        // Ray tracing Off: no DXR and no stand-in estimate. The script's own
        // hardware path uses these same tokens to disable the estimate, so "0"
        // is the confirmed off value (pushed last so it wins over a changed
        // LIGHT ESTIMATE / REFLECTION ESTIMATE advanced row).
        if rt_off {
            sets.push("VICTORY_AMBIENT=0".to_owned());
            sets.push("VICTORY_AMBIENT_SPECULAR=0".to_owned());
        }
        let set_arg = sets.join(";");

        // Locate the real launch script.
        let script = launcher_dir()
            .map(|d| d.join("scripts").join("play-americas.ps1"))
            .filter(|p| p.exists())
            .or_else(|| workspace_root().map(|r| r.join("scripts").join("play-americas.ps1")).filter(|p| p.exists()));

        if let Some(script) = script {
            let mut args: Vec<String> = vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), script.display().to_string()];
            if let Some(e) = &exe_opt {
                args.push("-Exe".into());
                args.push(e.clone());
            }
            args.push("-Build".into());
            args.push(if build_release { "release" } else { "diag" }.into());
            if !rt_hardware {
                args.push("-NoRt".into()); // software light estimate
            }
            args.push("-Dlss".into());
            args.push(dlss.into());
            if framegen_idx > 0 {
                args.push("-FrameGen".into());
                args.push("-FrameGenX".into());
                args.push(["", "2", "3", "4"][framegen_idx].into());
            }
            if preload {
                args.push("-Preload".into());
            }
            if !set_arg.is_empty() {
                args.push("-Set".into());
                args.push(set_arg);
            }
            return LaunchPlan { program: "powershell".into(), args, env: Vec::new(), cwd: None };
        }

        // Fallback env: hardware RT uses VICTORY_HW_RT (+ no stand-in ambient).
        let mut env: Vec<(String, String)> = Vec::new();
        if !dump.is_empty() {
            env.push(("VICTORY_GAME_DIR".into(), dump.clone()));
        }
        if rt_hardware {
            env.push(("VICTORY_HW_RT".into(), "1".into()));
            env.push(("VICTORY_AMBIENT".into(), "0".into()));
            env.push(("VICTORY_AMBIENT_SPECULAR".into(), "0".into()));
        } else if rt_off {
            // No DXR and no stand-in estimate.
            env.push(("VICTORY_AMBIENT".into(), "0".into()));
            env.push(("VICTORY_AMBIENT_SPECULAR".into(), "0".into()));
        }
        // Software: leave the layer defaults (stand-in estimate on).
        if preload {
            env.push(("VICTORY_PRELOAD".into(), "1".into()));
        }
        let mut play_args: Vec<String> = vec!["play".into()];
        if let Some(e) = &exe_opt {
            play_args.push(e.clone());
        }

        if let Some(dir) = victory_sibling_dir() {
            let suffix = if build_release { None } else { Some("diag") };
            let cand: Vec<PathBuf> = suffix.map(|s| dir.join(format!("victory-{s}.exe"))).into_iter().chain([dir.join("victory.exe")]).collect();
            let exe = cand.into_iter().find(|p| p.exists()).unwrap_or_else(|| dir.join("victory.exe"));
            return LaunchPlan { program: exe.display().to_string(), args: play_args, env, cwd: None };
        }
        // Last resort: cargo.
        let mut cargo: Vec<String> = if build_release {
            vec!["run".into(), "--release".into(), "-p".into(), "victory".into(), "--".into()]
        } else {
            vec!["run".into(), "--profile".into(), "diag".into(), "-p".into(), "victory".into(), "--features".into(), "diagnostics".into(), "--".into()]
        };
        cargo.extend(play_args);
        LaunchPlan { program: "cargo".into(), args: cargo, env, cwd: workspace_root() }
    }

    /// Place enabled mods so the runtime loads them: as a proxy DLL beside
    /// victory.exe (first free slot), or — in a dev tree with no victory.exe —
    /// into a `mods/` folder. Only ever touches files the launcher placed.
    fn sync_mods(&mut self) {
        let Some(dir) = victory_sibling_dir() else {
            // Dev tree fallback: a plain mods/ folder.
            let md = mods_dir();
            let _ = std::fs::create_dir_all(&md);
            for m in self.installed_mods.iter_mut() {
                m.slot = None;
                let dest = md.join(file_name_of(&m.path));
                if m.on {
                    if !dest.exists() {
                        let _ = std::fs::copy(&m.path, &dest);
                    }
                } else if dest.exists() {
                    let _ = std::fs::remove_file(&dest);
                }
            }
            return;
        };
        let mut taken: Vec<String> = self.installed_mods.iter().filter_map(|m| m.slot.clone()).collect();
        let mut full = false;
        for i in 0..self.installed_mods.len() {
            if self.installed_mods[i].on {
                if self.installed_mods[i].slot.is_none() {
                    // First free slot: not used by us and not an existing (user's own) file.
                    let free = PROXY_SLOTS.iter().find(|s| !taken.iter().any(|t| t == *s) && !dir.join(s).exists()).copied();
                    match free {
                        Some(s) => {
                            if std::fs::copy(&self.installed_mods[i].path, dir.join(s)).is_ok() {
                                self.installed_mods[i].slot = Some(s.to_owned());
                                taken.push(s.to_owned());
                            }
                        }
                        None => full = true,
                    }
                } else {
                    // Already assigned: make sure the file is present.
                    let s = self.installed_mods[i].slot.clone().unwrap();
                    let dest = dir.join(&s);
                    if !dest.exists() {
                        let _ = std::fs::copy(&self.installed_mods[i].path, &dest);
                    }
                }
            } else if let Some(s) = self.installed_mods[i].slot.take() {
                // Disabled: remove the file we placed, free the slot.
                let _ = std::fs::remove_file(dir.join(&s));
                taken.retain(|t| *t != s);
            }
        }
        if full {
            self.status = Some((format!("All proxy slots are in use ({}). Disable a mod to free one.", PROXY_SLOTS.join(", ")), false));
        }
    }

    /// Write the staged single-player perks to `cheats.toml` beside the exe.
    fn write_cheats(&self) {
        let path = config_file_path().with_file_name("cheats.toml");
        let mut s = String::from("# Project Americas \u{2014} staged single-player perks for a trainer DLL to read.\n# NOTE: these are NOT yet active in the base runtime (no cheat hook exists).\n[perks]\n");
        for (t, (_, key, _)) in self.perks.iter().zip(PERKS) {
            s.push_str(&format!("{key} = {}\n", t.on));
        }
        let _ = std::fs::write(path, s);
    }
}

/// How PLAY will start the game, resolved from the current settings.
struct LaunchPlan {
    program: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    cwd: Option<PathBuf>,
}

/// What the "Recommended" button reads from this PC.
#[derive(Default)]
struct PcSpecs {
    /// The graphics card with the most memory of its own ("" if none found).
    card: String,
    /// That card's own memory in GiB (0: not found).
    vram_gb: f64,
    amd: bool,
    /// The PC's RAM in GiB (0: not found).
    ram_gb: f64,
    threads: usize,
}

/// The hardware adapter with the most memory of its own (DXGI), the RAM and
/// the processor threads.
#[cfg(windows)]
fn detect_pc() -> PcSpecs {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    const GIB: f64 = (1u64 << 30) as f64;
    let mut pc = PcSpecs { threads: std::thread::available_parallelism().map_or(0, |n| n.get()), ..Default::default() };
    // SAFETY: a factory and its adapters' descriptions; plain COM queries.
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            for i in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(i) else { break };
                let Ok(d) = adapter.GetDesc1() else { continue };
                if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let gb = d.DedicatedVideoMemory as f64 / GIB;
                if gb > pc.vram_gb {
                    pc.vram_gb = gb;
                    pc.card = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').trim().to_owned();
                    pc.amd = d.VendorId == 0x1002;
                }
            }
        }
    }
    // SAFETY: plain data the call fills in.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: a sized structure.
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
        pc.ram_gb = m.ullTotalPhys as f64 / GIB;
    }
    pc
}

#[cfg(not(windows))]
fn detect_pc() -> PcSpecs {
    PcSpecs { threads: std::thread::available_parallelism().map_or(0, |n| n.get()), ..Default::default() }
}

/// 20, 30, 40, 50 for a GeForce RTX card of that series; 0: another card.
fn rtx_series(card: &str) -> u32 {
    let Some(at) = card.find("RTX") else { return 0 };
    let digits: String = card[at + 3..].trim_start().chars().take_while(char::is_ascii_digit).collect();
    if digits.len() == 4 { digits[..2].parse().unwrap_or(0) } else { 0 }
}

/// What "Recommended" sets, in the launcher's own terms.
struct Recommended {
    series_s: bool,
    /// Index into the "DLSS mode" choice: 0 Off, 1 Quality, 2 Balanced, 3 Performance.
    dlss: usize,
    /// The Series X picture at 3840x2160 instead of 2560x1440.
    four_k: bool,
    /// Index into the "Frame generation" choice (0: Off, which is all v0.8.3 recommends).
    framegen: usize,
    /// One line for the toast.
    summary: String,
    notes: Vec<String>,
}

/// foxhound v0.8.2's Recommended settings by card memory
/// (readmet3xt-lab/foxhound 2602512a, measured there on a 12 GB card only;
/// the Series X profile takes about 11.6 GB at 1440p), the same tiers as
/// `scripts/play-americas.ps1 -Auto`:
///
/// - under 10 GB: Series S profile, DLSS Performance;
/// - 10 to 19 GB: Series X 1440p, DLSS Balanced (16 GB and a 4K monitor: 4K, Performance);
/// - 20 GB and more: Series X 1440p, DLSS Quality (4K monitor: 4K, Balanced);
/// - AMD: the same profile and output, no DLSS (AMD FSR upscaling where its DLL
///   is there, else the title's own FidelityFX upscaling).
///
/// v0.8.3 (foxhound 4caeda24): under 20 GB of RAM the Series S profile
/// whatever the card (the program holds 22 to 25 GB even as Series S), and
/// frame generation left off: only where a steady 30 fps is rendered without
/// it (generated frames over fewer feel worse than they look). A steady 30 fps
/// for everyone. `screen_h`: the monitor's height in pixels (0: not known).
fn recommend(pc: &PcSpecs, screen_h: u32) -> Recommended {
    let gb = pc.vram_gb;
    let series = rtx_series(&pc.card);
    let monitor_4k = screen_h >= 2160;
    let mut notes = Vec::new();
    let (mut series_s, mut dlss, mut four_k) = (false, 2, false);
    if gb <= 0.0 {
        notes.push("No graphics card found: Series X 1440p, DLSS Balanced.".to_owned());
    } else if gb < 10.0 {
        (series_s, dlss) = (true, 3);
        notes.push(format!("{gb:.0} GB of card memory: the Series S profile, the lightest on memory. Close other programs that use the graphics card."));
    } else if pc.ram_gb > 0.0 && pc.ram_gb < 20.0 {
        series_s = true;
        if gb >= 19.5 {
            dlss = 1;
        }
        notes.push(format!("{:.0} GB of RAM: the Series S profile, the lighter of the two on the PC's memory. It still holds 22 to 25 GB (Series X about 28 GB), so expect paging and stutter; close other programs and keep a page file of at least 40 GB on an SSD.", pc.ram_gb.ceil()));
    } else if gb >= 19.5 {
        if monitor_4k {
            (four_k, dlss) = (true, 2);
            notes.push("4K monitor and 20 GB or more of card memory: 4K output with DLSS Balanced (not tested on a 4K monitor).".to_owned());
        } else {
            dlss = 1;
        }
    } else if gb >= 15.5 && monitor_4k {
        (four_k, dlss) = (true, 3);
        notes.push("4K monitor and 16 GB or more of card memory: 4K output with DLSS Performance (not tested on a 4K monitor).".to_owned());
    } else if monitor_4k {
        notes.push("4K monitor, but under 16 GB of card memory: 1440p, scaled to the monitor.".to_owned());
    }
    // Frame generation: left off (foxhound v0.8.3's rule). Turn it on only where the F3 panel shows a
    // steady 30 rendered fps in busy scenes.
    let framegen = 0;
    if series >= 40 {
        notes.push("Frame generation is left off: turn it on only if the game already renders a steady 30 fps without it (the F3 panel shows the rendered rate); over fewer, generated frames feel worse than they look.".to_owned());
    }
    if pc.amd {
        dlss = 0;
        notes.push("AMD card: no DLSS; AMD FSR upscaling is used where AMD's FidelityFX upscaler DLL is set up, else the game's own. FSR 3 frame generation can be turned on by hand (FRAME GEN TYPE in Advanced) under the same rule.".to_owned());
    }
    if pc.ram_gb >= 29.5 && pc.threads >= 12 {
        notes.push("Frame rate 30, steady. 60 can be chosen by hand (FRAME RATE CAP): more frames in light scenes, busy city scenes stay near 20-30, so the rate swings.".to_owned());
    } else {
        notes.push("Frame rate 30, steady (60 also needs 30 GB of RAM and 12 processor threads or more).".to_owned());
    }
    if pc.ram_gb > 0.0 && pc.ram_gb < 29.5 {
        notes.push(format!("{:.0} GB of RAM: the game uses about 48 GB of memory in all, so the page file must cover the rest.", pc.ram_gb));
    }
    if pc.threads > 0 && pc.threads < 12 {
        notes.push(format!("{} processor threads: the processor is the limit in busy scenes, expect under 30 fps there.", pc.threads));
    }
    let card = if pc.card.is_empty() { "No card found".to_owned() } else { format!("{}, {gb:.0} GB", pc.card) };
    let profile = if series_s { "Series S" } else if four_k { "Series X 4K" } else { "Series X 1440p" };
    let mode = ["off", "Quality", "Balanced", "Performance"][dlss];
    let summary = format!("Recommended for {card}: {profile}, DLSS {mode}, 30 fps, frame gen off");
    Recommended { series_s, dlss, four_k, framegen, summary, notes }
}

/// The directory the launcher exe sits in.
fn launcher_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(std::path::Path::to_path_buf)
}

/// `americas-launcher.toml` beside the launcher exe (same dir as victory.exe).
fn config_file_path() -> PathBuf {
    launcher_dir().unwrap_or_else(|| PathBuf::from(".")).join("americas-launcher.toml")
}

/// The `mods` folder beside the launcher/victory exe (dev-tree fallback).
fn mods_dir() -> PathBuf {
    let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(std::path::Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    dir.join("mods")
}

/// The directory holding victory.exe, if it sits beside the launcher.
fn victory_sibling_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("victory.exe").exists().then_some(dir)
}

fn file_name_of(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "mod.dll".to_owned())
}

/// Walk up from the launcher binary to a folder with a workspace `Cargo.toml`.
fn workspace_root() -> Option<PathBuf> {
    let mut dir = std::env::current_exe().ok()?;
    while dir.pop() {
        if dir.join("Cargo.toml").exists() && dir.join("apps").is_dir() {
            return Some(dir);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Widgets / painting helpers
// ---------------------------------------------------------------------------

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.label(RichText::new(text).color(MUTED).size(12.0).strong());
    });
    ui.add_space(6.0);
}

/// Small-caps group header.
fn caps(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(MUTED).strong());
}

/// Rounded, full-width group container with a hairline border.
fn group<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::default()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(14))
        .stroke(Stroke::new(1.0_f32, HAIRLINE))
        .inner_margin(egui::Margin::symmetric(0, 2))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A settings row: label (+ optional help) on the left, a control on the right.
fn row(ui: &mut egui::Ui, label: &str, help: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(54.0);
        ui.add_space(16.0);
        ui.vertical(|ui| {
            if help.is_empty() {
                ui.add_space(18.0);
                ui.label(RichText::new(label).font(strong(14.5)).color(TEXT));
                ui.add_space(18.0);
            } else {
                ui.add_space(9.0);
                ui.label(RichText::new(label).font(strong(14.5)).color(TEXT));
                ui.add_space(1.0);
                ui.label(RichText::new(help).size(12.5).color(MUTED));
                ui.add_space(9.0);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(16.0);
            control(ui);
        });
    });
}

/// A hairline between rows, inset from the edges.
fn hairline(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([pos2(r.left() + 16.0, r.center().y), pos2(r.right() - 16.0, r.center().y)], Stroke::new(1.0_f32, HAIRLINE));
}

/// A wide pick-one row: label on its own line, wrapping segmented pills below.
fn adv_choice_row(ui: &mut egui::Ui, label: &str, opts: OptList, idx: &mut usize) {
    ui.add_space(9.0);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.label(RichText::new(label).font(strong(14.5)).color(TEXT));
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.add_space(14.0);
        for (i, opt) in opts.iter().enumerate() {
            if seg_pill(ui, label, i, opt.1, i == *idx).clicked() {
                *idx = i;
            }
        }
    });
    ui.add_space(9.0);
}

/// One pill in a segmented control (allocates itself so it can wrap).
fn seg_pill(ui: &mut egui::Ui, key: &str, i: usize, label: &str, sel: bool) -> Response {
    let font = strong(12.0);
    let tw = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT).size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 20.0, 28.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(ui.id().with(("seg", key, i)), sel, 0.12);
    if t > 0.01 {
        ui.painter().rect_filled(rect, CornerRadius::same(7), lerp_col(Color32::from_rgba_unmultiplied(236, 72, 150, 0), ACCENT, t));
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(7), Color32::from_white_alpha(20));
    } else {
        ui.painter().rect_filled(rect, CornerRadius::same(7), Color32::from_white_alpha(10));
    }
    let col = if sel { Color32::from_rgb(20, 20, 22) } else { Color32::from_rgb(200, 203, 211) };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, col);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A clickable pill toggle.
fn toggle(ui: &mut egui::Ui, on: &mut bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
    toggle_switch(ui.painter(), rect, t);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// An inline segmented pick-one control (narrow cases).
fn choice_control(ui: &mut egui::Ui, key: &str, opts: &[&str], idx: &mut usize) {
    let font = strong(12.5);
    let h = 30.0;
    let widths: Vec<f32> = opts.iter().map(|o| ui.painter().layout_no_wrap(o.to_string(), font.clone(), TEXT).size().x + 22.0).collect();
    let total: f32 = widths.iter().sum();
    let (rect, _) = ui.allocate_exact_size(vec2(total + 6.0, h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(9), Color32::from_white_alpha(12));
    let mut x = rect.left() + 3.0;
    for (i, opt) in opts.iter().enumerate() {
        let w = widths[i];
        let pill = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(w, h - 6.0));
        let resp = ui.interact(pill, ui.id().with(("ch", key, i)), Sense::click());
        if resp.clicked() {
            *idx = i;
        }
        let sel = i == *idx;
        let t = ui.ctx().animate_bool_with_time(ui.id().with(("chs", key, i)), sel, 0.12);
        if t > 0.01 {
            ui.painter().rect_filled(pill, CornerRadius::same(7), lerp_col(Color32::from_rgba_unmultiplied(236, 72, 150, 0), ACCENT, t));
        } else if resp.hovered() {
            ui.painter().rect_filled(pill, CornerRadius::same(7), Color32::from_white_alpha(18));
        }
        let col = if sel { Color32::from_rgb(20, 20, 22) } else { MUTED };
        ui.painter().text(pill.center(), Align2::CENTER_CENTER, *opt, font.clone(), col);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        x += w;
    }
}

/// A soft rounded button used across the pages.
fn pill_button(ui: &mut egui::Ui, label: &str) -> Response {
    let font = strong(12.5);
    let tw = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT).size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 26.0, 34.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(rect, CornerRadius::same(9), Color32::from_white_alpha((14.0 + 20.0 * t) as u8));
    ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0_f32, Color32::from_white_alpha((30.0 + 40.0 * t) as u8)), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font, lerp_col(Color32::from_rgb(205, 208, 214), TEXT, t));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A clean white rounded Play button that lifts and brightens on hover.
fn play_button(ui: &mut egui::Ui, rect: Rect, label: &str) -> Response {
    let resp = ui.interact(rect, ui.id().with(("play", label)), Sense::click());
    let t = ui.ctx().animate_bool_with_time(ui.id().with(("play_h", label)), resp.hovered(), 0.12);
    let p = ui.painter();
    let r = rect.expand(t * 1.5);
    let round = CornerRadius::same(13);
    p.rect_filled(r.translate(vec2(0.0, 4.0 + t * 3.0)), round, Color32::from_black_alpha((70.0 + 40.0 * t) as u8));
    p.rect_filled(r, round, lerp_col(Color32::from_rgb(236, 238, 242), Color32::WHITE, t));
    tracked_text_center(p, r.center(), label, strong(22.0), Color32::from_rgb(17, 18, 22), 2.0);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// One library entry: the game's wordmark icon, then the title.
fn library_row(ui: &mut egui::Ui, icon: egui::ImageSource<'_>, title: &str, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, SIDEBAR_SEL);
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), CornerRadius::ZERO, RSTAR_YELLOW);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::from_white_alpha(10));
    }
    // Circular game icon.
    let d = 30.0;
    let icon_box = Rect::from_min_size(rect.min + vec2(16.0, (46.0 - d) / 2.0), vec2(d, d));
    egui::Image::new(icon).corner_radius((d / 2.0) as u8).maintain_aspect_ratio(true).fit_to_exact_size(icon_box.size()).paint_at(ui, icon_box);
    ui.painter().text(pos2(icon_box.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, ellipsize(title, 22), strong(14.5), if selected { TEXT } else { Color32::from_rgb(195, 198, 205) });
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn window_controls(ctx: &egui::Context, ui: &mut egui::Ui, full: Rect) {
    let y = full.top() + 4.0;
    let mut x = full.right() - 4.0;
    for kind in [2u8, 1, 0] {
        let r = Rect::from_min_size(pos2(x - 36.0, y), vec2(36.0, 30.0));
        x -= 38.0;
        let resp = ui.interact(r, ui.id().with(("win", kind)), Sense::click());
        if resp.hovered() {
            let c = if kind == 2 { Color32::from_rgb(196, 48, 48) } else { Color32::from_white_alpha(26) };
            ui.painter().rect_filled(r, CornerRadius::same(5), c);
        }
        let col = TEXT;
        let g = Rect::from_center_size(r.center(), vec2(11.0, 11.0));
        match kind {
            0 => {
                ui.painter().line_segment([pos2(g.left(), g.center().y + 4.0), pos2(g.right(), g.center().y + 4.0)], Stroke::new(1.3_f32, col));
            }
            1 => {
                ui.painter().rect_stroke(g.shrink(0.5), CornerRadius::same(1), Stroke::new(1.2_f32, col), StrokeKind::Inside);
            }
            _ => {
                ui.painter().line_segment([g.left_top(), g.right_bottom()], Stroke::new(1.4_f32, col));
                ui.painter().line_segment([g.right_top(), g.left_bottom()], Stroke::new(1.4_f32, col));
            }
        }
        if resp.clicked() {
            match kind {
                0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                1 => {
                    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }
}

/// Draw `src` so it covers `rect` (fill + centre-crop, no distortion), tinted
/// with `alpha` (255 = opaque).
fn cover_image(ui: &mut egui::Ui, src: egui::ImageSource<'_>, rect: Rect, ia: f32, alpha: u8) {
    let ra = rect.width() / rect.height().max(1.0);
    let (uw, uh) = if ra >= ia { (1.0, ia / ra) } else { (ra / ia, 1.0) };
    let uv = Rect::from_min_max(pos2((1.0 - uw) / 2.0, (1.0 - uh) / 2.0), pos2((1.0 + uw) / 2.0, (1.0 + uh) / 2.0));
    egui::Image::new(src)
        .uv(uv)
        .tint(Color32::from_white_alpha(alpha))
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

/// Horizontal gradient (left -> right), no rounding.
fn hgrad(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Vertical gradient (top -> bottom), no rounding.
fn vgrad(painter: &egui::Painter, rect: Rect, top: Color32, bot: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bot);
    mesh.colored_vertex(rect.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('\u{2026}');
        out
    }
}

fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Advance width of `text` once per-character tracking is added.
fn tracked_width(p: &egui::Painter, text: &str, font: FontId, track: f32) -> f32 {
    let base = p.layout_no_wrap(text.to_owned(), font, TEXT).size().x;
    base + track * (text.chars().count().saturating_sub(1) as f32)
}

/// Draw `text` with extra letter spacing, left-aligned at top-left `at`.
fn tracked_text(p: &egui::Painter, at: Pos2, text: &str, font: FontId, col: Color32, track: f32) {
    let mut x = at.x;
    for ch in text.chars() {
        let gw = p.text(pos2(x, at.y), Align2::LEFT_TOP, ch, font.clone(), col).width();
        x += gw + track;
    }
}

/// Tracked text centred on `c`.
fn tracked_text_center(p: &egui::Painter, c: Pos2, text: &str, font: FontId, col: Color32, track: f32) {
    let w = tracked_width(p, text, font.clone(), track);
    let h = p.layout_no_wrap(text.to_owned(), font.clone(), col).size().y;
    tracked_text(p, pos2(c.x - w / 2.0, c.y - h / 2.0), text, font, col, track);
}

/// Pill track with a sliding knob; `t` in 0..1 animates off->on.
fn toggle_switch(p: &egui::Painter, rect: Rect, t: f32) {
    let track = lerp_col(Color32::from_rgb(58, 61, 70), ACCENT, t);
    p.rect_filled(rect, CornerRadius::same((rect.height() / 2.0) as u8), track);
    let r = rect.height() / 2.0 - 3.0;
    let x0 = rect.left() + r + 3.0;
    let x1 = rect.right() - r - 3.0;
    let cx = x0 + (x1 - x0) * t;
    p.circle_filled(pos2(cx, rect.center().y), r, Color32::WHITE);
}

/// A chevron that rotates from pointing right (t=0) to down (t=1).
fn icon_chevron(p: &egui::Painter, c: Pos2, s: f32, col: Color32, t: f32) {
    let a = t * std::f32::consts::FRAC_PI_2;
    let (sa, ca) = (a.sin(), a.cos());
    let rot = |v: Vec2| vec2(v.x * ca - v.y * sa, v.x * sa + v.y * ca);
    let tip = vec2(s * 0.5, 0.0);
    let st = Stroke::new(1.8_f32, col);
    p.line_segment([c + rot(tip + vec2(-s, -s * 0.9)), c + rot(tip)], st);
    p.line_segment([c + rot(tip + vec2(-s, s * 0.9)), c + rot(tip)], st);
}

/// Collapse-panel glyph: a rounded frame with a vertical divider.
fn icon_collapse(p: &egui::Painter, r: Rect, col: Color32) {
    p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.3_f32, col), StrokeKind::Inside);
    let x = r.left() + r.width() * 0.4;
    p.line_segment([pos2(x, r.top() + 1.0), pos2(x, r.bottom() - 1.0)], Stroke::new(1.3_f32, col));
}

/// Open a file or folder with the OS default handler.
fn open_path(p: &std::path::Path) {
    let _ = Command::new("cmd").args(["/C", "start", "", &p.to_string_lossy()]).spawn();
}

/// Round the real (frameless) window corners via DWM on Windows 11.
#[cfg(windows)]
fn round_window_corners() {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: *mut c_void, attr: u32, value: *const c_void, cb: u32) -> i32;
    }
    let title: Vec<u16> = "Project Americas".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a null class matches any window; `title` is a valid NUL-terminated
    // UTF-16 string; `pref` is a u32 passed with its own size (attr 33 = DWMWA_WINDOW_CORNER_PREFERENCE).
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            let pref: u32 = 2; // DWMWCP_ROUND
            DwmSetWindowAttribute(hwnd, 33, &pref as *const u32 as *const c_void, 4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PcSpecs, detect_pc, recommend, rtx_series};

    /// What this PC reads as (`cargo test -p launcher -- --ignored --nocapture`).
    #[test]
    #[ignore = "reads this PC's hardware"]
    fn detect_this_pc() {
        let pc = detect_pc();
        println!("{} {:.1} GB, amd={}, RAM {:.1} GB, {} threads", pc.card, pc.vram_gb, pc.amd, pc.ram_gb, pc.threads);
        let r = recommend(&pc, 1080);
        println!("{}", r.summary);
        for n in r.notes {
            println!("  {n}");
        }
    }

    fn pc(card: &str, vram_gb: f64) -> PcSpecs {
        pc_ram(card, vram_gb, 32.0)
    }

    fn pc_ram(card: &str, vram_gb: f64, ram_gb: f64) -> PcSpecs {
        PcSpecs { card: card.to_owned(), vram_gb, amd: card.contains("Radeon"), ram_gb, threads: 16 }
    }

    #[test]
    fn rtx_series_from_names() {
        assert_eq!(rtx_series("NVIDIA GeForce RTX 5060 Ti"), 50);
        assert_eq!(rtx_series("NVIDIA GeForce RTX 4070 SUPER"), 40);
        assert_eq!(rtx_series("NVIDIA GeForce RTX 3060"), 30);
        assert_eq!(rtx_series("NVIDIA GeForce GTX 1080"), 0);
        assert_eq!(rtx_series("AMD Radeon RX 7900 XTX"), 0);
    }

    /// foxhound v0.8.2's tiers with v0.8.3's RAM rule and frame generation off:
    /// (series_s, dlss, four_k, framegen).
    #[test]
    fn v083_tiers() {
        let t = |p: &PcSpecs, h| {
            let r = recommend(p, h);
            (r.series_s, r.dlss, r.four_k, r.framegen)
        };
        assert_eq!(t(&pc("NVIDIA GeForce RTX 4060", 8.0), 1080), (true, 3, false, 0));
        assert_eq!(t(&pc("NVIDIA GeForce RTX 3060", 12.0), 1440), (false, 2, false, 0));
        assert_eq!(t(&pc("NVIDIA GeForce RTX 4070 SUPER", 12.0), 1440), (false, 2, false, 0));
        assert_eq!(t(&pc("NVIDIA GeForce RTX 5060 Ti", 15.9), 2160), (false, 3, true, 0));
        assert_eq!(t(&pc("NVIDIA GeForce RTX 5060 Ti", 15.9), 1080), (false, 2, false, 0));
        assert_eq!(t(&pc("NVIDIA GeForce RTX 4090", 24.0), 1440), (false, 1, false, 0));
        assert_eq!(t(&pc("NVIDIA GeForce RTX 5090", 32.0), 2160), (false, 2, true, 0));
        // Under 20 GB of RAM: Series S whatever the card, DLSS by card memory.
        assert_eq!(t(&pc_ram("NVIDIA GeForce RTX 4070 SUPER", 12.0, 15.9), 1440), (true, 2, false, 0));
        assert_eq!(t(&pc_ram("NVIDIA GeForce RTX 4090", 24.0, 15.9), 2160), (true, 1, false, 0));
        assert_eq!(t(&pc_ram("NVIDIA GeForce RTX 4060", 8.0, 15.9), 1080), (true, 3, false, 0));
        assert_eq!(t(&pc("AMD Radeon RX 7900 XTX", 24.0), 1440), (false, 0, false, 0));
        assert_eq!(t(&pc("AMD Radeon RX 7600", 8.0), 1080), (true, 0, false, 0));
        assert_eq!(t(&PcSpecs::default(), 0), (false, 2, false, 0));
    }
}
