//! The window's own chrome, drawn by nihil instead of Windows: the tab strip that doubles as
//! the title bar (with its own minimise, maximise and close buttons), the command bar under
//! it (dropdown menus, a centred toolbar of line icons, the session and settings buttons),
//! and the status bar. Buttons are flat; hovering shades them.

use crate::app::app;
use crate::win::*;
use nihil_core::actions::Action;
use nihil_core::menus::Slot;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Something in the chrome that can be hovered or clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    TabClose(usize),
    NewTab,
    Minimize,
    Maximize,
    Close,
    Menu(usize),
    Tool(usize),
    Session,
    Settings,
    Status(usize),
    /// The logo at the left of the strip: the start page.
    Home,
}

/// Sizes and positions, worked out by `layout` and used to paint and hit-test.
#[derive(Default)]
pub struct Chrome {
    pub title_h: i32,
    pub bar_h: i32,
    pub status_h: i32,
    pub status_top: i32,
    pub items: Vec<(Hit, RECT)>,
    /// Toolbar gaps, for the thin dividers.
    pub gaps: Vec<RECT>,
    /// The toolbar's actions, in `Hit::Tool` order.
    pub tools: Vec<Action>,
    pub status_parts: Vec<String>,
    pub hot: Option<Hit>,
    pub pressed: Option<Hit>,
    pub tracking: bool,
    pub drag_from: Option<usize>,
    pub active: bool,
    pub tip: HWND,
    pub tip_count: usize,
    pub font: HFONT,
    pub small_font: HFONT,
    /// The row holding the note's name, painted in the editor's background.
    pub title_row: RECT,
}

/// Status bar part edges, as before: line and column, count, view, zoom, line endings,
/// encoding, then messages.
const STATUS_WIDTHS: [i32; 6] = [120, 120, 90, 50, 120, 120];

pub struct Colors {
    pub strip: u32,
    pub bar: u32,
    pub text: u32,
    pub subtle: u32,
    pub divider: u32,
    /// ARGB overlays for hover and press.
    pub hover: u32,
    pub press: u32,
}

pub fn colors() -> Colors {
    if app().dark {
        Colors {
            strip: 0x202020,
            bar: 0x2B2B2B,
            text: 0xFFFFFF,
            subtle: 0xC5C5C5,
            divider: 0x3D3D3D,
            hover: 0x18FFFFFF,
            press: 0x0EFFFFFF,
        }
    } else {
        Colors {
            strip: 0xEEEEEE,
            bar: 0xFAFAFA,
            text: 0x1A1A1A,
            subtle: 0x5C5C5C,
            divider: 0xE3E3E3,
            hover: 0x10000000,
            press: 0x1C000000,
        }
    }
}

