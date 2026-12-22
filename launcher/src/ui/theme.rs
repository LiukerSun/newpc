use super::*;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

pub(super) unsafe fn dark_frame(hwnd: HWND) {
    let on = 1i32;
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &on as *const _ as _,
        4,
    );
}

pub const WIDTH: i32 = 1032;
pub const TOP: i32 = 142;
pub const ROW: i32 = 72;
pub const FOOT: i32 = 92;
pub(super) const CANVAS: u32 = 0x101620;
const RAIL: u32 = 0x0b1019;
pub const PANEL: u32 = 0x171f2c;
const HEAD: u32 = 0x1e2837;
pub(super) const LINE: u32 = 0x2a3648;
pub(super) const INK: u32 = 0xf2f6fc;
pub(super) const MUTED: u32 = 0xa5b3c7;
pub(super) const GREEN: u32 = 0x61e0af;
pub(super) const TINT: u32 = 0x173832;
pub(super) const ERROR: u32 = 0xff9b98;
pub(super) const EDGE: u32 = 0x536680;

pub fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub unsafe fn font(size: i32, weight: u32, face: &str) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide(face).as_ptr(),
    )
}
pub(super) unsafe fn panel(dc: HDC, r: RECT, radius: i32, bg: u32, border: u32) {
    let brush = CreateSolidBrush(color(bg));
    let pen = CreatePen(PS_SOLID, 1, color(border));
    let old = SelectObject(dc, brush);
    let prev = SelectObject(dc, pen);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, prev);
    SelectObject(dc, old);
    DeleteObject(brush);
    DeleteObject(pen);
}
pub(super) unsafe fn label(
    dc: HDC,
    mut r: RECT,
    s: &str,
    size: i32,
    bold: bool,
    ink: u32,
    center: bool,
) {
    let face = if s
        .chars()
        .next()
        .is_some_and(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))
    {
        "Segoe MDL2 Assets"
    } else if s.is_ascii() {
        if bold {
            "Segoe UI Semibold"
        } else {
            "Segoe UI"
        }
    } else {
        "Microsoft YaHei UI"
    };
    let f = font(size, if bold { 600 } else { 400 }, face);
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color(ink));
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_SINGLELINE
            | DT_VCENTER
            | DT_NOPREFIX
            | DT_END_ELLIPSIS
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(f);
}

pub(super) struct Columns {
    pub source: i32,
    pub status: i32,
    pub action: i32,
}

pub(super) fn columns(w: i32) -> Columns {
    let action = w - 112;
    let status = action - (w / 4).clamp(132, 260);
    let source = status - (w / 6).clamp(88, 160);
    Columns {
        source,
        status,
        action,
    }
}

pub(super) unsafe fn fill(dc: HDC, r: RECT, rgb: u32) {
    let brush = GetStockObject(DC_BRUSH as i32);
    SetDCBrushColor(dc, color(rgb));
    FillRect(dc, &r, brush as HBRUSH);
}

unsafe fn logo(dc: HDC) {
    panel(dc, rect(22, 28, 38, 38), 18, GREEN, GREEN);
    let pen = CreatePen(PS_SOLID, 3, color(RAIL));
    let prev = SelectObject(dc, pen);
    MoveToEx(dc, 32, 40, null_mut());
    LineTo(dc, 39, 47);
    LineTo(dc, 32, 54);
    MoveToEx(dc, 42, 54, null_mut());
    LineTo(dc, 51, 54);
    SelectObject(dc, prev);
    DeleteObject(pen);
}

