use super::*;
use std::{
    mem::zeroed,
    ptr::null_mut,
    sync::mpsc::{channel, Sender},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
};
enum Event {
    Loaded(Result<Vec<App>>),
    Progress(usize, String),
    Done(Vec<App>),
}
const ACTION: u32 = WM_APP + 3;
unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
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
    r: [i32; 4],
    font: HFONT,
) -> HWND {
    let h = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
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
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(concat!(
                "NewPC ",
                env!("CARGO_PKG_VERSION"),
                "   ·   软件安装"
            ))
            .as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            880,
            562,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        let font = CreateFontW(
            -16,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        let sync = control(hwnd, "BUTTON", "同步清单", 1, 0, [318, 463, 114, 38], font);
        let list = control(
            hwnd,
            "SysListView32",
            "",
            11,
            WS_BORDER | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
            [20, 18, 822, 388],
            font,
        );
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_GRIDLINES)
                as isize,
        );
        for (i, (label, width)) in [
            ("软件名称", 177),
            ("软件 ID", 172),
            ("来源", 72),
            ("本机检测", 180),
            ("安装状态", 194),
        ]
        .iter()
        .enumerate()
        {
            let mut title = wide(label);
            let mut col: LVCOLUMNW = zeroed();
            col.mask = LVCF_TEXT | LVCF_WIDTH;
            col.pszText = title.as_mut_ptr();
            col.cx = *width;
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }
        let status = control(
            hwnd,
            "STATIC",
            "正在读取软件清单…",
            0,
            0,
            [20, 419, 822, 28],
            font,
        );
        let all = control(
            hwnd,
            "BUTTON",
            "选缺失 / 清空",
            2,
            0,
            [20, 463, 119, 38],
            font,
        );
        let site = control(
            hwnd,
            "BUTTON",
            "打开选中行官网",
            3,
            0,
            [152, 463, 153, 38],
            font,
        );
        let start = control(
            hwnd,
            "BUTTON",
            "静默安装所选",
            4,
            0,
            [656, 461, 186, 42],
            font,
        );
        let (tx, rx) = channel();
        let mut apps: Vec<App> = Vec::new();
        let mut busy = true;
        let enable = |yes: bool| {
            for h in [sync, list, all, start, site] {
                EnableWindow(h, yes as i32);
            }
        };
        enable(false);
        ShowWindow(hwnd, SW_SHOW);
        SetTimer(hwnd, 1, 120, None);
        load(tx.clone());
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER {
                while let Ok(evt) = rx.try_recv() {
                    match evt {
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
                                    set(status,&format!("共 {} 项，检测到 {} 项。已检测到的软件默认跳过，可手动勾选重装。同步清单可重新检测。",apps.len(),apps.iter().filter(|p|p.installed.is_some()).count()));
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
            } else if msg.message == ACTION {
                if busy {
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
                        let mut prompt=format!("从 {} 静默安装 {} 项？\n服务器安装包将校验 SHA256。无法识别的 EXE 会跳过。",SERVER,jobs.len());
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
                                    install(&p, SERVER, &mut batch, report).unwrap_or_else(|e| e),
                                );
                            }
                            detect::scan(&mut updated);
                            let _ = tx.send(Event::Done(updated));
                        });
                    }
                    _ => {}
                }
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(font);
    }
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