/// 0xRRGGBB to a GDI COLORREF.
pub fn cref(c: u32) -> u32 {
    ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

pub(crate) fn argb(c: u32) -> u32 {
    0xFF00_0000 | (c & 0xFF_FFFF)
}

fn scale(hwnd: HWND, px: i32) -> i32 {
    (px as f32 * dpi_scale(hwnd)).round() as i32
}

fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub fn start_gdiplus() {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    let mut token = 0usize;
    unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
}

/// nihil's own font, A. V. Hershey's Roman Duplex, built into the program.
static HERSHEY: &[u8] = include_bytes!("../../../assets/fonts/HersheyRomanDuplex.ttf");

/// Makes the built-in font available to this process (and only this process).
pub fn load_builtin_font() {
    let mut count = 0u32;
    unsafe {
        AddFontMemResourceEx(
            HERSHEY.as_ptr() as _,
            HERSHEY.len() as u32,
            std::ptr::null(),
            &mut count,
        );
    }
}

/// The interface fonts: normal, and smaller for the status bar and text buttons.
pub fn make_fonts(hwnd: HWND) -> (HFONT, HFONT) {
    let (face, pt) = {
        let i = &app().settings.interface;
        (i.font.clone(), i.font_size.clamp(6.0, 32.0))
    };
    let mk = |pt: f32| unsafe {
        let mut lf: LOGFONTW = std::mem::zeroed();
        lf.lfHeight = -((pt * 96.0 / 72.0 * dpi_scale(hwnd)).round() as i32);
        lf.lfWeight = 400;
        lf.lfQuality = CLEARTYPE_QUALITY as u8;
        let face = wide(&face);
        let n = face.len().min(32);
        lf.lfFaceName[..n].copy_from_slice(&face[..n]);
        lf.lfFaceName[31] = 0;
        CreateFontIndirectW(&lf)
    };
    (mk(pt), mk(pt - 1.5))
}

/// Settings changed: rebuild the interface fonts.
pub fn refresh_fonts(wi: usize) {
    let w = &mut app().windows[wi];
    let (f, sf) = make_fonts(w.hwnd);
    let c = &mut w.ui.chrome;
    unsafe {
        for old in [c.font, c.small_font] {
            if !old.is_null() {
                DeleteObject(old as _);
            }
        }
    }
    c.font = f;
    c.small_font = sf;
}

/// The thickness of the invisible resize border, which also sits off-screen when maximised.
pub fn frame_thickness(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96);
        GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

pub fn is_maximized(hwnd: HWND) -> bool {
    unsafe { IsZoomed(hwnd) != 0 }
}

pub(crate) fn text_width(hwnd: HWND, font: HFONT, s: &str) -> i32 {
    unsafe {
        let hdc = GetDC(hwnd);
        let old = SelectObject(hdc, font as _);
        let w = wide(s);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(hdc, w.as_ptr(), (w.len() - 1) as i32, &mut size);
        SelectObject(hdc, old);
        ReleaseDC(hwnd, hdc);
        size.cx
    }
}

/// Does this action have a drawn icon? Others show their name.
fn has_icon(a: Action) -> bool {
    use Action::*;
    matches!(
        a,
        Bold | Italic
            | StylesMenu
            | BulletedList
            | NumberedList
            | InsertLink
            | ClearFormatting
            | TrashNote
            | Undo
            | Redo
            | Find
            | Replace
            | Save
            | Open
            | NewTab
            | ToggleWordWrap
            | ToggleMarkdownView
            | SessionManager
            | OpenSettings
            | FoldAll
            | UnfoldAll
    )
}

/// Works out where everything goes. Returns the y where the content (find bar, editor) starts.
pub fn layout(wi: usize, width: i32, height: i32) -> (i32, i32) {
    let a = app();
    let w = &mut a.windows[wi];
    let hwnd = w.hwnd;
    let s = |px| scale(hwnd, px);
    let c = &mut w.ui.chrome;
    c.items.clear();
    c.gaps.clear();
    c.tools.clear();
    let top = 0;
    c.title_h = s(40);
    c.bar_h = if a.settings.toolbar.visible || !a.settings.menus.is_empty() {
        s(40)
    } else {
        s(6)
    };
    c.status_h = if a.settings.status_bar.visible { s(28) } else { 0 };
    c.status_top = height - c.status_h;

    // Caption buttons, at the right of the strip.
    let cap_w = s(46);
    let mut x = width;
    for h in [Hit::Close, Hit::Maximize, Hit::Minimize] {
        c.items.push((h, rect(x - cap_w, top, x, top + c.title_h)));
        x -= cap_w;
    }
    let caption_left = x;

    // Tabs, bottom-aligned so the active one joins the command bar.
    let tab_h = s(32);
    let tab_top = c.title_h - tab_h;
    let tabs_left = s(48);
    c.items.push((Hit::Home, rect(s(6), tab_top, tabs_left - s(4), c.title_h)));
    let new_w = s(36);
    let drag_space = s(48);
    let avail = (caption_left - tabs_left - new_w - drag_space).max(s(60));
    let n = w.tabs.len().max(1) as i32;
    let tab_w = (avail / n).clamp(s(64), s(240));
    let fit = (avail / tab_w).max(1) as usize;
    let first = if w.active >= fit { w.active + 1 - fit } else { 0 };
    let mut tx = tabs_left;
    for i in first..w.tabs.len().min(first + fit) {
        let r = rect(tx, tab_top, tx + tab_w, c.title_h);
        let cs = s(24);
        let close = rect(
            r.right - s(8) - cs,
            r.top + (tab_h - cs) / 2,
            r.right - s(8),
            r.top + (tab_h - cs) / 2 + cs,
        );
        c.items.push((Hit::TabClose(i), close));
        c.items.push((Hit::Tab(i), r));
        tx += tab_w;
    }
    c.items.push((
        Hit::NewTab,
        rect(tx + s(4), tab_top + s(2), tx + s(4) + s(32), tab_top + s(30)),
    ));

    // Command bar.
    let bar_top = c.title_h;
    let bh = s(32);
    let by = bar_top + (c.bar_h - bh) / 2;
    if c.bar_h > s(6) {
        let mut mx = s(6);
        for (i, m) in a.settings.menus.iter().enumerate() {
            let tw = text_width(hwnd, c.font, &m.name) + s(22);
            c.items.push((Hit::Menu(i), rect(mx, by, mx + tw, by + bh)));
            mx += tw + s(2);
        }
        let menus_right = mx;
        let mut rx = width - s(6);
        for h in [Hit::Settings, Hit::Session] {
            c.items.push((h, rect(rx - s(36), by, rx, by + bh)));
            rx -= s(38);
        }
        let right_left = rx;
        if a.settings.toolbar.visible {
            let slots = nihil_core::menus::parse_toolbar(&a.settings.toolbar.buttons)
                .unwrap_or_default();
            let widths: Vec<i32> = slots
                .iter()
                .map(|sl| match sl {
                    Slot::Gap => s(13),
                    Slot::Action(Action::StylesMenu) => s(50),
                    Slot::Action(act) if has_icon(*act) => s(36),
                    Slot::Action(act) => text_width(hwnd, c.small_font, act.label()) + s(18),
                })
                .collect();
            let total: i32 = widths.iter().sum::<i32>() + s(2) * (slots.len() as i32);
            // Centred in the window; pushed right if the menus would be underneath.
            let mut x = ((width - total) / 2).max(menus_right + s(12));
            if x + total > right_left {
                x = (right_left - total).max(menus_right + s(4));
            }
            for (sl, bw) in slots.iter().zip(widths) {
                match sl {
                    Slot::Gap => c.gaps.push(rect(x, by, x + bw, by + bh)),
                    Slot::Action(act) => {
                        c.items
                            .push((Hit::Tool(c.tools.len()), rect(x, by, x + bw, by + bh)));
                        c.tools.push(*act);
                    }
                }
                x += bw + s(2);
            }
        }
    }

    // Status bar parts.
    if c.status_h > 0 {
        let mut sx = 0;
        for (i, wd) in STATUS_WIDTHS.iter().enumerate() {
            let r = rect(sx, c.status_top, sx + s(*wd), height);
            c.items.push((Hit::Status(i), r));
            sx += s(*wd);
        }
    }
    update_tips(hwnd, c);
    (bar_top + c.bar_h, c.status_top)
}

pub fn hit(wi: usize, x: i32, y: i32) -> Option<Hit> {
    let c = &app().windows[wi].ui.chrome;
    c.items
        .iter()
        .find(|(_, r)| contains(r, x, y))
        .map(|(h, _)| *h)
}

pub fn rect_of(wi: usize, h: Hit) -> Option<RECT> {
    app().windows[wi]
        .ui
        .chrome
        .items
        .iter()
        .find(|(x, _)| *x == h)
        .map(|(_, r)| *r)
}

/// What Windows should treat a point as: caption, a resize edge, or ours.
pub fn nc_hit_test(wi: usize, hwnd: HWND, x: i32, y: i32) -> u32 {
    let frame = frame_thickness(hwnd);
    let r = client_rect(hwnd);
    if !is_maximized(hwnd) && y < frame {
        if x < frame * 2 {
            return HTTOPLEFT;
        }
        if x >= r.right - frame * 2 {
            return HTTOPRIGHT;
        }
        return HTTOP;
    }
    let c = &app().windows[wi].ui.chrome;
    if y < c.title_h && hit(wi, x, y).is_none() {
        return HTCAPTION;
    }
    HTCLIENT
}

fn tip_text(wi: usize, h: Hit) -> String {
    let a = app();
    let key = |act: Action| {
        a.keymap
            .label(nihil_core::settings::Binding::Action(act))
            .map(|k| format!(" ({k})"))
            .unwrap_or_default()
    };
    let w = &a.windows[wi];
    match h {
        Hit::Tab(i) => w.tabs.get(i).map(|t| t.label()).unwrap_or_default(),
        Hit::TabClose(_) => format!("Close tab{}", key(Action::CloseTab)),
        Hit::NewTab => format!("New tab{}", key(Action::NewTab)),
        Hit::Minimize => "Minimise".into(),
        Hit::Maximize => {
            if is_maximized(w.hwnd) {
                "Restore".into()
            } else {
                "Maximise".into()
            }
        }
        Hit::Close => "Close".into(),
        Hit::Menu(_) | Hit::Status(_) => String::new(),
        Hit::Tool(i) => w
            .ui
            .chrome
            .tools
            .get(i)
            .map(|act| {
                let l = if *act == Action::StylesMenu {
                    "Styles"
                } else {
                    act.label()
                };
                format!("{}{}", l.trim_end_matches('…'), key(*act))
            })
            .unwrap_or_default(),
        Hit::Session | Hit::Home => format!("Start page{}", key(Action::SessionManager)),
        Hit::Settings => "Settings and more".into(),
    }
}

fn update_tips(hwnd: HWND, c: &mut Chrome) {
    if c.tip.is_null() {
        return;
    }
    unsafe {
        for i in 0..c.tip_count {
            let mut ti: TTTOOLINFOW = std::mem::zeroed();
            ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
            ti.hwnd = hwnd;
            ti.uId = i;
            send(c.tip, TTM_DELTOOLW, 0, &ti as *const _ as isize);
        }
        for (i, (h, r)) in c.items.iter().enumerate() {
            if matches!(h, Hit::Menu(_) | Hit::Status(_)) {
                continue;
            }
            let mut ti: TTTOOLINFOW = std::mem::zeroed();
            ti.cbSize = std::mem::size_of::<TTTOOLINFOW>() as u32;
            ti.uFlags = TTF_SUBCLASS;
            ti.hwnd = hwnd;
            ti.uId = i;
            ti.rect = *r;
            ti.lpszText = usize::MAX as *mut u16; // LPSTR_TEXTCALLBACKW
            send(c.tip, TTM_ADDTOOLW, 0, &ti as *const _ as isize);
        }
        c.tip_count = c.items.len();
    }
}

pub fn create_tips(hwnd: HWND) -> HWND {
    unsafe {
        let class = wide("tooltips_class32");
        let tip = CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            hwnd,
            std::ptr::null_mut(),
            instance(),
            std::ptr::null(),
        );
        send(tip, TTM_SETMAXTIPWIDTH, 0, 400);
        tip
    }
}

