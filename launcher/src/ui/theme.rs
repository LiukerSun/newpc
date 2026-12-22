use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;

pub const WIDTH: i32 = 952;
pub const TOP: i32 = 270;
pub const ROW: i32 = 46;
pub const FOOT: i32 = 82;
const WHITE: u32 = 0xffffff;
const INK: u32 = 0x142f34;
const MUTED: u32 = 0x52666c;
const TEAL: u32 = 0x0f766e;
const LINE: u32 = 0xd8e6e5;
const CANVAS: u32 = 0xf3f8f8;

fn color(rgb: u32) -> u32 {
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
unsafe fn panel(dc: HDC, r: RECT, radius: i32, bg: u32, border: u32) {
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
unsafe fn label(dc: HDC, mut r: RECT, s: &str, size: i32, bold: bool, ink: u32, center: bool) {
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
// Give long installation messages half the additional space on wide windows.
pub(super) fn name_delta(dx: i32) -> i32 {
    if dx > 0 { dx / 2 } else { dx }
}
pub unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut r = zeroed();
    GetClientRect(hwnd, &mut r);
    let foot = r.bottom - FOOT;
    let dx = r.right - WIDTH;
    let shift = name_delta(dx);
    panel(dc, r, 0, CANVAS, CANVAS);
    panel(dc, rect(0, 0, r.right, 69), 0, WHITE, WHITE);
    panel(dc, rect(26, 15, 40, 40), 12, TEAL, TEAL);
    label(dc, rect(26, 15, 40, 40), "\u{e896}", 22, false, WHITE, true);
    label(dc, rect(78, 10, 95, 48), "NewPC", 27, true, INK, false);
    label(
        dc,
        rect(182, 12, 148, 46),
        "软件安装助手",
        16,
        false,
        MUTED,
        false,
    );
    label(
        dc,
        rect(710 + dx, 15, 88, 40),
        concat!("v", env!("CARGO_PKG_VERSION")),
        14,
        false,
        MUTED,
        true,
    );
    panel(dc, rect(24, 84, 904 + dx, 92), 18, WHITE, LINE);
    label(dc, rect(44, 99, 94, 34), "安装根目录", 15, true, INK, false);
    let focus = GetFocus() == GetDlgItem(hwnd, 8);
    panel(
        dc,
        rect(145, 97, 566 + dx, 36),
        10,
        WHITE,
        if focus { TEAL } else { 0xbccfce },
    );
    label(dc, rect(149, 97, 34, 36), "\u{ed25}", 16, false, TEAL, true);
    label(
        dc,
        rect(375, 137, r.right - 420, 28),
        "留空使用默认位置，指定后按软件名称创建子目录",
        14,
        false,
        MUTED,
        false,
    );
    panel(dc, rect(24, 192, 904 + dx, foot - 204), 18, WHITE, LINE);
    label(dc, rect(44, 193, 92, 45), "软件清单", 17, true, INK, false);
    panel(dc, rect(25, 238, 902 + dx, TOP - 238), 0, 0xe8f3f2, 0xe8f3f2);
    for (x, s) in [
        (72, "软件名称 / ID"),
        (392 + shift, "来源"),
        (498 + shift, "本机检测"),
        (722 + shift, "安装状态"),
    ] {
        label(
            dc,
            rect(x, 238, 190, TOP - 238),
            s,
            13,
            true,
            0x395b5b,
            false,
        );
    }
    panel(dc, rect(0, foot, r.right, FOOT), 0, WHITE, WHITE);
    label(
        dc,
        rect(26, foot + 21, 30, 40),
        "\u{e946}",
        18,
        false,
        TEAL,
        true,
    );
    EndPaint(hwnd, &ps);
}
unsafe fn value(list: HWND, i: u32, col: i32) -> String {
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
unsafe fn row(d: &DRAWITEMSTRUCT) {
    if d.itemID == u32::MAX {
        return;
    }
    let dc = d.hDC;
    let list = d.hwndItem;
    let mut client = zeroed();
    GetClientRect(GetParent(list), &mut client);
    let dx = client.right - WIDTH;
    let shift = name_delta(dx);
    let y = d.rcItem.top;
    let on = checked(list, d.itemID as usize);
    let active = d.itemState & ODS_SELECTED != 0;
    let bg = if on {
        0xe0f5ef
    } else if active {
        0xedf4fa
    } else {
        WHITE
    };
    let cols = |col| value(list, d.itemID, col);
    let installed = cols(3);
    let found = installed.starts_with("已");
    let state = cols(4);
    panel(dc, d.rcItem, 0, bg, bg);
    panel(
        dc,
        rect(1, y + 15, 16, 16),
        5,
        if on { TEAL } else { WHITE },
        if on { TEAL } else { 0x8fa9aa },
    );
    if on {
        label(
            dc,
            rect(1, y + 15, 16, 16),
            "\u{e73e}",
            12,
            false,
            WHITE,
            true,
        );
    }
    label(dc, rect(32, y + 2, 300 + shift, 22), &cols(0), 16, true, INK, false);
    label(
        dc,
        rect(32, y + 23, 300 + shift, 19),
        &cols(1),
        13,
        false,
        MUTED,
        false,
    );
    panel(dc, rect(352 + shift, y + 11, 66, 24), 9, 0xe9eff5, 0xe9eff5);
    label(
        dc,
        rect(352 + shift, y + 11, 66, 24),
        &cols(2),
        13,
        true,
        0x40566c,
        true,
    );
    let ink = if found { TEAL } else { 0x995000 };
    panel(dc, rect(458 + shift, y + 19, 8, 8), 8, ink, ink);
    label(
        dc,
        rect(475 + shift, y, 201, ROW),
        &installed,
        if installed.chars().count() > 22 {
            13
        } else {
            14
        },
        false,
        ink,
        false,
    );
    label(
        dc,
        rect(682 + shift, y, 165 + dx - shift, ROW),
        if on && state == "默认跳过" {
            "准备重装"
        } else {
            &state
        },
        14,
        false,
        if on && state == "默认跳过" {
            TEAL
        } else {
            MUTED
        },
        false,
    );
    panel(dc, rect(0, y + ROW - 1, 850 + dx, 1), 0, 0xeaf0f0, 0xeaf0f0);
    if d.itemState & ODS_FOCUS != 0 && GetFocus() == list {
        panel(dc, rect(23, y + 5, 3, ROW - 10), 2, TEAL, TEAL);
    }
}
pub unsafe fn draw(d: &DRAWITEMSTRUCT) {
    if d.CtlID == 11 {
        return row(d);
    }
    let dc = d.hDC;
    let r = d.rcItem;
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), buf.len() as i32);
    let title = String::from_utf16_lossy(&buf[..n as usize]);
    let primary = d.CtlID == 4;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let off = d.itemState & ODS_DISABLED != 0;
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    let hover = WindowFromPoint(pt) == d.hwndItem;
    let bg = if off {
        0xeff3f4
    } else if primary {
        if pressed {
            0xe16a14
        } else if hover {
            0xffa552
        } else {
            0xfb923c
        }
    } else if pressed {
        0xc2ede6
    } else if hover {
        0xe4f7f3
    } else {
        WHITE
    };
    let border = if d.itemState & ODS_FOCUS != 0 {
        INK
    } else if primary {
        bg
    } else if hover {
        TEAL
    } else {
        LINE
    };
    panel(dc, r, 12, bg, border);
    label(
        dc,
        r,
        &title,
        if primary { 16 } else { 14 },
        primary,
        if off {
            MUTED
        } else if primary {
            0x31200f
        } else {
            TEAL
        },
        true,
    );
}
pub unsafe fn static_colors(dc: HDC) -> LRESULT {
    SetTextColor(dc, color(MUTED));
    SetBkColor(dc, color(WHITE));
    GetStockObject(WHITE_BRUSH) as LRESULT
}
