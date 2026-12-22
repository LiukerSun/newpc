//! Modal confirmation and result views. The body is a selectable, read-only
//! native edit control so long diagnostics can be scrolled and copied.
use super::*;
use theme::{color, fill, label, panel, rect, CANVAS, ERROR, GREEN, INK, PANEL};

#[repr(C, align(4))]
struct Template {
    window: DLGTEMPLATE,
    menu_class_title: [u16; 3],
}

pub(super) struct Dialog<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub action: Option<&'a str>,
    pub error: bool,
}

pub(super) unsafe fn show(parent: HWND, data: Dialog<'_>) -> bool {
    modal(parent, Some(proc), &data as *const _ as isize) == IDOK as isize
}

pub(super) unsafe fn modal(parent: HWND, procedure: DLGPROC, data: LPARAM) -> isize {
    let template = Template {
        window: DLGTEMPLATE {
            style: WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN | DS_MODALFRAME as u32,
            cx: 300,
            cy: 150,
            ..zeroed()
        },
        menu_class_title: [0; 3],
    };
    DialogBoxIndirectParamW(
        GetModuleHandleW(null_mut()),
        &template.window,
        parent,
        procedure,
        data,
    )
}

pub(super) unsafe fn center(h: HWND, width: i32, height: i32, work: RECT) {
    let mut owner = zeroed();
    GetWindowRect(GetParent(h), &mut owner);
    let mut bounds = rect(0, 0, width, height);
    AdjustWindowRectEx(
        &mut bounds,
        GetWindowLongW(h, GWL_STYLE) as u32,
        0,
        GetWindowLongW(h, GWL_EXSTYLE) as u32,
    );
    let size = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    let x = ((owner.left + owner.right - size.0) / 2)
        .max(work.left)
        .min(work.right - size.0);
    let y = ((owner.top + owner.bottom - size.1) / 2)
        .max(work.top)
        .min(work.bottom - size.1);
    SetWindowPos(h, null_mut(), x, y, size.0, size.1, SWP_NOZORDER);
}
pub(super) unsafe fn child(
    h: HWND,
    font: isize,
    class: &str,
    title: &str,
    id: i32,
    style: u32,
    [x, y, cx, cy]: [i32; 4],
) -> HWND {
    let item = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        WS_CHILD | WS_TABSTOP | WS_VISIBLE | style,
        x,
        y,
        cx,
        cy,
        h,
        id as HMENU,
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    SendMessageW(item, WM_SETFONT, font as usize, 1);
    item
}

pub(super) unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            let data = &*(l as *const Dialog<'_>);
            SetWindowLongPtrW(h, GWLP_USERDATA, l);
            theme::dark_frame(h);
            set(h, "NewPC");
            let body = data.text.trim().replace("\r\n", "\n").replace('\n', "\r\n");
            let font = SendMessageW(GetDlgItem(GetParent(h), 10), WM_GETFONT, 0, 0);
            let dc = GetDC(h);
            let old = SelectObject(dc, font as HFONT);
            let mut measured = rect(0, 0, 470, 0);
            DrawTextW(
                dc,
                wide(&body).as_ptr(),
                -1,
                &mut measured,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            ReleaseDC(h, dc);
            let mut work = zeroed::<RECT>();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as _, 0);
            let max_height = (work.bottom - work.top - 260).clamp(104, 380);
            let body_h = (measured.bottom + 10).clamp(60, max_height);
            let (width, height) = (560, body_h + 186);
            center(h, width, height, work);
            let child = |class, title, id, style, x, y, cx, cy| {
                child(h, font, class, title, id, style, [x, y, cx, cy])
            };
            let scroll = if measured.bottom + 10 > body_h {
                WS_VSCROLL
            } else {
                0
            };
            child(
                "EDIT",
                &body,
                20,
                (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32 | scroll,
                40,
                92,
                width - 80,
                body_h,
            );
            let cancel = child(
                "BUTTON",
                if data.action.is_some() {
                    "取消"
                } else {
                    "关闭"
                },
                IDCANCEL,
                BS_OWNERDRAW as u32,
                if data.action.is_some() { 296 } else { 424 },
                height - 60,
                112,
                40,
            );
            if let Some(action) = data.action {
                child(
                    "BUTTON",
                    action,
                    IDOK,
                    BS_OWNERDRAW as u32,
                    420,
                    height - 60,
                    116,
                    40,
                );
            }
            SendMessageW(h, DM_SETDEFID, IDCANCEL as usize, 0);
            SetFocus(cancel);
            0
        }
        WM_PAINT => {
            let data = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Dialog<'_>;
            if data.is_null() {
                return 0;
            }
            let data = &*data;
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r = zeroed();
            GetClientRect(h, &mut r);
            fill(dc, r, CANVAS);
            let (accent, bg, glyph) = if data.error {
                (ERROR, 0x40272f, "\u{e7ba}")
            } else if data.action.is_none() {
                (GREEN, 0x173832, "\u{e73e}")
            } else {
                (GREEN, 0x173832, "\u{e896}")
            };
            panel(dc, rect(24, 18, 40, 40), 18, bg, bg);
            label(dc, rect(24, 18, 40, 40), glyph, 21, false, accent, true);
            label(
                dc,
                rect(78, 15, r.right - 100, 46),
                data.title,
                20,
                true,
                INK,
                false,
            );
            panel(
                dc,
                rect(24, 76, r.right - 48, r.bottom - 154),
                20,
                PANEL,
                theme::LINE,
            );
            EndPaint(h, &ps);
            1
        }
        WM_ERASEBKGND => 1,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = w as HDC;
            SetTextColor(dc, color(INK));
            SetBkColor(dc, color(PANEL));
            SetDCBrushColor(dc, color(PANEL));
            GetStockObject(DC_BRUSH as i32) as isize
        }
        WM_DRAWITEM => {
            let d = &*(l as *const DRAWITEMSTRUCT);
            let dc = d.hDC;
            let primary = d.CtlID == IDOK as u32;
            let focus = d.itemState & ODS_FOCUS != 0;
            let pressed = d.itemState & ODS_SELECTED != 0;
            let bg = match (primary, pressed) {
                (true, false) => GREEN,
                (true, true) => 0x44c79b,
                (false, true) => theme::LINE,
                _ => PANEL,
            };
            fill(dc, d.rcItem, CANVAS);
            panel(
                dc,
                d.rcItem,
                16,
                bg,
                if focus {
                    INK
                } else if primary {
                    bg
                } else {
                    theme::EDGE
                },
            );
            let mut text = [0u16; 64];
            let n = GetWindowTextW(d.hwndItem, text.as_mut_ptr(), 64);
            label(
                dc,
                d.rcItem,
                &String::from_utf16_lossy(&text[..n as usize]),
                15,
                true,
                if primary { CANVAS } else { INK },
                true,
            );
            1
        }
        WM_SETCURSOR if matches!(GetDlgCtrlID(w as HWND), IDOK | IDCANCEL) => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_COMMAND if matches!(w as u16 as i32, IDOK | IDCANCEL) && w >> 16 == 0 => {
            EndDialog(h, w as u16 as isize);
            1
        }
        WM_CLOSE => {
            EndDialog(h, IDCANCEL as isize);
            1
        }
        _ => 0,
    }
}