/// Answers a tooltip's request for its text. Returns true if it was ours.
pub fn on_tip_text(wi: usize, lp: LPARAM) -> bool {
    unsafe {
        let nm = &mut *(lp as *mut NMTTDISPINFOW);
        if nm.hdr.hwndFrom != app().windows[wi].ui.chrome.tip {
            return false;
        }
        let i = nm.hdr.idFrom;
        let Some((h, _)) = app().windows[wi].ui.chrome.items.get(i).copied() else {
            return true;
        };
        let text = wide(&tip_text(wi, h));
        let n = text.len().min(nm.szText.len());
        nm.szText[..n].copy_from_slice(&text[..n]);
        nm.szText[nm.szText.len() - 1] = 0;
        nm.lpszText = nm.szText.as_mut_ptr();
        true
    }
}

pub fn set_hot(wi: usize, h: Option<Hit>) {
    let c = &mut app().windows[wi].ui.chrome;
    if c.hot != h {
        c.hot = h;
        unsafe { InvalidateRect(app().windows[wi].hwnd, std::ptr::null(), 0) };
    }
}

pub fn track_leave(hwnd: HWND, wi: usize) {
    let c = &mut app().windows[wi].ui.chrome;
    if !c.tracking {
        let mut t = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        unsafe { TrackMouseEvent(&mut t) };
        c.tracking = true;
    }
}