pub unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut r = zeroed();
    GetClientRect(hwnd, &mut r);
    let tab = Tab::current(hwnd);
    let side = rail(r.right);
    let [x, top, w, _] = placement(11, r.right, r.bottom, tab);
    let foot = r.bottom - FOOT;
    fill(dc, r, CANVAS);
    fill(dc, rect(0, 0, side, r.bottom), RAIL);
    fill(dc, rect(side - 1, 0, 1, r.bottom), LINE);
    logo(dc);
    label(
        dc,
        rect(70, 21, side - 72, 50),
        "NewPC",
        24,
        true,
        INK,
        false,
    );
    label(
        dc,
        rect(26, 78, side - 34, 34),
        "安装中心",
        13,
        false,
        MUTED,
        false,
    );
    fill(dc, rect(20, foot, side - 40, 1), LINE);
    let ready = winget::available();
    let dot = if ready { GREEN } else { 0xf4bd6a };
    panel(dc, rect(23, foot + 24, 8, 8), 8, dot, dot);
    label(
        dc,
        rect(39, foot + 13, side - 42, 30),
        if ready {
            "WinGet 已就绪"
        } else {
            "WinGet 按需补装"
        },
        13,
        false,
        MUTED,
        false,
    );
    label(
        dc,
        rect(23, foot + 42, side - 26, 30),
        &update::badge(),
        13,
        false,
        MUTED,
        false,
    );
    label(
        dc,
        rect(x, 14, w - 250, 42),
        if tab == Tab::Dev {
            "开发环境"
        } else {
            "常用软件"
        },
        25,
        true,
        INK,
        false,
    );
    if tab == Tab::Apps {
        label(dc, rect(x, 96, 86, 36), "安装根目录", 15, true, INK, false);
        let focus = GetFocus() == GetDlgItem(hwnd, 8);
        panel(
            dc,
            rect(x + 96, 96, w - 261, 38),
            12,
            PANEL,
            if focus { GREEN } else { EDGE },
        );
    }
    if !grid(tab, r.right, r.bottom) {
        let col = columns(w);
        panel(dc, rect(x, top - 40, w, 40), 16, HEAD, HEAD);
        fill(dc, rect(x, top - 12, w, 12), HEAD);
        for (offset, s) in [
            (
                18,
                if tab == Tab::Dev {
                    "开发环境与组件"
                } else {
                    "软件名称与 ID"
                },
            ),
            (
                col.source,
                if tab == Tab::Dev {
                    "版本管理"
                } else {
                    "来源"
                },
            ),
            (col.status, "本机状态"),
            (col.action + 18, "操作"),
        ] {
            label(
                dc,
                rect(x + offset, top - 40, 126, 40),
                s,
                13,
                true,
                MUTED,
                false,
            );
        }
    }
    fill(dc, rect(side, foot, r.right - side, FOOT), PANEL);
    fill(dc, rect(side, foot, r.right - side, 1), LINE);
    EndPaint(hwnd, &ps);
}

pub(super) unsafe fn value(list: HWND, i: u32, col: i32) -> String {
    let mut buf = [0u16; 512];
    let mut item: LVITEMW = zeroed();
    item.iSubItem = col;
    item.pszText = buf.as_mut_ptr();
    item.cchTextMax = buf.len() as i32;
    let n = SendMessageW(
        list,
        LVM_GETITEMTEXTW,
        i as usize,
        &item as *const _ as isize,
    );
    String::from_utf16_lossy(&buf[..n as usize])
}

fn icon(name: &str) -> &'static [u8] {
    match name {
        "Go" => include_bytes!("../../assets/go.png"),
        "Rust" => include_bytes!("../../assets/rust.png"),
        "Python" => include_bytes!("../../assets/python.png"),
        "Node.js" => include_bytes!("../../assets/nodejs.png"),
        "Java" => include_bytes!("../../assets/java.png"),
        ".NET" => include_bytes!("../../assets/dotnetcore.png"),
        _ => &[],
    }
}

unsafe fn tool_icon(dc: HDC, name: &str, x: i32, y: i32, size: i32) {
    let bytes = icon(name);
    let h = CreateIconFromResourceEx(
        bytes.as_ptr(),
        bytes.len() as u32,
        1,
        0x30000,
        40,
        40,
        LR_DEFAULTCOLOR,
    );
    if !h.is_null() {
        panel(dc, rect(x, y, size, size), size / 2, 0xeff4fc, 0xeff4fc);
        let padding = (size - 40).max(8) / 2;
        DrawIconEx(
            dc,
            x + padding,
            y + padding,
            h,
            size - padding * 2,
            size - padding * 2,
            0,
            null_mut(),
            DI_NORMAL,
        );
        DestroyIcon(h);
    }
}

