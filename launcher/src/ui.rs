use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOPREFIX};
mod theme;
use super::*;
use std::{
    mem::zeroed,
    ptr::null_mut,
    sync::mpsc::{channel, Sender},
    thread,
};
use theme::{FOOT, ROW, TOP, WIDTH};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        LibraryLoader::GetModuleHandleW,
    },
    UI::{
        Controls::*,
        Shell::{
            SHBrowseForFolderW, SHGetPathFromIDListW, ShellExecuteW, BIF_EDITBOX,
            BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
        },
        WindowsAndMessaging::*,
    },
};
enum Event {
    Update(String),
    Loaded(Result<Vec<App>>),
    Progress(usize, String),
    Done(Vec<App>),
}
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
const MIN_WIDTH: i32 = 760;
const MIN_HEIGHT: i32 = TOP + 3 * ROW + 22 + FOOT;

fn placement(id: usize, width: i32, height: i32) -> [i32; 4] {
    let dx = width - WIDTH;
    let foot = height - FOOT;
    match id {
        1 => [808 + dx, 17, 120, 36],
        2 => [655 + dx, 199, 124, 32],
        3 => [790 + dx, 199, 117, 32],
        4 => [720 + dx, foot + 18, 208, 46],
        5 => [722 + dx, 97, 86, 36],
        6 => [818 + dx, 97, 90, 36],
        7 => [45, 138, 320, 26],
        8 => [185, 105, 510 + dx, 22],
        10 => [66, foot + 21, 630 + dx, 40],
        11 => [40, TOP, width - 80, foot - TOP - 19],
        12 => [147, 200, 300, 30],
        _ => unreachable!(),
    }
}

unsafe fn resize(hwnd: HWND) {
    let list = GetDlgItem(hwnd, 11);
    if list.is_null() {
        return;
    }
    let mut r = zeroed();
    GetClientRect(hwnd, &mut r);
    let dx = r.right - WIDTH;
    SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, (342 + theme::name_delta(dx)) as isize);
    SendMessageW(list, LVM_SETCOLUMNWIDTH, 4, (96 + dx - theme::name_delta(dx)) as isize);
    for id in [1, 2, 3, 4, 5, 6, 8, 10, 11] {
        let [x, y, w, h] = placement(id, r.right, r.bottom);
        MoveWindow(GetDlgItem(hwnd, id as i32), x, y, w, h, 1);
    }
    InvalidateRect(list, null_mut(), 1);
    InvalidateRect(hwnd, null_mut(), 0);
}