// ---- painting ----------------------------------------------------------------------------------

pub(crate) struct G {
    pub(crate) g: *mut GpGraphics,
}

impl G {
    pub(crate) unsafe fn new(hdc: HDC) -> G {
        let mut g = std::ptr::null_mut();
        GdipCreateFromHDC(hdc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        G { g }
    }

    pub(crate) unsafe fn fill_rect(&self, color: u32, r: &RECT) {
        let mut b = std::ptr::null_mut();
        GdipCreateSolidFill(color, &mut b);
        GdipFillRectangle(
            self.g,
            b as _,
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
        );
        GdipDeleteBrush(b as _);
    }

    /// A rectangle with rounded corners; `bottom_square` keeps the bottom corners square,
    /// for the active tab.
    pub(crate) unsafe fn fill_round(&self, color: u32, r: &RECT, rad: f32, bottom_square: bool) {
        let mut p = std::ptr::null_mut();
        GdipCreatePath(FillModeAlternate, &mut p);
        let (l, t, rr, b) = (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
        let d = rad * 2.0;
        GdipAddPathArc(p, l, t, d, d, 180.0, 90.0);
        GdipAddPathArc(p, rr - d, t, d, d, 270.0, 90.0);
        if bottom_square {
            GdipAddPathLine(p, rr, b, l, b);
        } else {
            GdipAddPathArc(p, rr - d, b - d, d, d, 0.0, 90.0);
            GdipAddPathArc(p, l, b - d, d, d, 90.0, 90.0);
        }
        GdipClosePathFigure(p);
        let mut br = std::ptr::null_mut();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPath(self.g, br as _, p);
        GdipDeleteBrush(br as _);
        GdipDeletePath(p);
    }

    pub(crate) unsafe fn pen(&self, color: u32, width: f32) -> Pen {
        let mut p = std::ptr::null_mut();
        GdipCreatePen1(color, width, UnitPixel, &mut p);
        GdipSetPenStartCap(p, LineCapRound);
        GdipSetPenEndCap(p, LineCapRound);
        GdipSetPenLineJoin(p, LineJoinRound);
        Pen { p, g: self.g }
    }
}

impl Drop for G {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.g) };
    }
}

/// A pen with drawing helpers in a 20-unit design grid placed at (ox, oy) with scale k.
pub(crate) struct Pen {
    pub(crate) p: *mut GpPen,
    g: *mut GpGraphics,
}

impl Drop for Pen {
    fn drop(&mut self) {
        unsafe { GdipDeletePen(self.p) };
    }
}

pub(crate) struct Grid {
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    pub(crate) k: f32,
}

