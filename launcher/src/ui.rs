mod dialog;
mod picker;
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
        SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOPREFIX},
    },
    UI::{
        Controls::*,
        Input::KeyboardAndMouse::{EnableWindow, GetFocus, GetKeyState, SetFocus},
        Shell::{
            SHBrowseForFolderW, SHGetPathFromIDListW, ShellExecuteW, BIF_EDITBOX,
            BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
        },
        WindowsAndMessaging::*,
    },
};

#[derive(Copy, Clone, PartialEq)]
enum Tab {
    Dev,
    Apps,
}

struct Row {
    app: App,
    marked: bool,
    releases: Option<Vec<String>>,
    result: Option<Result<String>>,
}

impl Row {
    fn can_select(&self) -> bool {
        self.app.tool.is_none() || self.missing()
    }
    fn missing(&self) -> bool {
        self.app.installed.is_none() && !matches!(self.result, Some(Ok(_)))
    }
    fn version_text(&self) -> &str {
        self.app
            .local_version()
            .or(self.app.target.as_deref())
            .unwrap_or("选择版本")
    }
    fn description(&self) -> String {
        let app = &self.app;
        let Some(tool) = app.tool else {
            return app.id.clone();
        };
        if let Some(v) = &app.target {
            if !app.versions.is_empty() && app.installed_version(v).is_none() {
                return format!("待安装  {v}  ·  {}", plan(app));
            }
            if app.active() != Some(v.as_str()) && app.can_switch(v) {
                return format!("可切换至  {v}");
            }
        }
        if tool.key == "java" && app.versions.len() > 1 {
            return format!("JDK  ·  已安装 {} 个版本", app.versions.len());
        }
        if let Some(m) = &app.manager {
            let n = app.versions.len();
            return if n > 1 {
                format!("{}  ·  已安装 {n} 个版本", m.name())
            } else {
                format!(
                    "{}  ·  {}",
                    m.name(),
                    match tool.key {
                        "node" => "npm  ·  npx",
                        "python" => "pip",
                        _ => "Cargo",
                    }
                )
            };
        }
        if !app.versions.is_empty() {
            return match tool.key {
                "python" => "CPython  ·  pip",
                "node" => "npm  ·  npx",
                "java" => "JDK  ·  javac",
                "dotnet" => ".NET SDK  ·  dotnet CLI",
                _ => tool.detail(app),
            }
            .into();
        }
        tool.detail(app).into()
    }
    fn state(&self) -> &str {
        match &self.result {
            Some(Ok(_)) if self.app.installed.is_none() => "待复检",
            Some(Ok(_)) if self.app.tool.is_some() => "已安装",
            Some(Ok(_)) => "安装完成",
            Some(Err(_)) => "安装失败",
            None if self.app.tool.is_some() && self.app.installed.is_some() => "已安装",
            None if self.app.tool.is_some() && !self.app.versions.is_empty() => "版本不同",
            None => self.app.local_status(),
        }
    }
}

#[derive(Default)]
struct Page {
    rows: Vec<Row>,
    loading: bool,
    note: String,
}

impl Page {
    fn loaded(&mut self, data: Result<Vec<App>>) {
        self.loading = false;
        match data {
            Ok(apps) => {
                self.rows = apps
                    .into_iter()
                    .map(|app| {
                        let marked = app.installed.is_none()
                            && (app.selected
                                || (app.tool.is_some()
                                    && self
                                        .rows
                                        .iter()
                                        .any(|row| row.app.id == app.id && row.marked)));
                        Row {
                            app,
                            marked,
                            releases: None,
                            result: None,
                        }
                    })
                    .collect();
                self.note = if self.rows.is_empty() {
                    "清单为空，请稍后同步。".into()
                } else {
                    String::new()
                };
            }
            Err(e) => self.note = format!("同步失败 · {e}，请重试"),
        }
    }
    fn toggle(&mut self, index: usize) {
        if let Some(row) = self.rows.get_mut(index).filter(|r| r.can_select()) {
            row.marked = !row.marked;
            self.note.clear();
        }
    }
    fn mark_missing(&mut self, yes: bool) {
        for row in &mut self.rows {
            row.marked = yes && row.missing();
        }
        self.note.clear();
    }
    fn jobs(&self, only: Option<usize>) -> Vec<(usize, App)> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(i, r)| r.can_select() && only.map_or(r.marked, |index| index == *i))
            .map(|(i, r)| (i, r.app.clone()))
            .collect()
    }
    fn finish(&mut self, updated: Vec<App>, results: Vec<(usize, Result<String>)>) {
        for (row, app) in self.rows.iter_mut().zip(updated) {
            row.app = app;
            if row.app.installed.is_some() {
                row.marked = false;
            }
        }
        let failed = results.iter().filter(|(_, r)| r.is_err()).count();
        let pending = results
            .iter()
            .filter(|(i, r)| r.is_ok() && self.rows[*i].app.installed.is_none())
            .count();
        self.note = format!(
            "完成 {} 项，失败 {} 项，待复检 {pending} 项。{}",
            results.len() - failed - pending,
            failed,
            if failed > 0 {
                "点击「详情」查看原因。"
            } else if pending > 0 {
                "请稍后重新检测。"
            } else {
                "如刚安装开发工具，请重新打开终端。"
            }
        );
        for (i, result) in results {
            self.rows[i].marked = result.is_err() && self.rows[i].app.installed.is_none();
            self.rows[i].result = Some(result);
        }
    }
}

enum Event {
    Checked(bool, Result<Option<update::Release>>),
    Maintenance(Result<()>),
    Loaded(Tab, Result<Vec<App>>),
    Progress(usize, usize, String),
    Done(Vec<App>, Vec<(usize, Result<String>)>),
    Switched(usize, App, Result<String>),
}
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
const MIN_WIDTH: i32 = 760;
const MIN_HEIGHT: i32 = TOP + OPTIONS + 2 * ROW + 16 + FOOT;
// ListView leaves an inset above the first item on legacy common controls.
const DEFAULT_HEIGHT: i32 = TOP + 6 * ROW + 20 + FOOT;
const OPTIONS: i32 = 92;
const NAV_DEV: usize = 13;
const NAV_APPS: usize = 14;
const TOGGLE: usize = 15;
const ROW_ACTION: usize = 16;
const CHOOSE: usize = 18;
const SETUP: usize = 19;
const UPDATE: usize = 20;
const BUTTONS: [usize; 10] = [NAV_DEV, NAV_APPS, SETUP, UPDATE, 1, 2, 3, 4, 5, 6];
// A native toggle, version picker and install/details action for each preset.
const CARD_PARTS: [usize; 3] = [TOGGLE, CHOOSE, ROW_ACTION];
const CARDS: std::ops::Range<usize> = 30..30 + CARD_PARTS.len() * dev::TOOLS.len();
fn grid(tab: Tab, width: i32, height: i32) -> bool {
    tab == Tab::Dev && width >= 950 && height >= 590
}