fn status_style(state: &str) -> (u32, u32) {
    match state {
        "安装失败" => (ERROR, 0x472933),
        "未检测到" => (0xc0cce0, 0x2a3649),
        s if s.starts_with("已检测") || s.starts_with("已安装") || s == "安装完成" => {
            (GREEN, TINT)
        }
        s if s.starts_with("缺少") || s == "待复检" => (0xffc673, 0x433421),
        _ => (0x96c7ff, 0x213757),
    }
}

unsafe fn card(d: &DRAWITEMSTRUCT, hover: bool) {
    let id = d.CtlID as usize;
    let index = (id - CARDS.start) / CARD_PARTS.len();
    let part = CARD_PARTS[(id - CARDS.start) % CARD_PARTS.len()];
    let list = GetDlgItem(GetParent(d.hwndItem), 11);
    let text = |col| value(list, index as u32, col);
    let dc = d.hDC;
    let w = d.rcItem.right;
    let h = d.rcItem.bottom;
    let on = checked(list, index);
    let focus = d.itemState & ODS_FOCUS != 0;
    let off = d.itemState & ODS_DISABLED != 0;
    let hot = hover && !off;
    let bg = if on {
        0x15332f
    } else if hot {
        0x202e41
    } else {
        PANEL
    };
    let edge = if focus {
        INK
    } else if on {
        GREEN
    } else if hot {
        EDGE
    } else {
        LINE
    };
    fill(dc, d.rcItem, CANVAS);
    if part != TOGGLE {
        let picker = part == CHOOSE;
        panel(
            dc,
            rect(if picker { 0 } else { -20 }, -20, w + 20, h + 20),
            26,
            if hot { 0x263c48 } else { bg },
            edge,
        );
        fill(
            dc,
            rect(if picker { 17 } else { 0 }, 0, w - 17, 1),
            if on { 0x30594e } else { LINE },
        );
        if picker {
            let version = text(2);
            let ink = if off {
                MUTED
            } else if hot || version != "选择版本" {
                GREEN
            } else {
                0xc7d8ee
            };
            label(
                dc,
                rect(19, 0, w - 43, h - 1),
                &version,
                14,
                true,
                ink,
                false,
            );
            label(
                dc,
                rect(w - 31, 0, 20, h - 1),
                "\u{e70d}",
                12,
                false,
                ink,
                true,
            );
            fill(
                dc,
                rect(w - 1, 13, 1, h - 26),
                if on { 0x30594e } else { LINE },
            );
            return;
        }
        let action = text(4);
        let (verb, glyph) = match action.as_str() {
            "安装" => ("安装", "\u{e896}"),
            "官网" => ("官网", "\u{e8a7}"),
            "详情" => ("详情", "\u{e946}"),
            _ => ("处理中", ""),
        };
        let ink = if off {
            MUTED
        } else if action == "安装" || hot {
            GREEN
        } else {
            0xc7d8ee
        };
        label(dc, rect(w - 90, 0, 54, h - 1), verb, 14, true, ink, true);
        label(dc, rect(w - 39, 0, 21, h - 1), glyph, 14, false, ink, true);
        return;
    }
    panel(dc, rect(0, 0, w, h + 20), 26, bg, edge);
    let name = text(0);
    let state = text(3);
    let small = h < 150;
    let size = if small { 42 } else { 54 };
    let top = if small { 12 } else { 20 };
    tool_icon(dc, &name, 19, top, size);
    let (ink, tint) = status_style(&state);
    let chipw = if state.chars().count() > 7 {
        (w - size - 48).min(148)
    } else {
        94
    };
    let pill = rect(w - chipw - 17, top + (size - 26) / 2, chipw, 26);
    panel(dc, pill, 26, tint, tint);
    panel(dc, rect(pill.left + 11, pill.top + 10, 6, 6), 6, ink, ink);
    label(
        dc,
        rect(pill.left + 20, pill.top, chipw - 24, 26),
        &state,
        13,
        false,
        ink,
        true,
    );
    let y = top + size + (h - size - top - 62).max(0) / 2;
    label(dc, rect(19, y, w - 60, 33), &name, 22, true, INK, false);
    label(
        dc,
        rect(19, y + 33, w - 32, 22),
        &text(1),
        14,
        false,
        MUTED,
        false,
    );
    if !off || on {
        let check = rect(w - 39, y + 7, 20, 20);
        panel(
            dc,
            check,
            9,
            if on { GREEN } else { bg },
            if hot || on { GREEN } else { 0x8192aa },
        );
        if on {
            label(dc, check, "\u{e73e}", 13, false, RAIL, true);
        }
    }
}