const ACTION: u32 = WM_APP + 3;
unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let mut bounds = theme::rect(0, 0, MIN_WIDTH, MIN_HEIGHT);
            AdjustWindowRect(&mut bounds, STYLE, 0);
            let info = &mut *(l as *mut MINMAXINFO);
            info.ptMinTrackSize.x = bounds.right - bounds.left;
            info.ptMinTrackSize.y = bounds.bottom - bounds.top;
            0
        }
        WM_SIZE if w != SIZE_MINIMIZED as usize => {
            resize(hwnd);
            0
        }
        WM_PAINT => {
            theme::paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => theme::static_colors(w as HDC),
        WM_NOTIFY if w == 11 => {
            let hdr = &*(l as *const NMHDR);
            let list = hdr.hwndFrom;
            let index = match hdr.code {
                NM_CLICK => {
                    let click = &*(l as *const NMITEMACTIVATE);
                    if click.ptAction.x < 32 {
                        click.iItem
                    } else {
                        -1
                    }
                }
                LVN_KEYDOWN if (*(l as *const NMLVKEYDOWN)).wVKey == 32 => {
                    SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize) as i32
                }
                _ => -1,
            };
            if index >= 0 {
                let i = index as usize;
                select(list, i, !checked(list, i));
                InvalidateRect(list, null_mut(), 0);
            }
            0
        }
        WM_MEASUREITEM if w == 11 => {
            (*(l as *mut MEASUREITEMSTRUCT)).itemHeight = ROW as u32;
            1
        }
        WM_DRAWITEM => {
            theme::draw(&*(l as *const DRAWITEMSTRUCT));
            1
        }
        WM_COMMAND if w as u16 == 8 => {
            InvalidateRect(hwnd, null_mut(), 0);
            0
        }
        WM_SETCURSOR if [1, 2, 3, 4, 5, 6, 7].contains(&GetDlgCtrlID(w as HWND)) => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }

        WM_COMMAND if w >> 16 == 0 => {
            PostMessageW(hwnd, ACTION, w, 0);
            0
        }
        WM_CLOSE => {
            PostMessageW(hwnd, ACTION, 99, 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
unsafe fn control(
    parent: HWND,
    class: &str,
    title: &str,
    id: usize,
    style: u32,
    font: HFONT,
) -> HWND {
    let mut client = zeroed();
    GetClientRect(parent, &mut client);
    let r = placement(id, client.right, client.bottom);
    let h = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        WS_CHILD | WS_VISIBLE | style | if class == "STATIC" { 0 } else { WS_TABSTOP },
        r[0],
        r[1],
        r[2],
        r[3],
        parent,
        id as HMENU,
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    SendMessageW(h, WM_SETFONT, font as usize, 1);
    h
}
unsafe fn set(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
}
unsafe fn browse(hwnd: HWND, edit: HWND) {
    if CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) < 0 {
        return;
    }
    let title = wide("选择安装根目录");
    let mut buf = [0u16; 260];
    let mut info: BROWSEINFOW = zeroed();
    info.hwndOwner = hwnd;
    info.pszDisplayName = buf.as_mut_ptr();
    info.lpszTitle = title.as_ptr();
    info.ulFlags = BIF_EDITBOX | BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS;
    let pidl = SHBrowseForFolderW(&info);
    if !pidl.is_null() {
        if SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0 {
            SetWindowTextW(edit, buf.as_ptr());
        }
        CoTaskMemFree(pidl.cast());
    }
    CoUninitialize();
}
unsafe fn cell(list: HWND, index: usize, col: i32, text: &str) {
    let mut buf = wide(text);
    let mut item: LVITEMW = zeroed();
    item.mask = LVIF_TEXT;
    item.iItem = index as i32;
    item.iSubItem = col;
    item.pszText = buf.as_mut_ptr();
    SendMessageW(
        list,
        if col == 0 {
            LVM_INSERTITEMW
        } else {
            LVM_SETITEMW
        },
        0,
        &item as *const _ as isize,
    );
}
unsafe fn select(list: HWND, i: usize, yes: bool) {
    let mut item: LVITEMW = zeroed();
    item.stateMask = LVIS_STATEIMAGEMASK;
    item.state = if yes { 8192 } else { 4096 };
    SendMessageW(list, LVM_SETITEMSTATE, i, &item as *const _ as isize);
}
unsafe fn checked(list: HWND, i: usize) -> bool {
    SendMessageW(list, LVM_GETITEMSTATE, i, LVIS_STATEIMAGEMASK as isize) == 8192
}
fn load(tx: Sender<Event>) {
    thread::spawn(move || {
        let _ = tx.send(Event::Loaded(catalog(SERVER).map(|mut list| {
            detect::scan(&mut list);
            list
        })));
    });
}
pub fn run() {
    unsafe {
        InitCommonControls();
        let instance = GetModuleHandleW(null_mut());
        let class = wide("NewPC3");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(window);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hbrBackground = (COLOR_BTNFACE + 1) as HBRUSH;
        RegisterClassW(&wc);
        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as _, 0);
        let rows = ((work.bottom - work.top - TOP - FOOT - 70) / ROW).clamp(3, 8);
        let foot = TOP + rows * ROW + 22;
        let style = STYLE;
        let mut bounds = theme::rect(0, 0, WIDTH, foot + FOOT);
        AdjustWindowRect(&mut bounds, style, 0);
        let outer_width = (work.right - work.left).min(bounds.right - bounds.left)
            .max(MIN_WIDTH + bounds.right - bounds.left - WIDTH);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(concat!(
                "NewPC ",
                env!("CARGO_PKG_VERSION"),
                "   ·   软件安装"
            ))
            .as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            outer_width,
            bounds.bottom - bounds.top,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }

        let font = theme::font(15, 400, "Microsoft YaHei UI");
        let button =
            |id, text: &str| control(hwnd, "BUTTON", text, id, BS_OWNERDRAW as u32, font);
        let sync = button(1, "同步清单");
        let root = control(
            hwnd,
            "EDIT",
            &location::saved(),
            8,
            ES_AUTOHSCROLL as u32,
            font,
        );
        let browse_btn = button(5, "浏览目录");
        let reset = button(6, "恢复默认");
        let fallback = control(
            hwnd,
            "BUTTON",
            "不支持指定目录时使用厂商默认目录",
            7,
            BS_AUTOCHECKBOX as u32,
            font,
        );
        let summary = control(
            hwnd,
            "STATIC",
            "正在检测…",
            12,
            SS_CENTERIMAGE,
            font,
        );
        let all = button(2, "选择未安装项");
        let site = button(3, "打开软件官网");
        let list = control(
            hwnd,
            "SysListView32",
            "",
            11,
            LVS_SHAREIMAGELISTS
                | LVS_REPORT
                | LVS_SINGLESEL
                | LVS_SHOWSELALWAYS
                | LVS_OWNERDRAWFIXED
                | LVS_NOCOLUMNHEADER,
            font,
        );
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize,
        );
        for (i, width) in [342, 106, 206, 100, 96].into_iter().enumerate() {
            let mut col: LVCOLUMNW = zeroed();
            col.mask = LVCF_WIDTH;
            col.cx = width;
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }

        // Anchor row height on both legacy and themed common controls.
        let spacer = ImageList_Create(1, ROW - 1, ILC_COLOR32, 1, 1);
        SendMessageW(
            list,
            LVM_SETIMAGELIST,
            LVSIL_SMALL as usize,
            spacer as isize,
        );
        let status = control(
            hwnd,
            "STATIC",
            "正在读取软件清单…",
            10,
            SS_CENTERIMAGE | SS_ENDELLIPSIS | SS_NOPREFIX,
            font,
        );
        let start = button(4, "静默安装  (0)");
        resize(hwnd);
        let mut last = None;
        let mut hovered = null_mut();
        let (tx, rx) = channel();
        let mut apps: Vec<App> = Vec::new();
        let mut busy = true;
        let enable = |yes: bool| {
            for h in [
                sync, list, all, start, site, root, browse_btn, reset, fallback,
            ] {
                EnableWindow(h, yes as i32);
            }
        };
        enable(false);
        ShowWindow(hwnd, SW_SHOW);
        SetTimer(hwnd, 1, 120, None);
        let updates = tx.clone();
        thread::spawn(move || {
            if let Some(tag) = crate::update::available() {
                let _ = updates.send(Event::Update(tag));
            }
        });
        load(tx.clone());
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER {
                while let Ok(evt) = rx.try_recv() {
                    match evt {
                        Event::Update(tag) => {
                            let prompt = format!("发现新版本 {tag}，是否用浏览器下载？\n下载后请手动运行新版。");
                            if MessageBoxW(hwnd, wide(&prompt).as_ptr(), wide("NewPC 更新").as_ptr(),
                                MB_YESNO | MB_ICONQUESTION) == IDYES {
                                let url = wide(&format!("{SERVER}/NewPC.exe"));
                                if ShellExecuteW(hwnd, wide("open").as_ptr(), url.as_ptr(),
                                    null_mut(), null_mut(), SW_SHOW) as isize <= 32 {
                                    set(status, "无法打开浏览器，请从官网下载新版");
                                }
                            }
                        }
                        Event::Loaded(result) => {
                            busy = false;
                            enable(true);
                            match result {
                                Err(e) => set(status, &e),
                                Ok(data) => {
                                    apps = data;
                                    for (i, p) in apps.iter().enumerate() {
                                        cell(list, i, 0, &p.name);
                                        cell(list, i, 1, &p.id);
                                        cell(list, i, 2, plan(p));
                                        cell(
                                            list,
                                            i,
                                            3,
                                            p.installed.as_deref().unwrap_or("未检测到"),
                                        );
                                        cell(
                                            list,
                                            i,
                                            4,
                                            if p.installed.is_some() {
                                                "默认跳过"
                                            } else {
                                                match plan(p) {
                                                    "EXE" => "安装时自动识别",
                                                    "WinGet" if !winget::available() => {
                                                        "需要补装 WinGet"
                                                    }
                                                    _ => "待安装",
                                                }
                                            },
                                        );
                                        select(list, i, p.selected && p.installed.is_none());
                                    }
                                    set(status, "勾选要安装的软件，已安装项可手动重装。");
                                }
                            }
                        }
                        Event::Progress(i, text) => {
                            cell(list, i, 4, &text);
                            set(status, &format!("{}   ·   {text}", apps[i].name));
                            SendMessageW(list, LVM_ENSUREVISIBLE, i, 0);
                        }
                        Event::Done(updated) => {
                            apps = updated;
                            for (i, p) in apps.iter().enumerate() {
                                cell(list, i, 3, p.installed.as_deref().unwrap_or("未检测到"));
                                if p.installed.is_some() {
                                    select(list, i, false)
                                }
                            }
                            busy = false;
                            enable(true);
                            set(status, "处理完成，请查看各项状态。");
                        }
                    }
                }

                let mut pt = zeroed();
                GetCursorPos(&mut pt);
                let hot = WindowFromPoint(pt);
                if hot != hovered {
                    for h in [sync, all, site, start, browse_btn, reset] {
                        if h == hot || h == hovered {
                            InvalidateRect(h, null_mut(), 0);
                        }
                    }
                    hovered = hot;
                }
                if busy {
                    last = None;
                } else {
                    let selected = (0..apps.len()).filter(|&i| checked(list, i)).count();
                    let found = apps.iter().filter(|p| p.installed.is_some()).count();
                    let missing =
                        (0..apps.len()).any(|i| apps[i].installed.is_none() && !checked(list, i));
                    let current = (
                        selected,
                        found,
                        apps.len(),
                        SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize),
                        missing,
                    );
                    if last != Some(current) {
                        set(
                            summary,
                            &format!(
                                "共 {} 项    ·    已安装 {}    ·    未安装 {}",
                                apps.len(),
                                found,
                                apps.len() - found
                            ),
                        );
                        set(start, &format!("静默安装  ({selected})"));
                        EnableWindow(start, (selected > 0) as i32);
                        EnableWindow(site, (current.3 >= 0) as i32);

                        set(
                            all,
                            if missing {
                                "选择未安装项"
                            } else {
                                "清空选择"
                            },
                        );
                        EnableWindow(all, (missing || selected > 0) as i32);
                        last = Some(current);
                    }
                }
            } else if msg.message == ACTION {
                if busy && !(msg.wParam == 99 && apps.is_empty()) {
                    continue;
                }
                match msg.wParam {
                    99 => {
                        DestroyWindow(hwnd);
                    }
                    1 => {
                        SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
                        apps.clear();
                        busy = true;
                        enable(false);
                        set(summary, "正在检测…");
                        set(start, "静默安装  (0)");
                        set(status, "正在同步…");
                        load(tx.clone());
                    }
                    2 => {
                        let yes = (0..apps.len())
                            .any(|i| apps[i].installed.is_none() && !checked(list, i));
                        for i in 0..apps.len() {
                            select(list, i, yes && apps[i].installed.is_none());
                        }
                    }
                    3 => {
                        let i =
                            SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize)
                                as usize;
                        if let Some(p) = apps.get(i).filter(|p| p.url.starts_with("https://")) {
                            ShellExecuteW(
                                hwnd,
                                wide("open").as_ptr(),
                                wide(&p.url).as_ptr(),
                                null_mut(),
                                null_mut(),
                                SW_SHOW,
                            );
                        } else {
                            set(status, "请选中有官网地址的软件行")
                        }
                    }
                    5 => browse(hwnd, root),
                    6 => {
                        set(root, "");
                        SendMessageW(fallback, BM_SETCHECK, 0, 0);
                        if let Err(e) = location::remember("") {
                            set(status, &e)
                        }
                    }
                    4 => {
                        let jobs: Vec<_> = apps
                            .iter()
                            .cloned()
                            .enumerate()
                            .filter(|(i, _)| checked(list, *i))
                            .collect();
                        if jobs.is_empty() {
                            set(status, "请勾选软件");
                            continue;
                        }
                        let mut buf = vec![0u16; GetWindowTextLengthW(root) as usize + 1];
                        let n = GetWindowTextW(root, buf.as_mut_ptr(), buf.len() as i32);
                        let text = String::from_utf16_lossy(&buf[..n as usize]);
                        let allow = SendMessageW(fallback, BM_GETCHECK, 0, 0) == 1;
                        let layout = match location::Layout::new(&text, allow, &apps) {
                            Ok(l) => l,
                            Err(e) => {
                                set(status, &e);
                                continue;
                            }
                        };
                        let mut prompt=format!("从 {} 静默安装 {} 项？\n服务器安装包将校验 SHA256。无法识别的 EXE 会跳过。",SERVER,jobs.len());
                        if layout.root.is_some() {
                            prompt.push_str(if allow {
                                "\n已知不支持指定目录的软件将使用默认目录。"
                            } else {
                                "\n已知不支持指定目录的软件将跳过。"
                            });
                            prompt.push_str("\n部分安装器或 WinGet 可能忽略目录参数。计划如下\n");
                            for (_, p) in jobs.iter().take(8) {
                                prompt.push_str(&format!("\n{}  →  {}", p.name, layout.preview(p)));
                            }
                            if jobs.len() > 8 {
                                prompt.push_str("\n…")
                            }
                        }
                        if jobs.iter().any(|(_, p)| p.file.is_empty()) {
                            prompt.push_str("\nWinGet 会自动接受软件及来源协议。如缺失，将尝试注册或安装官方 WinGet 及所需组件。");
                        }
                        if MessageBoxW(
                            hwnd,
                            wide(&prompt).as_ptr(),
                            wide("确认安装").as_ptr(),
                            MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION,
                        ) != IDOK
                        {
                            continue;
                        }
                        if let Err(e) = location::remember(text.trim()) {
                            MessageBoxW(
                                hwnd,
                                wide(&e).as_ptr(),
                                wide("未能记住目录，本次安装继续").as_ptr(),
                                MB_OK,
                            );
                        }
                        busy = true;
                        enable(false);
                        let tx = tx.clone();
                        let mut updated = apps.clone();
                        thread::spawn(move || {
                            let mut batch = winget::Batch::default();
                            for (i, p) in jobs {
                                let report = |s| {
                                    let _ = tx.send(Event::Progress(i, s));
                                };
                                report("准备下载…".into());
                                report(
                                    install(&p, SERVER, &mut batch, &layout, report)
                                        .unwrap_or_else(|e| e),
                                );
                            }
                            detect::scan(&mut updated);
                            let _ = tx.send(Event::Done(updated));
                        });
                    }
                    _ => {}
                }
            } else {
                if msg.message == WM_KEYDOWN && msg.wParam == 9 {
                    let prev = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0;
                    let focus = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus();
                    let next = GetNextDlgTabItem(hwnd, focus, prev as i32);
                    if !next.is_null() {
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(next);
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        ImageList_Destroy(spacer);
        DeleteObject(font);
    }
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_keeps_controls_inside_client() {
        assert_ne!(STYLE & WS_THICKFRAME, 0);
        assert_ne!(STYLE & WS_MAXIMIZEBOX, 0);
        for (width, height) in [(MIN_WIDTH, MIN_HEIGHT), (WIDTH, 742), (1920, 1040)] {
            let rect = |id| placement(id, width, height);
            for id in [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12] {
                let [x, y, w, h] = rect(id);
                assert!(w > 0 && h > 0 && x + w <= width && y + h <= height);
            }
            for (a, b) in [(8, 5), (5, 6), (12, 2), (2, 3), (10, 4)] {
                assert!(rect(a)[0] + rect(a)[2] < rect(b)[0]);
            }
            assert_eq!(rect(11)[2], width - 80);
            assert_eq!(rect(11)[3] + TOP + 19 + FOOT, height);
            assert_eq!(rect(4)[0] + rect(4)[2], width - 24);
        }
    }

    #[test]
    fn native_resize_updates_list_and_button() {
        unsafe {
            InitCommonControls();
            let name = wide("NewPCResizeTest");
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(window);
            wc.hInstance = GetModuleHandleW(null_mut());
            wc.lpszClassName = name.as_ptr();
            assert_ne!(RegisterClassW(&wc), 0);
            let hwnd = CreateWindowExW(
                0, name.as_ptr(), name.as_ptr(), STYLE, 0, 0, 960, 650,
                null_mut(), null_mut(), wc.hInstance, null_mut(),
            );
            assert!(!hwnd.is_null());
            let list = control(hwnd, "SysListView32", "", 11, LVS_REPORT, null_mut());
            let button = control(hwnd, "BUTTON", "", 4, 0, null_mut());
            let mut limits: MINMAXINFO = zeroed();
            SendMessageW(hwnd, WM_GETMINMAXINFO, 0, &mut limits as *mut _ as isize);
            assert!(limits.ptMinTrackSize.x >= MIN_WIDTH);
            assert!(limits.ptMinTrackSize.y >= MIN_HEIGHT);
            for (w, h) in [(1080, 700), (830, 600)] {
                assert_ne!(MoveWindow(hwnd, 0, 0, w, h, 0), 0);
                let mut client = zeroed();
                let mut items = zeroed();
                let mut action = zeroed();
                GetClientRect(hwnd, &mut client);
                GetWindowRect(list, &mut items);
                GetWindowRect(button, &mut action);
                assert_eq!(items.right - items.left, client.right - 80);
                assert_eq!(items.bottom - items.top, client.bottom - TOP - FOOT - 19);
                assert_eq!(action.right - items.right, 16);
                assert_eq!(action.top - items.bottom, 37);
            }
            DestroyWindow(hwnd);
            UnregisterClassW(name.as_ptr(), wc.hInstance);
        }
    }
}