impl Tab {
    fn top(self) -> i32 {
        TOP + if self == Tab::Apps { OPTIONS } else { 0 }
    }
    unsafe fn current(hwnd: HWND) -> Self {
        if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0 {
            Self::Dev
        } else {
            Self::Apps
        }
    }
}
fn rail(width: i32) -> i32 {
    (width / 5).clamp(152, 190)
}

fn placement(id: usize, width: i32, height: i32, tab: Tab) -> [i32; 4] {
    let left = rail(width) + 28;
    let right = width - 28;
    let foot = height - FOOT;
    let top = tab.top();
    match id {
        NAV_DEV => [14, 118, rail(width) - 28, 46],
        NAV_APPS => [14, 172, rail(width) - 28, 46],
        SETUP => [12, foot - 102, rail(width) - 24, 42],
        UPDATE => [12, foot - 56, rail(width) - 24, 42],
        1 => [right - 116, 30, 116, 40],
        2 => [right - 242, 30, 116, 40],
        3 => [right - 254, foot + 22, 76, 44],
        4 => [right - 166, foot + 20, 166, 48],
        5 => [right - 155, 97, 64, 36],
        6 => [right - 82, 97, 82, 36],
        7 => [left, 140, right - left, 28],
        8 => [left + 106, 104, right - left - 276, 22],
        10 => [left, foot + 46, right - left - 266, 26],
        11 => [left, top, right - left, foot - top - 16],
        12 => [left, 55, right - left - 250, 28],
        17 => [left, foot + 14, right - left - 266, 32],
        id if CARDS.contains(&id) => {
            let n = ((id - CARDS.start) / CARD_PARTS.len()) as i32;
            let gap = 16;
            let w = (right - left - 2 * gap) / 3;
            let h = (foot - 104 - 24 - gap) / 2;
            let x = left + n % 3 * (w + gap);
            let y = 104 + n / 3 * (h + gap);
            let w = if n % 3 == 2 { right - x } else { w };
            match CARD_PARTS[(id - CARDS.start) % CARD_PARTS.len()] {
                TOGGLE => [x, y, w, h - 46],
                CHOOSE => [x, y + h - 46, w - 92, 46],
                _ => [x + w - 92, y + h - 46, 92, 46],
            }
        }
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
    let tab = Tab::current(hwnd);
    let cards = grid(tab, r.right, r.bottom);
    for id in [
        NAV_DEV, NAV_APPS, SETUP, UPDATE, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 17,
    ]
    .into_iter()
    .chain(CARDS)
    {
        let [x, y, w, h] = placement(id, r.right, r.bottom, tab);
        let control = GetDlgItem(hwnd, id as i32);
        if control.is_null() {
            continue;
        }
        if CARDS.contains(&id) || id == 11 {
            let visible = if id == 11 {
                !cards
            } else {
                cards && SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) > 0
            };
            ShowWindow(control, if visible { SW_SHOWNA } else { SW_HIDE });
            if !visible {
                continue;
            }
        }
        MoveWindow(control, x, y, w, h, 1);
        if CARDS.contains(&id) {
            InvalidateRect(control, null_mut(), 0);
        }
    }
    let width = placement(11, r.right, r.bottom, tab)[2];
    // Reserve the native scrollbar even when the page fits without one.
    let col = theme::columns(width);
    for (i, w) in [
        col.source - 1,
        1,
        col.status - col.source,
        col.action - col.status,
        width - 22 - col.action,
    ]
    .into_iter()
    .enumerate()
    {
        SendMessageW(list, LVM_SETCOLUMNWIDTH, i, w as isize);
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
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            theme::static_colors(w as HDC, GetDlgCtrlID(l as HWND))
        }
        WM_NOTIFY if w == 11 => {
            let hdr = &*(l as *const NMHDR);
            let list = hdr.hwndFrom;
            let (i, action) = match hdr.code {
                NM_CLICK => {
                    let click = &*(l as *const NMITEMACTIVATE);
                    let mut bounds = zeroed();
                    GetWindowRect(list, &mut bounds);
                    let cols = theme::columns(bounds.right - bounds.left);
                    let action = match click.ptAction.x {
                        x if x >= cols.action => ROW_ACTION,
                        x if x >= cols.source
                            && x < cols.status
                            && Tab::current(hwnd) == Tab::Dev =>
                        {
                            CHOOSE
                        }
                        _ => TOGGLE,
                    };
                    (click.iItem, action)
                }
                LVN_KEYDOWN => {
                    let key = (*(l as *const NMLVKEYDOWN)).wVKey;
                    let action = match key {
                        32 => TOGGLE,
                        13 => ROW_ACTION,
                        86 if Tab::current(hwnd) == Tab::Dev => CHOOSE,
                        _ => return 0,
                    };
                    (
                        SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize)
                            as i32,
                        action,
                    )
                }
                _ => return 0,
            };
            if i >= 0 {
                PostMessageW(hwnd, ACTION, action, i as isize);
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
        WM_SETCURSOR
            if BUTTONS.contains(&(GetDlgCtrlID(w as HWND) as usize))
                || CARDS.contains(&(GetDlgCtrlID(w as HWND) as usize))
                || GetDlgCtrlID(w as HWND) == 7 =>
        {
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
    let r = placement(id, client.right, client.bottom, Tab::current(parent));
    let h = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        WS_CHILD
            | (if CARDS.contains(&id) { 0 } else { WS_VISIBLE })
            | style
            | if class == "STATIC" { 0 } else { WS_TABSTOP },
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

fn load(tab: Tab, page: &mut Page, tx: Sender<Event>) {
    page.loading = true;
    let presets = if tab == Tab::Dev && !page.rows.is_empty() {
        Some(page.rows.iter().map(|r| r.app.clone()).collect())
    } else {
        None
    };
    thread::spawn(move || {
        let apps = match tab {
            Tab::Dev => Ok(presets.unwrap_or_else(dev::catalog)),
            Tab::Apps => catalog(SERVER),
        };
        let _ = tx.send(Event::Loaded(
            tab,
            apps.map(|mut list| {
                detect::scan(&mut list);
                list
            }),
        ));
    });
}

unsafe fn open(hwnd: HWND, url: &str) {
    if !url.starts_with("https://")
        || ShellExecuteW(
            hwnd,
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOW,
        ) as isize
            <= 32
    {
        MessageBoxW(
            hwnd,
            wide("请检查地址和默认浏览器。").as_ptr(),
            wide("无法打开官网").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}

unsafe fn populate(hwnd: HWND, tab: Tab, page: &Page) {
    let list = GetDlgItem(hwnd, 11);
    let software = tab == Tab::Apps;
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, software as isize);
    for id in [5, 6, 7, 8] {
        ShowWindow(
            GetDlgItem(hwnd, id),
            if software { SW_SHOW } else { SW_HIDE },
        );
    }
    set(
        GetDlgItem(hwnd, 1),
        if software {
            "同步清单"
        } else {
            "重新检测"
        },
    );
    for id in [NAV_DEV, NAV_APPS] {
        InvalidateRect(GetDlgItem(hwnd, id as i32), null_mut(), 0);
    }
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
    for (i, row) in page.rows.iter().enumerate() {
        let p = &row.app;
        let action = if row.result.is_some() {
            "详情"
        } else if p.tool.is_some() && row.missing() {
            "安装"
        } else if p.url.starts_with("https://") {
            "官网"
        } else {
            "信息"
        };
        let version = if software {
            plan(p)
        } else {
            row.version_text()
        };
        let description = row.description();
        for (col, text) in [p.name.as_str(), &description, version, row.state(), action]
            .into_iter()
            .enumerate()
        {
            cell(list, i, col as i32, text);
        }
        select(list, i, row.marked);
    }
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    resize(hwnd);
    refresh(hwnd, tab, page);
}

unsafe fn refresh(hwnd: HWND, tab: Tab, page: &Page) {
    let items = &page.rows;
    let selected = items.iter().filter(|r| r.marked).collect::<Vec<_>>();
    let n = selected.len();
    let found = items.iter().filter(|r| r.app.installed.is_some()).count();
    let missing = items.len() - found;
    let at = |id| GetDlgItem(hwnd, id);
    if tab == Tab::Dev {
        for (i, row) in items.iter().enumerate() {
            let id = (CARDS.start + CARD_PARTS.len() * i) as i32;
            let tile = at(id);
            let choose = at(id + 1);
            let action = at(id + 2);
            set(
                choose,
                &format!("{} 选择版本 · {}", row.app.name, row.version_text()),
            );
            EnableWindow(choose, (!page.loading) as i32);
            InvalidateRect(choose, null_mut(), 0);
            set(
                tile,
                &format!(
                    "{} · {}{}",
                    row.app.name,
                    row.state(),
                    if row.marked { " · 已勾选" } else { "" }
                ),
            );
            set(
                action,
                &format!("{} {}", theme::value(at(11), i as u32, 4), row.app.name),
            );
            EnableWindow(tile, (!page.loading && row.can_select()) as i32);
            EnableWindow(action, (!page.loading) as i32);
            InvalidateRect(tile, null_mut(), 0);
            InvalidateRect(action, null_mut(), 0);
        }
    }
    for id in BUTTONS.into_iter().chain([7, 8, 11]) {
        let enabled = match id {
            NAV_DEV | NAV_APPS | SETUP | UPDATE => true,
            11 => true,
            _ if page.loading => false,
            2 => items.iter().any(|r| r.missing() && !r.marked),
            3 | 4 => n > 0,
            _ => true,
        };
        EnableWindow(at(id as i32), enabled as i32);
    }
    let different = items
        .iter()
        .filter(|r| r.app.installed.is_none() && !r.app.versions.is_empty())
        .count();
    let summary = if page.loading {
        if tab == Tab::Apps {
            "正在同步软件清单…"
        } else {
            "正在检测本机环境…"
        }
        .to_string()
    } else if tab == Tab::Dev && different > 0 {
        format!(
            "已满足 {found} 项    /    版本不同 {different} 项    /    未检测到 {} 项",
            missing - different
        )
    } else {
        format!(
            "共 {} 项    /    已检测到 {found} 项    /    未检测到 {missing} 项",
            items.len()
        )
    };
    set(at(12), &summary);
    let selection = if n == 0 {
        if tab == Tab::Dev && missing == 0 && !items.is_empty() {
            "无需安装".into()
        } else {
            "尚未选择".into()
        }
    } else {
        let names = selected
            .iter()
            .map(|r| match &r.app.target {
                Some(v) => format!("{} {v}", r.app.name),
                None => r.app.name.clone(),
            })
            .take(6)
            .collect::<Vec<_>>()
            .join("、");
        format!("已选 {n} 项    {names}{}", if n > 6 { "…" } else { "" })
    };
    set(at(17), &selection);
    let note = if page.loading {
        "正在读取清单并检查本机安装情况…"
    } else if !page.note.is_empty() {
        &page.note
    } else if tab == Tab::Dev {
        if n == 0 {
            "点击左下角的版本号切换版本，或选择要安装的版本。"
        } else {
            "使用默认目录，安装后请重新打开终端。"
        }
    } else {
        "目录留空时使用默认位置，勾选已安装的软件可重装。"
    };
    set(at(10), note);
    set(at(4), "一键安装");
}

fn confirmation(jobs: &[(usize, App)], layout: &location::Layout) -> String {
    let mut prompt = String::new();
    for (_, p) in jobs {
        let operation = if p.installed.is_some() { "重装 " } else { "" };
        if let Some(v) = &p.target {
            prompt.push_str(&format!("\n{}  {v}    ·    {}", p.name, plan(p)));
        } else {
            let detail = p.tool.map_or(p.id.as_str(), |t| t.detail);
            prompt.push_str(&format!(
                "\n{operation}{}  ·  {detail}  ({})",
                p.name,
                plan(p)
            ));
        }
        if p.target.is_some() && !p.versions.is_empty() {
            prompt.push_str(&format!("\n    本机已安装  {}", p.versions.join("、")));
        }
        if layout.root.is_some() {
            prompt.push_str(&format!("\n    →  {}", layout.preview(p)));
        }
    }
    if jobs.iter().any(|(_, p)| p.target.is_some()) {
        prompt.push_str("\n\n仅安装所选版本。安装器可能替换现有版本或拒绝降级。");
        if jobs
            .iter()
            .any(|(_, p)| matches!(plan(p), "rustup" | "NVM" | "pyenv-win"))
        {
            prompt.push_str("\n已有版本管理器时，仅添加所选版本，不主动切换默认版本。");
        }
    }
    if jobs
        .iter()
        .any(|(_, p)| matches!(plan(p), "Go 官网" | "Rust 官网"))
    {
        prompt.push_str("\n\n标注官网的项目将直接下载并校验 SHA256，无需 WinGet。");
    }
    if jobs.iter().any(|(_, p)| !p.file.is_empty()) {
        prompt.push_str(&format!(
            "\n\n来源 {SERVER}\n下载后校验 SHA256，无法识别的 EXE 将跳过。"
        ));
    }
    if layout.root.is_some() {
        prompt.push_str("\n部分安装器可能忽略目录参数。");
    }
    if jobs.iter().any(|(_, p)| plan(p) == "WinGet") {
        prompt.push_str("\n\n将自动接受 WinGet 来源和软件协议。");
        if !winget::available() {
            prompt.push_str("\n未找到 WinGet，将注册或下载微软 App Installer 及依赖包。");
        }
    }
    if jobs.iter().any(|(_, p)| p.tool.is_some()) {
        prompt.push_str("\n使用厂商默认目录。部分安装可能需要管理员权限。");
    }
    prompt
}

unsafe fn start_switch(hwnd: HWND, index: usize, p: &App, v: String, tx: Sender<Event>) -> bool {
    let body = if p.tool.is_some_and(|t| t.key == "java") {
        match p.jdks.prompt(&v) {
            Ok(body) => body,
            Err(msg) => {
                dialog::show(
                    hwnd,
                    dialog::Dialog {
                        title: "无法切换 JDK",
                        text: &msg,
                        action: None,
                        error: true,
                    },
                );
                return false;
            }
        }
    } else {
        let Some(m) = &p.manager else {
            return false;
        };
        let current = p.active().unwrap_or("未确认");
        let mut body=format!("{}    {current}   →   {v}\n\n将通过 {} 更改默认版本，其他终端也可能受影响。项目单独指定的版本仍优先生效。",p.name,m.name());
        if m.name() == "pyenv-win" {
            body.push_str("\n将更新 pyenv-win 的全局版本并刷新命令入口。");
        }
        body
    };
    if !dialog::show(
        hwnd,
        dialog::Dialog {
            title: &format!("切换 {} 默认版本", p.name),
            text: &body,
            action: Some("确认切换"),
            error: false,
        },
    ) {
        return false;
    }
    for id in BUTTONS.into_iter().chain(CARDS) {
        EnableWindow(GetDlgItem(hwnd, id as i32), 0);
    }
    set(GetDlgItem(hwnd, 4), "切换中…");
    set(GetDlgItem(hwnd, 17), &format!("正在切换 {} 至 {v}", p.name));
    set(GetDlgItem(hwnd, 10), "完成后将自动复检默认版本。");
    let mut app = p.clone();
    thread::spawn(move || {
        let result = if app.tool.is_some_and(|t| t.key == "java") {
            java::switch(&mut app, &v)
        } else {
            managers::switch(&mut app, &v)
        };
        let _ = tx.send(Event::Switched(index, app, result));
    });
    true
}

unsafe fn start_install(
    hwnd: HWND,
    tab: Tab,
    page: &Page,
    only: Option<usize>,
    tx: Sender<Event>,
) -> Result<usize> {
    let jobs = page.jobs(only);
    let total = jobs.len();
    if total == 0 {
        return Ok(0);
    }
    let mut updated = page.rows.iter().map(|r| r.app.clone()).collect::<Vec<_>>();
    let mut text = String::new();
    let mut allow = false;
    if tab == Tab::Apps {
        let root = GetDlgItem(hwnd, 8);
        let mut buf = vec![0u16; GetWindowTextLengthW(root) as usize + 1];
        let n = GetWindowTextW(root, buf.as_mut_ptr(), buf.len() as i32);
        text = String::from_utf16_lossy(&buf[..n as usize]);
        allow = SendMessageW(GetDlgItem(hwnd, 7), BM_GETCHECK, 0, 0) == 1;
    }
    let layout = location::Layout::new(&text, allow, &updated)?;
    if !dialog::show(
        hwnd,
        dialog::Dialog {
            title: &format!("确认安装 {total} 项"),
            text: &confirmation(&jobs, &layout),
            action: Some("开始安装"),
            error: false,
        },
    ) {
        return Ok(0);
    }
    if tab == Tab::Apps {
        if let Err(e) = location::remember(text.trim()) {
            MessageBoxW(
                hwnd,
                wide(&e).as_ptr(),
                wide("未能记住目录，本次安装继续").as_ptr(),
                MB_OK,
            );
        }
    }
    for id in BUTTONS.into_iter().chain([7, 8]).chain(CARDS) {
        EnableWindow(GetDlgItem(hwnd, id as i32), 0);
    }
    let list = GetDlgItem(hwnd, 11);
    for (i, _) in &jobs {
        cell(list, *i, 3, "等待安装");
        cell(list, *i, 4, "");
    }
    set(GetDlgItem(hwnd, 4), &format!("安装中  0 / {}", jobs.len()));
    set(GetDlgItem(hwnd, 17), "正在准备安装…");
    set(GetDlgItem(hwnd, 10), "请保留此窗口，等待安装完成。");
    thread::spawn(move || {
        let mut batch = winget::Batch::default();
        let mut results = Vec::new();
        for (step, (i, p)) in jobs.into_iter().enumerate() {
            let report = |s| {
                let _ = tx.send(Event::Progress(i, step + 1, s));
            };
            report("正在准备…".into());
            let result = install(&p, SERVER, &mut batch, &layout, report);
            report(
                if result.is_ok() {
                    "安装完成"
                } else {
                    "安装失败"
                }
                .into(),
            );
            results.push((i, result));
        }
        detect::scan(&mut updated);
        let _ = tx.send(Event::Done(updated, results));
    });
    Ok(total)
}

fn check_for_update(tx: Sender<Event>, manual: bool) {
    thread::spawn(move || {
        let _ = tx.send(Event::Checked(manual, update::check()));
    });
}

unsafe fn maintenance(
    hwnd: HWND,
    tx: Sender<Event>,
    text: &str,
    action: impl FnOnce() -> Result<()> + Send + 'static,
) {
    for id in BUTTONS.into_iter().chain(CARDS).chain([7, 8, 11]) {
        EnableWindow(GetDlgItem(hwnd, id as i32), 0);
    }
    set(GetDlgItem(hwnd, 17), text);
    set(GetDlgItem(hwnd, 10), "请稍候，完成后将自动关闭当前窗口。");
    set(GetDlgItem(hwnd, 4), "处理中…");
    thread::spawn(move || {
        let _ = tx.send(Event::Maintenance(action()));
    });
}

pub fn run(request: Option<bool>) {
    unsafe {
        InitCommonControls();
        let instance = GetModuleHandleW(null_mut());
        let class = wide("NewPC3");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(window);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as _, 0);
        let mut bounds = theme::rect(0, 0, WIDTH, DEFAULT_HEIGHT);
        AdjustWindowRect(&mut bounds, STYLE, 0);
        let outer_width = (work.right - work.left)
            .min(bounds.right - bounds.left)
            .max(MIN_WIDTH + bounds.right - bounds.left - WIDTH);
        let height = (bounds.bottom - bounds.top)
            .min(work.bottom - work.top)
            .max(MIN_HEIGHT + bounds.bottom - bounds.top - DEFAULT_HEIGHT);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(concat!(
                "NewPC ",
                env!("CARGO_PKG_VERSION"),
                "   ·   安装中心"
            ))
            .as_ptr(),
            STYLE,
            work.left + (work.right - work.left - outer_width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            outer_width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        theme::dark_frame(hwnd);
        let font = theme::font(14, 400, "Microsoft YaHei UI");
        let bold = theme::font(16, 600, "Microsoft YaHei UI");
        let button = |id, text: &str| control(hwnd, "BUTTON", text, id, BS_OWNERDRAW as u32, font);
        button(NAV_DEV, "开发环境");
        button(NAV_APPS, "常用软件");
        let installed = setup::installed();
        button(
            SETUP,
            if installed {
                "卸载程序"
            } else {
                "安装到本机"
            },
        );
        let update_button = button(UPDATE, "检查更新");
        let label = |id, f| {
            control(
                hwnd,
                "STATIC",
                "",
                id,
                SS_CENTERIMAGE | SS_ENDELLIPSIS | SS_NOPREFIX,
                f,
            )
        };
        label(12, font);
        button(2, "全选未安装");
        button(1, "重新检测");
        let root = control(
            hwnd,
            "EDIT",
            &location::saved(),
            8,
            ES_AUTOHSCROLL as u32,
            font,
        );
        button(5, "浏览");
        button(6, "恢复默认");
        let fallback = control(
            hwnd,
            "BUTTON",
            "不支持指定目录时使用厂商默认目录",
            7,
            BS_AUTOCHECKBOX as u32,
            font,
        );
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
        SendMessageW(list, LVM_SETBKCOLOR, 0, theme::color(theme::PANEL) as isize);
        SendMessageW(
            list,
            LVM_SETTEXTBKCOLOR,
            0,
            theme::color(theme::PANEL) as isize,
        );
        for i in 0..5 {
            let mut col: LVCOLUMNW = zeroed();
            col.mask = LVCF_WIDTH;
            col.cx = 1;
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
        }
        let spacer = ImageList_Create(1, ROW - 1, ILC_COLOR32, 1, 1);
        SendMessageW(
            list,
            LVM_SETIMAGELIST,
            LVSIL_SMALL as usize,
            spacer as isize,
        );
        let selection = label(17, bold);
        let status = label(10, font);
        for id in CARDS {
            button(id, "");
        }
        button(3, "清空");
        let start = button(4, "一键安装");

        let (tx, rx) = channel();
        let mut pages = [Page::default(), Page::default()];
        let mut tab = Tab::Dev;
        let mut total = 0;
        let mut hovered = null_mut();
        load(tab, &mut pages[tab as usize], tx.clone());
        populate(hwnd, tab, &pages[tab as usize]);
        ShowWindow(hwnd, SW_SHOW);
        SetTimer(hwnd, 1, 100, None);
        if installed {
            if let Err(e) = setup::sync_version() {
                dialog::show(
                    hwnd,
                    dialog::Dialog {
                        title: "安装信息未同步",
                        text: &e,
                        action: None,
                        error: true,
                    },
                );
            }
        }
        let mut manual_check = false;
        if request == Some(installed) {
            PostMessageW(hwnd, ACTION, SETUP, 0);
        } else {
            check_for_update(tx.clone(), false);
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && msg.hwnd == hwnd {
                while let Ok(evt) = rx.try_recv() {
                    match evt {
                        Event::Checked(manual, result) => {
                            if manual {
                                manual_check = false;
                            }
                            if manual_check {
                                continue;
                            }
                            let available = matches!(result, Ok(Some(_)));
                            set(
                                update_button,
                                if available {
                                    "更新可用"
                                } else {
                                    "检查更新"
                                },
                            );
                            InvalidateRect(update_button, null_mut(), 0);
                            if !manual || total > 0 {
                                continue;
                            }
                            match result {
                                Ok(Some(release)) => {
                                    let text=format!("当前版本    {}\n最新版本    {}\n\n下载后将校验 SHA256，替换当前{}并重新启动。已安装的开发环境不会受到影响。",update::current(),release.tag,if installed {"安装版"} else {"便携文件"});
                                    if dialog::show(
                                        hwnd,
                                        dialog::Dialog {
                                            title: "发现 NewPC 新版本",
                                            text: &text,
                                            action: Some("更新并重启"),
                                            error: false,
                                        },
                                    ) {
                                        total = 1;
                                        maintenance(
                                            hwnd,
                                            tx.clone(),
                                            "正在下载并校验 NewPC…",
                                            move || update::install(release),
                                        );
                                    }
                                }
                                Ok(None) => {
                                    dialog::show(
                                        hwnd,
                                        dialog::Dialog {
                                            title: "已是最新版本",
                                            text: &format!(
                                                "NewPC  {}    ·    Windows x64\n\n没有可用的更新。",
                                                update::current()
                                            ),
                                            action: None,
                                            error: false,
                                        },
                                    );
                                }
                                Err(e) => {
                                    dialog::show(
                                        hwnd,
                                        dialog::Dialog {
                                            title: "检查更新失败",
                                            text: &format!(
                                                "当前版本  {}\n\n{e}\n请检查网络后重试。",
                                                update::current()
                                            ),
                                            action: None,
                                            error: true,
                                        },
                                    );
                                }
                            }
                        }
                        Event::Maintenance(result) => {
                            total = 0;
                            if let Err(e) = result {
                                populate(hwnd, tab, &pages[tab as usize]);
                                dialog::show(
                                    hwnd,
                                    dialog::Dialog {
                                        title: "NewPC 操作未完成",
                                        text: &e,
                                        action: None,
                                        error: true,
                                    },
                                );
                            } else {
                                DestroyWindow(hwnd);
                                break;
                            }
                        }
                        Event::Loaded(which, result) => {
                            let page = &mut pages[which as usize];
                            page.loaded(result);
                            if which == tab && total == 0 {
                                populate(hwnd, tab, page);
                            }
                        }
                        Event::Progress(i, step, text) => {
                            let p = &pages[tab as usize].rows[i].app;
                            set(start, &format!("安装中  {step} / {total}"));
                            set(
                                selection,
                                &format!("第 {step} 项，共 {total} 项    {}", p.name),
                            );
                            set(status, &text);
                            cell(
                                list,
                                i,
                                3,
                                if matches!(text.as_str(), "安装完成" | "安装失败")
                                    || text.starts_with("已下载")
                                {
                                    &text
                                } else {
                                    "正在安装…"
                                },
                            );
                            SendMessageW(list, LVM_ENSUREVISIBLE, i, 0);
                            if tab == Tab::Dev {
                                for id in CARDS.skip(i * CARD_PARTS.len()).take(CARD_PARTS.len()) {
                                    InvalidateRect(GetDlgItem(hwnd, id as i32), null_mut(), 0);
                                }
                            }
                        }
                        Event::Switched(index, app, result) => {
                            total = 0;
                            let page = &mut pages[Tab::Dev as usize];
                            let row = &mut page.rows[index];
                            row.app = app;
                            if result.is_ok() || row.app.installed.is_some() {
                                row.marked = false;
                                row.result = None;
                            }
                            page.note = match &result {
                                Ok(msg) => msg.clone(),
                                Err(_) => "切换未确认，已重新检测本机版本。".into(),
                            };
                            populate(hwnd, tab, page);
                            if let Err(msg) = result {
                                dialog::show(
                                    hwnd,
                                    dialog::Dialog {
                                        title: "版本切换未完成",
                                        text: &msg,
                                        action: None,
                                        error: true,
                                    },
                                );
                            }
                        }
                        Event::Done(updated, results) => {
                            total = 0;
                            let page = &mut pages[tab as usize];
                            page.finish(updated, results);
                            populate(hwnd, tab, page);
                            if let Some(i) = page
                                .rows
                                .iter()
                                .position(|r| matches!(r.result, Some(Err(_))))
                            {
                                SendMessageW(list, LVM_ENSUREVISIBLE, i, 0);
                            }
                        }
                    }
                }
                let mut pt = zeroed();
                GetCursorPos(&mut pt);
                let hot = WindowFromPoint(pt);
                if hot != hovered {
                    for id in BUTTONS.into_iter().chain(CARDS) {
                        let h = GetDlgItem(hwnd, id as i32);
                        if h == hot || h == hovered {
                            InvalidateRect(h, null_mut(), 0);
                        }
                    }
                    hovered = hot;
                }
            } else if msg.message == ACTION {
                let id = msg.wParam;
                let (id, index) = if CARDS.contains(&id) {
                    if tab != Tab::Dev {
                        continue;
                    }
                    (
                        CARD_PARTS[(id - CARDS.start) % CARD_PARTS.len()],
                        (id - CARDS.start) / CARD_PARTS.len(),
                    )
                } else {
                    (id, msg.lParam as usize)
                };
                if total > 0 {
                    if id == 99 {
                        set(status, "操作进行中，完成后即可关闭窗口。");
                    }
                    continue;
                }
                if id == 99 {
                    DestroyWindow(hwnd);
                    continue;
                }
                if id == UPDATE {
                    if !manual_check {
                        manual_check = true;
                        set(update_button, "检查中…");
                        check_for_update(tx.clone(), true);
                    }
                    continue;
                }
                if id == SETUP {
                    match setup::prompt(installed) {
                        Err(e) => {
                            dialog::show(
                                hwnd,
                                dialog::Dialog {
                                    title: "无法读取安装信息",
                                    text: &e,
                                    action: None,
                                    error: true,
                                },
                            );
                        }
                        Ok(text) => {
                            let (title, action, busy) = if installed {
                                ("卸载 NewPC", "确认卸载", "正在卸载 NewPC…")
                            } else {
                                ("安装 NewPC", "安装并打开", "正在安装 NewPC…")
                            };
                            if dialog::show(
                                hwnd,
                                dialog::Dialog {
                                    title,
                                    text: &text,
                                    action: Some(action),
                                    error: false,
                                },
                            ) {
                                total = 1;
                                maintenance(hwnd, tx.clone(), busy, move || setup::run(installed));
                            }
                        }
                    }
                    continue;
                }
                if id == NAV_DEV || id == NAV_APPS {
                    let next = if id == NAV_DEV { Tab::Dev } else { Tab::Apps };
                    if next != tab {
                        tab = next;
                        let page = &mut pages[tab as usize];
                        if !page.loading && page.rows.is_empty() {
                            load(tab, page, tx.clone());
                        }
                        populate(hwnd, tab, page);
                    }
                    continue;
                }
                let page = &mut pages[tab as usize];
                if page.loading {
                    continue;
                }
                match id {
                    1 => {
                        load(tab, page, tx.clone());
                        refresh(hwnd, tab, page);
                    }
                    2 | 3 | TOGGLE => {
                        if id == TOGGLE {
                            page.toggle(index);
                        } else {
                            page.mark_missing(id == 2);
                        }
                        for (i, r) in page.rows.iter().enumerate() {
                            if checked(list, i) != r.marked {
                                select(list, i, r.marked);
                            }
                        }
                        InvalidateRect(list, null_mut(), 0);
                        refresh(hwnd, tab, page);
                    }
                    CHOOSE if tab == Tab::Dev => {
                        let Some(row) = page.rows.get_mut(index) else {
                            continue;
                        };
                        let target = match picker::show(hwnd, &row.app, &mut row.releases) {
                            Some(picker::Choice::Switch(v)) => {
                                if start_switch(hwnd, index, &row.app, v, tx.clone()) {
                                    total = 1;
                                }
                                continue;
                            }
                            Some(picker::Choice::Target(t)) => t,
                            _ => continue,
                        };
                        if target == row.app.target {
                            continue;
                        }
                        if let Err(e) = versions::apply(&mut row.app, target.as_deref()) {
                            set(status, &e);
                            continue;
                        }
                        if let Some(tool) = row.app.tool {
                            dev::detect(&mut row.app, tool);
                        }
                        row.result = None;
                        row.marked = row.missing() && (target.is_some() || row.marked);
                        page.note = if row.app.installed.is_some() {
                            format!(
                                "{} {}，无需重复安装。",
                                row.app.name,
                                row.app.local_status()
                            )
                        } else if let Some(v) = target {
                            format!("已选择 {} {v}，确认安装后才会更改本机环境。", row.app.name)
                        } else {
                            format!("{} 已恢复默认版本。", row.app.name)
                        };
                        populate(hwnd, tab, page);
                        if IsWindowVisible(list) != 0 {
                            SendMessageW(list, LVM_ENSUREVISIBLE, index, 0);
                            SendMessageW(
                                list,
                                LVM_SETITEMSTATE,
                                index,
                                &LVITEMW {
                                    state: LVIS_FOCUSED,
                                    stateMask: LVIS_FOCUSED,
                                    ..zeroed()
                                } as *const _ as isize,
                            );
                            SetFocus(list);
                        }
                    }
                    5 => browse(hwnd, root),
                    6 => {
                        set(root, "");
                        SendMessageW(fallback, BM_SETCHECK, 0, 0);
                        if let Err(e) = location::remember("") {
                            set(status, &e);
                        }
                    }
                    4 | ROW_ACTION => {
                        let mut only = None;
                        if id == ROW_ACTION {
                            let Some(row) = page.rows.get(index) else {
                                continue;
                            };
                            let p = &row.app;
                            if let Some(result) = &row.result {
                                let detail = match result {
                                    Ok(msg) | Err(msg) => msg,
                                };
                                let retry = result.is_err() && row.can_select();
                                let content = format!(
                                    "{detail}\n\n来源    {}    ·    {}\n复检    {}",
                                    plan(p),
                                    versions::label(p),
                                    p.local_status()
                                );
                                if !dialog::show(
                                    hwnd,
                                    dialog::Dialog {
                                        title: &format!("{}  ·  {}", p.name, row.state()),
                                        text: &content,
                                        action: retry.then_some("重试此项"),
                                        error: result.is_err(),
                                    },
                                ) || !retry
                                {
                                    continue;
                                }
                                only = Some(index);
                            } else if p.tool.is_some() && row.missing() {
                                only = Some(index);
                            } else if p.url.starts_with("https://") {
                                open(hwnd, &p.url);
                                continue;
                            } else {
                                MessageBoxW(
                                    hwnd,
                                    wide(&format!("{}  ·  {}\n{}", p.name, p.id, row.state()))
                                        .as_ptr(),
                                    wide("软件信息").as_ptr(),
                                    MB_OK,
                                );
                                continue;
                            }
                        }
                        match start_install(hwnd, tab, page, only, tx.clone()) {
                            Ok(count) => total = count,
                            Err(e) => {
                                set(status, &e);
                                SetFocus(root);
                            }
                        }
                    }
                    _ => {}
                }
            } else {
                if msg.message == WM_KEYDOWN && msg.wParam == 9 {
                    let focus = GetFocus();
                    let next = GetNextDlgTabItem(hwnd, focus, (GetKeyState(16) < 0) as i32);
                    if !next.is_null() {
                        SetFocus(next);
                    }
                    continue;
                }
                if msg.message == WM_KEYDOWN
                    && msg.wParam == 13
                    && (BUTTONS.contains(&(GetDlgCtrlID(msg.hwnd) as usize))
                        || CARDS.contains(&(GetDlgCtrlID(msg.hwnd) as usize)))
                {
                    SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        ImageList_Destroy(spacer);
        DeleteObject(font);
        DeleteObject(bold);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jdk17_on_open_is_not_added_to_install_missing() {
        let mut app = dev::pick("java").unwrap().remove(0);
        app.installed = Some("已安装 17.0.21.1".into());
        app.versions.push("17.0.21.1".into());
        app.jdk_packages
            .push(("17.0.21.1".into(), "17.0.21.103".into()));
        for target in [None, Some("17.0.21.103")] {
            versions::apply(&mut app, target).unwrap();
            let mut page = Page::default();
            page.loaded(Ok(vec![app.clone()]));
            page.mark_missing(true);
            let row = &page.rows[0];
            assert_eq!(row.state(), "已安装");
            assert_eq!(row.version_text(), "17.0.21.1");
            assert!(!row.description().contains("待安装"));
            assert!(page.jobs(None).is_empty());
        }
    }

    #[test]
    fn version_control_keeps_local_and_target_separate() {
        let mut page = Page::default();
        let mut apps = dev::catalog();
        apps[2].versions.push("3.14.11".into());
        apps[2].installed = Some("已安装 3.14.11".into());
        page.loaded(Ok(apps));
        assert_eq!(page.rows[0].version_text(), "选择版本");
        let row = &mut page.rows[2];
        assert_eq!(row.state(), "已安装");
        assert_eq!(row.version_text(), "3.14.11");
        assert!(!row.description().contains("3.14"));
        versions::apply(&mut row.app, Some("3.13.5")).unwrap();
        row.app.installed = None;
        assert_eq!(row.state(), "版本不同");
        assert!(row.description().contains("3.13.5"));
        assert_eq!(row.version_text(), "3.14.11");
    }

    #[test]
    fn vendor_presets_do_not_prompt_for_winget() {
        let tools = dev::pick("go,rust").unwrap();
        let layout = location::Layout::new("", false, &tools).unwrap();
        let mut jobs = tools.into_iter().enumerate().collect::<Vec<_>>();
        let prompt = confirmation(&jobs, &layout);
        assert!(prompt.contains("Go 官网") && prompt.contains("Rust 官网"));
        assert!(!prompt.contains("接受 WinGet"));
        jobs.push((2, dev::pick("java").unwrap().remove(0)));
        assert!(confirmation(&jobs, &layout).contains("接受 WinGet"));
    }

    #[test]
    fn card_actions_fit_and_follow_selection_targets() {
        for (width, height) in [(950, 590), (WIDTH, DEFAULT_HEIGHT), (1600, 900)] {
            let pos = |id| placement(id, width, height, Tab::Dev);
            assert!(grid(Tab::Dev, width, height));
            assert!(!grid(Tab::Apps, width, height));
            for i in CARDS.step_by(CARD_PARTS.len()) {
                let [x, y, w, h] = pos(i);
                let [ax, ay, aw, ah] = pos(i + 1);
                let [bx, by, bw, bh] = pos(i + 2);
                assert_eq!((ax, ay, aw + bw), (x, y + h, w));
                assert_eq!((bx, by, bh), (ax + aw, ay, ah));
                assert!(aw >= 128 && bw >= 80);
                assert!(w >= 220 && h >= 125 && ah >= 44 && ay + ah <= height - FOOT);
                assert!(x + w <= width - 28 && y >= 100);
            }
        }
    }
    #[test]
    fn dev_excludes_installed_and_keeps_failed_items_for_retry() {
        let mut page = Page::default();
        let mut tools = dev::catalog();
        tools[1].installed = Some("已检测到".into());
        page.loaded(Ok(tools.clone()));
        page.toggle(1);
        assert!(page.jobs(None).is_empty());
        assert!(page.jobs(Some(1)).is_empty());
        page.mark_missing(true);
        assert_eq!(page.jobs(None).len(), 5);
        assert_eq!(page.jobs(Some(0)).len(), 1);
        page.mark_missing(false);
        page.toggle(0);
        page.toggle(2);
        page.loaded(Ok(tools.clone()));
        assert_eq!(page.jobs(None).len(), 2);
        page.finish(
            tools,
            vec![(0, Ok("ok".into())), (2, Err("offline".into()))],
        );
        assert_eq!(page.jobs(None).len(), 1);
        assert_eq!(page.jobs(None)[0].0, 2);
        assert!(page.jobs(Some(0)).is_empty());
        let mut apps = Page::default();
        let mut data = catalog("").unwrap();
        data[0].installed = Some("已安装".into());
        apps.loaded(Ok(data));
        assert!(!apps.rows[0].marked);
        apps.toggle(0);
        assert!(apps.rows[0].marked);
        assert_eq!(page.jobs(None).len(), 1);
    }

    #[test]
    fn resizing_keeps_controls_inside_client() {
        assert_ne!(STYLE & WS_THICKFRAME, 0);
        assert_ne!(STYLE & WS_MAXIMIZEBOX, 0);
        for (width, height) in [(MIN_WIDTH, MIN_HEIGHT), (WIDTH, 742), (1920, 1040)] {
            for tab in [Tab::Dev, Tab::Apps] {
                let rect = |id| placement(id, width, height, tab);
                for id in BUTTONS.into_iter().chain([7, 8, 10, 11, 12, 17]) {
                    let [x, y, w, h] = rect(id);
                    assert!(w > 0 && h > 0 && x + w <= width && y + h <= height);
                }
                assert!(rect(NAV_APPS)[1] + rect(NAV_APPS)[3] < rect(SETUP)[1]);
                assert!(rect(SETUP)[1] + rect(SETUP)[3] < rect(UPDATE)[1]);
                assert!(rect(UPDATE)[1] + rect(UPDATE)[3] < height - FOOT);
                for (a, b) in [(8, 5), (5, 6), (12, 2), (2, 1), (10, 3), (3, 4)] {
                    assert!(rect(a)[0] + rect(a)[2] < rect(b)[0]);
                }
                assert_eq!(rect(11)[2], width - rail(width) - 56);
                assert_eq!(rect(11)[3] + tab.top() + 16 + FOOT, height);
                assert_eq!(rect(4)[0] + rect(4)[2], width - 28);
                assert!(theme::columns(rect(11)[2]).source > 190);
            }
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
                0,
                name.as_ptr(),
                name.as_ptr(),
                STYLE,
                0,
                0,
                960,
                650,
                null_mut(),
                null_mut(),
                wc.hInstance,
                null_mut(),
            );
            assert!(!hwnd.is_null());
            let list = control(hwnd, "SysListView32", "", 11, LVS_REPORT, null_mut());
            let button = control(hwnd, "BUTTON", "", 4, 0, null_mut());
            let card = control(hwnd, "BUTTON", "", CARDS.start, 0, null_mut());
            cell(list, 0, 0, "Go");
            let mut limits: MINMAXINFO = zeroed();
            SendMessageW(hwnd, WM_GETMINMAXINFO, 0, &mut limits as *mut _ as isize);
            assert!(limits.ptMinTrackSize.x >= MIN_WIDTH);
            assert!(limits.ptMinTrackSize.y >= MIN_HEIGHT);
            for (tab, w, h) in [
                (Tab::Dev, 1080, 700),
                (Tab::Dev, 830, 600),
                (Tab::Apps, 1080, 700),
            ] {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, tab as isize);
                assert_ne!(MoveWindow(hwnd, 0, 0, w, h, 0), 0);
                let mut client = zeroed();
                let mut items = zeroed();
                let mut action = zeroed();
                GetClientRect(hwnd, &mut client);
                let cards = grid(tab, client.right, client.bottom);
                let visible = |h| GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
                assert_eq!(visible(list), !cards);
                assert_eq!(visible(card), cards);
                if cards {
                    let bounds = placement(CARDS.start, client.right, client.bottom, tab);
                    GetWindowRect(card, &mut items);
                    assert_eq!(items.right - items.left, bounds[2]);
                    assert_eq!(items.bottom - items.top, bounds[3]);
                    continue;
                }
                GetWindowRect(list, &mut items);
                GetWindowRect(button, &mut action);
                assert_eq!(
                    items.right - items.left,
                    client.right - rail(client.right) - 56
                );
                assert_eq!(
                    items.bottom - items.top,
                    client.bottom - tab.top() - FOOT - 16
                );
                assert_eq!(action.right - items.right, 0);
                assert_eq!(action.top - items.bottom, 36);
            }
            DestroyWindow(hwnd);
            UnregisterClassW(name.as_ptr(), wc.hInstance);
        }
    }
}