unsafe fn row(d: &DRAWITEMSTRUCT) {
    if d.itemID == u32::MAX {
        return;
    }
    let dc = d.hDC;
    let list = d.hwndItem;
    let mut r = zeroed();
    GetWindowRect(list, &mut r);
    let w = r.right - r.left;
    let c = columns(w);
    let y = d.rcItem.top;
    let on = checked(list, d.itemID as usize);
    let active = d.itemState & ODS_SELECTED != 0;
    let focus = d.itemState & ODS_FOCUS != 0 && GetFocus() == list;
    let get = |col| value(list, d.itemID, col);
    let name = get(0);
    let state = get(3);
    let action = get(4);
    let dev = Tab::current(GetParent(list)) == Tab::Dev;
    let installed =
        state.starts_with("已检测") || state.starts_with("已安装") || state == "安装完成";
    let locked = dev && (installed || state == "待复检");
    let bg = if on {
        0x17342f
    } else if active {
        0x212e40
    } else {
        PANEL
    };
    fill(dc, rect(0, y, w, ROW), bg);
    fill(dc, rect(0, y + ROW - 1, w, 1), LINE);
    if focus || on {
        fill(
            dc,
            rect(0, y, if focus { 4 } else { 2 }, ROW - 1),
            if focus { INK } else { GREEN },
        );
    }
    if locked && state != "待复检" {
        label(dc, rect(14, y, 26, ROW), "\u{e73e}", 16, false, GREEN, true);
    } else if !locked {
        let ink = if on { GREEN } else { 0x8192aa };
        panel(
            dc,
            rect(18, y + 27, 18, 18),
            7,
            if on { GREEN } else { bg },
            ink,
        );
        if on {
            label(
                dc,
                rect(18, y + 27, 18, 18),
                "\u{e73e}",
                13,
                false,
                RAIL,
                true,
            );
        }
    }
    let mut left = 50;
    if dev {
        tool_icon(dc, &name, 52, y + 16, 40);
        left = 105;
    }
    label(
        dc,
        rect(left, y + 10, c.source - left - 10, 28),
        &name,
        17,
        true,
        INK,
        false,
    );
    label(
        dc,
        rect(left, y + 37, c.source - left - 10, 23),
        &get(1),
        13,
        false,
        MUTED,
        false,
    );
    label(
        dc,
        rect(
            c.source,
            y,
            c.status - c.source - if dev { 19 } else { 8 },
            ROW,
        ),
        &get(2),
        if dev { 13 } else { 14 },
        dev,
        if dev { GREEN } else { MUTED },
        false,
    );
    if dev {
        label(
            dc,
            rect(c.status - 20, y, 14, ROW),
            "\u{e70d}",
            10,
            false,
            GREEN,
            true,
        );
    }
    let ink = if installed {
        GREEN
    } else if state == "安装失败" {
        ERROR
    } else if state.starts_with("缺少") || state == "待复检" {
        0xf4bd6a
    } else if state == "未检测到" {
        MUTED
    } else {
        0x96c7ff
    };
    panel(dc, rect(c.status, y + 32, 8, 8), 8, ink, ink);
    label(
        dc,
        rect(c.status + 16, y, c.action - c.status - 22, ROW),
        if on && installed && !dev {
            "已安装 · 将重装"
        } else {
            &state
        },
        14,
        false,
        ink,
        false,
    );
    if !action.is_empty() {
        let direct = action == "安装";
        let link = action == "官网";
        if direct {
            panel(dc, rect(c.action, y + 18, 66, 36), 12, TINT, 0x357465);
        }
        let fg = if direct { GREEN } else { 0xb7cde8 };
        label(
            dc,
            rect(c.action, y, if link { 50 } else { 66 }, ROW),
            &action,
            14,
            true,
            fg,
            true,
        );
        if link {
            label(
                dc,
                rect(c.action + 43, y, 18, ROW),
                "\u{e8a7}",
                12,
                false,
                fg,
                true,
            );
        }
    }
}