impl Grid {
    fn x(&self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    fn y(&self, v: f32) -> f32 {
        self.oy + v * self.k
    }
}

impl Pen {
    pub(crate) unsafe fn line(&self, g: &Grid, x1: f32, y1: f32, x2: f32, y2: f32) {
        GdipDrawLine(self.g, self.p, g.x(x1), g.y(y1), g.x(x2), g.y(y2));
    }
    pub(crate) unsafe fn poly(&self, g: &Grid, pts: &[(f32, f32)], closed: bool) {
        let mut v: Vec<PointF> = pts.iter().map(|(x, y)| PointF { X: g.x(*x), Y: g.y(*y) }).collect();
        if closed {
            v.push(v[0]);
        }
        GdipDrawLines(self.g, self.p, v.as_ptr(), v.len() as i32);
    }
    unsafe fn arc(&self, g: &Grid, cx: f32, cy: f32, r: f32, start: f32, sweep: f32) {
        GdipDrawArc(
            self.g,
            self.p,
            g.x(cx - r),
            g.y(cy - r),
            2.0 * r * g.k,
            2.0 * r * g.k,
            start,
            sweep,
        );
    }
    unsafe fn bezier(&self, g: &Grid, p: [(f32, f32); 4]) {
        GdipDrawBezier(
            self.g,
            self.p,
            g.x(p[0].0),
            g.y(p[0].1),
            g.x(p[1].0),
            g.y(p[1].1),
            g.x(p[2].0),
            g.y(p[2].1),
            g.x(p[3].0),
            g.y(p[3].1),
        );
    }
    unsafe fn circle(&self, g: &Grid, cx: f32, cy: f32, r: f32) {
        GdipDrawEllipse(self.g, self.p, g.x(cx - r), g.y(cy - r), 2.0 * r * g.k, 2.0 * r * g.k);
    }
}

unsafe fn dot(gr: &G, color: u32, g: &Grid, cx: f32, cy: f32, r: f32) {
    let mut b = std::ptr::null_mut();
    GdipCreateSolidFill(color, &mut b);
    GdipFillEllipse(gr.g, b as _, g.x(cx - r), g.y(cy - r), 2.0 * r * g.k, 2.0 * r * g.k);
    GdipDeleteBrush(b as _);
}

/// A stadium (rounded bar) of the given length and radius, centred at (cx, cy), at an angle.
fn stadium(cx: f32, cy: f32, len: f32, rad: f32, deg: f32) -> Vec<(f32, f32)> {
    let a = deg.to_radians();
    let (dx, dy) = (a.cos(), a.sin());
    let half = len / 2.0 - rad;
    let mut pts = Vec::new();
    for (sx, base) in [(1.0f32, -90.0f32), (-1.0, 90.0)] {
        let (ex, ey) = (cx + dx * half * sx, cy + dy * half * sx);
        for i in 0..=8 {
            let t = (deg + base + 180.0 * i as f32 / 8.0).to_radians();
            pts.push((ex + rad * t.cos(), ey + rad * t.sin()));
        }
    }
    pts
}

/// Draws an icon in a box of `size` pixels whose top-left is (x, y).
pub(crate) unsafe fn draw_icon(gr: &G, act: Action, x: f32, y: f32, size: f32, color: u32) {
    use Action::*;
    let k = size / 20.0;
    let g = Grid { ox: x, oy: y, k };
    let thin = gr.pen(color, (1.35 * k).max(1.0));
    let heavy = gr.pen(color, (2.1 * k).max(1.5));
    match act {
        Bold => {
            heavy.line(&g, 6.0, 3.5, 6.0, 16.5);
            heavy.poly(&g, &[(6.0, 3.5), (10.5, 3.5)], false);
            heavy.arc(&g, 10.5, 6.75, 3.25, 270.0, 180.0);
            heavy.poly(&g, &[(10.5, 10.0), (6.0, 10.0)], false);
            heavy.poly(&g, &[(6.0, 10.0), (11.0, 10.0)], false);
            heavy.arc(&g, 11.0, 13.25, 3.25, 270.0, 180.0);
            heavy.poly(&g, &[(11.0, 16.5), (6.0, 16.5)], false);
        }
        Italic => {
            thin.line(&g, 12.0, 3.5, 8.0, 16.5);
            thin.line(&g, 9.0, 3.5, 15.0, 3.5);
            thin.line(&g, 5.0, 16.5, 11.0, 16.5);
        }
        StylesMenu => {
            thin.line(&g, 3.5, 4.0, 3.5, 16.0);
            thin.line(&g, 11.5, 4.0, 11.5, 16.0);
            thin.line(&g, 3.5, 10.0, 11.5, 10.0);
            // A small "1" beside it, for headings.
            thin.poly(&g, &[(14.5, 12.0), (16.5, 10.5), (16.5, 16.0)], false);
        }
        BulletedList => {
            for yy in [5.0, 10.0, 15.0] {
                dot(gr, color, &g, 4.0, yy, 1.4);
                thin.line(&g, 8.0, yy, 17.0, yy);
            }
        }
        NumberedList => {
            for (n, yy) in [(1, 5.0f32), (2, 10.0), (3, 15.0)] {
                for t in 0..n {
                    let tx = 2.5 + t as f32 * 1.8;
                    thin.line(&g, tx, yy - 1.6, tx, yy + 1.6);
                }
                thin.line(&g, 9.0, yy, 17.0, yy);
            }
        }
        InsertLink => {
            thin.poly(&g, &stadium(7.2, 12.8, 9.5, 2.6, -45.0), true);
            thin.poly(&g, &stadium(12.8, 7.2, 9.5, 2.6, -45.0), true);
        }
        TrashNote => {
            thin.line(&g, 3.5, 5.5, 16.5, 5.5);
            thin.poly(&g, &[(8.0, 5.5), (8.0, 3.0), (12.0, 3.0), (12.0, 5.5)], false);
            thin.poly(&g, &[(5.0, 5.5), (6.0, 17.0), (14.0, 17.0), (15.0, 5.5)], false);
            thin.line(&g, 8.5, 8.5, 8.75, 14.0);
            thin.line(&g, 11.5, 8.5, 11.25, 14.0);
        }
        ClearFormatting => {
            thin.line(&g, 3.5, 4.0, 13.5, 4.0);
            thin.line(&g, 8.5, 4.0, 8.5, 16.0);
            thin.line(&g, 12.5, 12.0, 17.0, 16.5);
            thin.line(&g, 17.0, 12.0, 12.5, 16.5);
        }
        Undo | Redo => {
            let m = |v: f32| if act == Redo { 20.0 - v } else { v };
            thin.bezier(&g, [(m(15.5), 15.5), (m(15.5), 7.0), (m(10.0), 7.0), (m(4.5), 7.0)]);
            thin.poly(&g, &[(m(7.5), 4.0), (m(4.5), 7.0), (m(7.5), 10.0)], false);
        }
        Find | Replace => {
            thin.circle(&g, 8.5, 8.5, 5.0);
            thin.line(&g, 12.2, 12.2, 17.0, 17.0);
            if act == Replace {
                thin.poly(&g, &[(6.5, 8.5), (10.5, 8.5)], false);
                thin.poly(&g, &[(9.0, 7.0), (10.5, 8.5), (9.0, 10.0)], false);
            }
        }
        Save => {
            thin.poly(
                &g,
                &[(3.5, 3.5), (13.5, 3.5), (16.5, 6.5), (16.5, 16.5), (3.5, 16.5)],
                true,
            );
            thin.poly(&g, &[(6.5, 3.5), (6.5, 7.5), (12.5, 7.5), (12.5, 3.5)], false);
            thin.poly(&g, &[(6.0, 16.5), (6.0, 11.0), (14.0, 11.0), (14.0, 16.5)], false);
        }
        Open => {
            thin.poly(
                &g,
                &[(3.0, 5.0), (8.0, 5.0), (9.5, 7.0), (17.0, 7.0), (17.0, 15.5), (3.0, 15.5)],
                true,
            );
        }
        NewTab => {
            thin.line(&g, 10.0, 4.5, 10.0, 15.5);
            thin.line(&g, 4.5, 10.0, 15.5, 10.0);
        }
        ToggleWordWrap => {
            thin.line(&g, 3.0, 5.0, 17.0, 5.0);
            thin.line(&g, 3.0, 15.0, 6.5, 15.0);
            thin.poly(&g, &[(3.0, 10.0), (13.5, 10.0)], false);
            thin.bezier(&g, [(13.5, 10.0), (17.5, 10.0), (17.5, 15.0), (13.5, 15.0)]);
            thin.line(&g, 13.5, 15.0, 10.0, 15.0);
            thin.poly(&g, &[(12.0, 13.0), (10.0, 15.0), (12.0, 17.0)], false);
        }
        ToggleMarkdownView => {
            thin.bezier(&g, [(2.0, 10.0), (6.0, 4.0), (14.0, 4.0), (18.0, 10.0)]);
            thin.bezier(&g, [(2.0, 10.0), (6.0, 16.0), (14.0, 16.0), (18.0, 10.0)]);
            thin.circle(&g, 10.0, 10.0, 2.6);
        }
        SessionManager => {
            thin.poly(&g, &[(6.5, 3.0), (16.5, 3.0), (16.5, 14.0), (6.5, 14.0)], true);
            thin.poly(&g, &[(3.5, 6.0), (3.5, 17.0), (13.5, 17.0)], false);
            thin.line(&g, 9.0, 7.0, 14.0, 7.0);
            thin.line(&g, 9.0, 10.0, 14.0, 10.0);
        }
        OpenSettings => {
            let mut pts = Vec::new();
            for t in 0..8 {
                let a = t as f32 * 45.0;
                for (da, r) in [(-17.0f32, 5.6f32), (-9.0, 7.6), (9.0, 7.6), (17.0, 5.6)] {
                    let rad = (a + da).to_radians();
                    pts.push((10.0 + r * rad.cos(), 10.0 + r * rad.sin()));
                }
            }
            thin.poly(&g, &pts, true);
            thin.circle(&g, 10.0, 10.0, 2.5);
        }
        FoldAll | UnfoldAll => {
            let (a, b) = if act == FoldAll { (8.0, 4.5) } else { (4.5, 8.0) };
            thin.poly(&g, &[(6.0, a), (10.0, b), (14.0, a)], false);
            thin.poly(&g, &[(6.0, 20.0 - a), (10.0, 20.0 - b), (14.0, 20.0 - a)], false);
            thin.line(&g, 3.5, 10.0, 16.5, 10.0);
        }
        _ => {}
    }
}

pub(crate) unsafe fn caption_glyph(gr: &G, h: Hit, r: &RECT, color: u32, maximized: bool, k: f32) {
    let pen = gr.pen(color, k.max(1.0));
    let cx = ((r.left + r.right) / 2) as f32;
    let cy = ((r.top + r.bottom) / 2) as f32;
    let u = (5.0 * k).round();
    let pt = |x: f32, y: f32| PointF { X: x, Y: y };
    match h {
        Hit::Minimize => {
            GdipDrawLine(gr.g, pen.p, cx - u, cy, cx + u, cy);
        }
        Hit::Maximize if maximized => {
            let o = (2.0 * k).round();
            GdipDrawRectangle(gr.g, pen.p, cx - u, cy - u + o, 2.0 * u - o, 2.0 * u - o);
            let back = [
                pt(cx - u + o, cy - u + o),
                pt(cx - u + o, cy - u),
                pt(cx + u, cy - u),
                pt(cx + u, cy + u - o),
                pt(cx + u - o, cy + u - o),
            ];
            GdipDrawLines(gr.g, pen.p, back.as_ptr(), back.len() as i32);
        }
        Hit::Maximize => {
            GdipDrawRectangle(gr.g, pen.p, cx - u, cy - u, 2.0 * u, 2.0 * u);
        }
        Hit::Close | Hit::TabClose(_) => {
            let u = if matches!(h, Hit::TabClose(_)) { (4.0 * k).round() } else { u };
            GdipDrawLine(gr.g, pen.p, cx - u, cy - u, cx + u, cy + u);
            GdipDrawLine(gr.g, pen.p, cx + u, cy - u, cx - u, cy + u);
        }
        _ => {}
    }
}

/// Paints all the chrome into the window's DC, double-buffered.
pub fn paint(wi: usize, hdc_out: HDC) {
    let a = app();
    let w = &a.windows[wi];
    let hwnd = w.hwnd;
    let c = &w.ui.chrome;
    let col = colors();
    let rc = client_rect(hwnd);
    let (width, height) = (rc.right.max(1), rc.bottom.max(1));
    let k = dpi_scale(hwnd);
    let s = |px: i32| scale(hwnd, px);
    let maximized = is_maximized(hwnd);
    unsafe {
        let hdc = CreateCompatibleDC(hdc_out);
        let bmp = CreateCompatibleBitmap(hdc_out, width, height);
        let old_bmp = SelectObject(hdc, bmp as _);
        {
            let gr = G::new(hdc);
            // Backgrounds: strip, then the bar and everything below it.
            gr.fill_rect(argb(col.strip), &rect(0, 0, width, c.title_h));
            gr.fill_rect(argb(col.bar), &rect(0, c.title_h, width, height));
            let div = argb(col.divider);
            gr.fill_rect(div, &rect(0, c.title_h + c.bar_h - 1, width, c.title_h + c.bar_h));
            if c.status_h > 0 {
                gr.fill_rect(div, &rect(0, c.status_top, width, c.status_top + 1));
            }
            if c.title_row.bottom > c.title_row.top {
                gr.fill_rect(argb(cref(a.palette.background)), &c.title_row);
            }
            let fill = |h: Hit, r: &RECT| {
                if c.pressed == Some(h) {
                    gr.fill_round(col.press | 0, r, 4.0 * k, false);
                    gr.fill_round(col.hover, r, 4.0 * k, false);
                } else if c.hot == Some(h) {
                    gr.fill_round(col.hover, r, 4.0 * k, false);
                }
            };
            for (h, r) in &c.items {
                match *h {
                    Hit::Home => {
                        if w.home {
                            gr.fill_round(argb(col.bar), r, 7.0 * k, true);
                        } else if c.hot == Some(*h) {
                            let mut hr = *r;
                            hr.top += s(3);
                            hr.bottom -= s(4);
                            gr.fill_round(col.hover, &hr, 5.0 * k, false);
                        }
                    }
                    Hit::Tab(i) => {
                        if i == w.active && !w.home {
                            gr.fill_round(argb(col.bar), r, 7.0 * k, true);
                        } else {
                            if c.hot == Some(*h) || c.hot == Some(Hit::TabClose(i)) {
                                let mut hr = *r;
                                hr.top += s(3);
                                hr.bottom -= s(4);
                                hr.left += s(2);
                                hr.right -= s(2);
                                gr.fill_round(col.hover, &hr, 5.0 * k, false);
                            }
                            // A thin divider between inactive tabs.
                            let next_active = i + 1 == w.active && !w.home;
                            if !next_active {
                                gr.fill_rect(
                                    div,
                                    &rect(r.right - 1, r.top + s(9), r.right, r.bottom - s(9)),
                                );
                            }
                        }
                    }
                    Hit::TabClose(i) => {
                        let show = (i == w.active && !w.home)
                            || c.hot == Some(Hit::Tab(i))
                            || c.hot == Some(*h);
                        if show {
                            if c.hot == Some(*h) {
                                gr.fill_round(col.hover, r, 4.0 * k, false);
                            }
                            caption_glyph(&gr, *h, r, argb(col.text), false, k);
                        }
                    }
                    Hit::Close => {
                        if c.hot == Some(*h) || c.pressed == Some(*h) {
                            let red = if c.pressed == Some(*h) { 0xFFC84031 } else { 0xFFC42B1C };
                            gr.fill_rect(red, r);
                            caption_glyph(&gr, *h, r, 0xFFFFFFFF, maximized, k);
                        } else {
                            let t = if c.active { col.text } else { col.subtle };
                            caption_glyph(&gr, *h, r, argb(t), maximized, k);
                        }
                    }
                    Hit::Minimize | Hit::Maximize => {
                        if c.hot == Some(*h) || c.pressed == Some(*h) {
                            gr.fill_rect(col.hover, r);
                        }
                        let t = if c.active { col.text } else { col.subtle };
                        caption_glyph(&gr, *h, r, argb(t), maximized, k);
                    }
                    Hit::NewTab => {
                        fill(*h, r);
                        let sz = 16.0 * k;
                        draw_icon(
                            &gr,
                            Action::NewTab,
                            (r.left + r.right) as f32 / 2.0 - sz / 2.0,
                            (r.top + r.bottom) as f32 / 2.0 - sz / 2.0,
                            sz,
                            argb(col.text),
                        );
                    }
                    Hit::Menu(_) => fill(*h, r),
                    Hit::Tool(i) => {
                        fill(*h, r);
                        let act = c.tools[i];
                        if has_icon(act) {
                            let sz = 20.0 * k;
                            let mut left = (r.left + r.right) as f32 / 2.0 - sz / 2.0;
                            if act == Action::StylesMenu {
                                left = r.left as f32 + 6.0 * k;
                                // The dropdown chevron.
                                let pen = gr.pen(argb(col.subtle), k.max(1.0));
                                let cx = r.right as f32 - 11.0 * k;
                                let cy = (r.top + r.bottom) as f32 / 2.0;
                                let pts = [
                                    PointF { X: cx - 3.5 * k, Y: cy - 1.75 * k },
                                    PointF { X: cx, Y: cy + 1.75 * k },
                                    PointF { X: cx + 3.5 * k, Y: cy - 1.75 * k },
                                ];
                                GdipDrawLines(gr.g, pen.p, pts.as_ptr(), 3);
                            }
                            draw_icon(
                                &gr,
                                act,
                                left,
                                (r.top + r.bottom) as f32 / 2.0 - sz / 2.0,
                                sz,
                                argb(col.text),
                            );
                        }
                    }
                    Hit::Session | Hit::Settings => {
                        fill(*h, r);
                        let act = if *h == Hit::Session {
                            Action::SessionManager
                        } else {
                            Action::OpenSettings
                        };
                        let sz = 20.0 * k;
                        draw_icon(
                            &gr,
                            act,
                            (r.left + r.right) as f32 / 2.0 - sz / 2.0,
                            (r.top + r.bottom) as f32 / 2.0 - sz / 2.0,
                            sz,
                            argb(col.text),
                        );
                    }
                    Hit::Status(i) => {
                        if c.hot == Some(*h) && (1..=5).contains(&i) {
                            gr.fill_rect(col.hover, r);
                        }
                    }
                }
            }
            for g in &c.gaps {
                let x = (g.left + g.right) / 2;
                gr.fill_rect(div, &rect(x, g.top + s(7), x + 1, g.bottom - s(7)));
            }
            // The app's icon at the left of the strip.
            let icon = LoadImageW(instance(), 1 as _, IMAGE_ICON, s(16), s(16), 0);
            if !icon.is_null() {
                drop(gr);
                let hr = rect_of(wi, Hit::Home).unwrap_or(rect(0, 0, s(40), c.title_h));
                DrawIconEx(
                    hdc,
                    (hr.left + hr.right - s(16)) / 2,
                    (hr.top + hr.bottom - s(16)) / 2,
                    icon as HICON,
                    s(16),
                    s(16),
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL,
                );
                DestroyIcon(icon as HICON);
            }
        }

        // Text, with GDI so it gets ClearType.
        SetBkMode(hdc, TRANSPARENT as i32);
        let old_font = SelectObject(hdc, c.font as _);
        let draw = |text: &str, r: &RECT, color: u32, flags: u32| {
            SetTextColor(hdc, cref(color));
            let mut t = wide(text);
            let mut rr = *r;
            DrawTextW(
                hdc,
                t.as_mut_ptr(),
                (t.len() - 1) as i32,
                &mut rr,
                flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
        };
        for (h, r) in &c.items {
            match *h {
                Hit::Tab(i) => {
                    let Some(t) = w.tabs.get(i) else { continue };
                    let mut tr = *r;
                    tr.left += s(12);
                    tr.right -= s(36);
                    let paired = w
                        .split
                        .is_some_and(|(first, second)| first == t.id || second == t.id);
                    let color = if i == w.active && !w.home && c.active {
                        col.text
                    } else {
                        col.subtle
                    };
                    let label = if paired {
                        format!("↔ {}", t.label())
                    } else {
                        t.label()
                    };
                    draw(&label, &tr, color, DT_LEFT | DT_END_ELLIPSIS);
                }
                Hit::Menu(i) => {
                    if let Some(m) = a.settings.menus.get(i) {
                        draw(&m.name, r, col.text, DT_CENTER);
                    }
                }
                Hit::Tool(i) => {
                    let act = c.tools[i];
                    if !has_icon(act) {
                        SelectObject(hdc, c.small_font as _);
                        draw(act.label().trim_end_matches('…'), r, col.text, DT_CENTER);
                        SelectObject(hdc, c.font as _);
                    }
                }
                Hit::Status(i) => {
                    if let Some(p) = c.status_parts.get(i) {
                        SelectObject(hdc, c.small_font as _);
                        let mut tr = *r;
                        tr.left += s(12);
                        draw(p, &tr, col.subtle, DT_LEFT | DT_END_ELLIPSIS);
                        SelectObject(hdc, c.font as _);
                    }
                }
                _ => {}
            }
        }
        // The status message takes the rest of the bar.
        if c.status_h > 0 {
            if let Some(p) = c.status_parts.get(STATUS_WIDTHS.len()) {
                let left = c
                    .items
                    .iter()
                    .filter_map(|(h, r)| matches!(h, Hit::Status(_)).then_some(r.right))
                    .max()
                    .unwrap_or(0);
                SelectObject(hdc, c.small_font as _);
                draw(
                    p,
                    &rect(left + s(12), c.status_top, width - s(12), height),
                    col.subtle,
                    DT_LEFT | DT_END_ELLIPSIS,
                );
            }
        }
        SelectObject(hdc, old_font);
        BitBlt(hdc_out, 0, 0, width, height, hdc, 0, 0, SRCCOPY);
        SelectObject(hdc, old_bmp);
        DeleteObject(bmp as _);
        DeleteDC(hdc);
    }
}

/// Status parts that can be clicked, and what they do.
pub fn status_action(i: usize) -> Option<Action> {
    match i {
        1 => Some(Action::CycleCount),
        2 => Some(Action::ToggleMarkdownView),
        3 => Some(Action::ZoomReset),
        4 => Some(Action::CycleLineEnding),
        5 => Some(Action::CycleEncoding),
        _ => None,
    }
}