pub unsafe fn draw(d: &DRAWITEMSTRUCT) {
    if d.CtlID == 11 {
        return row(d);
    }
    let dc = d.hDC;
    let r = d.rcItem;
    let id = d.CtlID as usize;
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), buf.len() as i32);
    let title = String::from_utf16_lossy(&buf[..n as usize]);
    let primary = id == 4;
    let utility = matches!(id, SETUP | UPDATE);
    let nav = utility || matches!(id, NAV_DEV | NAV_APPS);
    let selected =
        !utility && nav && (id == NAV_DEV) == (Tab::current(GetParent(d.hwndItem)) == Tab::Dev);
    let pressed = d.itemState & ODS_SELECTED != 0;
    let off = d.itemState & ODS_DISABLED != 0;
    let focus = d.itemState & ODS_FOCUS != 0;
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    let hover = WindowFromPoint(pt) == d.hwndItem;
    if CARDS.contains(&id) {
        return card(d, hover);
    }
    let base = if nav {
        RAIL
    } else if matches!(id, 3 | 4) {
        PANEL
    } else {
        CANVAS
    };
    fill(dc, r, base);
    let bg = if off {
        if nav {
            RAIL
        } else {
            HEAD
        }
    } else if primary {
        if pressed {
            0x44c79b
        } else if hover {
            0x86f4c7
        } else {
            GREEN
        }
    } else if pressed || selected {
        TINT
    } else if hover {
        LINE
    } else if nav || id == 3 {
        base
    } else {
        PANEL
    };
    let fg = if off {
        0x8c9bb1
    } else if primary {
        0x09251e
    } else if selected || hover || (id == UPDATE && title == "更新可用") {
        GREEN
    } else if nav || id == 3 {
        MUTED
    } else {
        INK
    };
    let border = if focus {
        INK
    } else if nav || primary || off || id == 3 {
        bg
    } else if hover {
        GREEN
    } else {
        EDGE
    };
    panel(dc, r, 16, bg, border);
    if focus {
        let pen = CreatePen(PS_SOLID, 2, color(if primary { RAIL } else { INK }));
        let old = SelectObject(dc, pen);
        let brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        RoundRect(dc, 2, 2, r.right - 2, r.bottom - 2, 13, 13);
        SelectObject(dc, brush);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
    if nav {
        label(
            dc,
            rect(10, 0, 32, r.bottom),
            match id {
                NAV_DEV => "\u{e943}",
                NAV_APPS => "\u{e71d}",
                UPDATE => "\u{e895}",
                _ if title == "卸载程序" => "\u{e74d}",
                _ => "\u{e896}",
            },
            18,
            false,
            fg,
            true,
        );
        label(
            dc,
            rect(
                if utility { 42 } else { 48 },
                0,
                r.right - if utility { 44 } else { 50 },
                r.bottom,
            ),
            &title,
            if utility { 14 } else { 16 },
            selected,
            fg,
            false,
        );
    } else if id == 1 || (primary && title == "一键安装") {
        let x = if primary { 29 } else { 12 };
        label(
            dc,
            rect(x, 0, 23, r.bottom),
            if primary { "\u{e896}" } else { "\u{e72c}" },
            16,
            false,
            fg,
            true,
        );
        label(
            dc,
            rect(x + 29, 0, r.right - x - 30, r.bottom),
            &title,
            if primary { 16 } else { 14 },
            primary,
            fg,
            false,
        );
    } else {
        label(
            dc,
            r,
            &title,
            if primary { 16 } else { 14 },
            primary,
            fg,
            true,
        );
    }
}

pub unsafe fn static_colors(dc: HDC, id: i32) -> LRESULT {
    let bg = if matches!(id, 8 | 10 | 17) {
        PANEL
    } else {
        CANVAS
    };
    SetTextColor(dc, color(if matches!(id, 8 | 17) { INK } else { MUTED }));
    SetBkColor(dc, color(bg));
    SetDCBrushColor(dc, color(bg));
    GetStockObject(DC_BRUSH as i32) as LRESULT
}
