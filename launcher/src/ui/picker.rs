//! Version selection never starts an installer. The worker owns only a
//! channel, so closing the dialog during a slow request is safe.
use super::*;
use std::{cell::RefCell, sync::mpsc::Receiver};
use theme::{fill, label, panel, rect, CANVAS, EDGE, ERROR, GREEN, INK, LINE, MUTED, PANEL, TINT};

const SEARCH: i32 = 21;
const LIST: i32 = 22;
const GUIDE: i32 = 23;
const WIDTH: i32 = 506;
const ITEM: i32 = 34;
const LIST_Y: i32 = 176;
const BOTTOM: i32 = 100;

struct Picker<'a> {
    app: &'a App,
    rx: Receiver<Result<Vec<String>>>,
    feed: RefCell<Option<Result<Vec<String>>>>,
    rows: RefCell<Vec<Option<String>>>,
    chosen: RefCell<Option<String>>,
    error: RefCell<String>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Choice {
    Target(Option<String>),
    Switch(String),
    Keep,
}

fn guide(app: &App) -> Option<(&'static str, &'static str)> {
    if app.manager.is_some() {
        return None;
    }
    match app.tool?.key {
        "python" => Some((
            "pyenv-win 安装指南",
            "https://github.com/pyenv-win/pyenv-win#installation",
        )),
        "node" => Some((
            "NVM 安装指南",
            "https://github.com/coreybutler/nvm-windows#installation--upgrades",
        )),
        "rust" => Some(("rustup 安装指南", "https://rustup.rs/")),
        _ => None,
    }
}

fn choice(app: &App, selected: Option<String>) -> Choice {
    if let Some(v) = &selected {
        if app.can_switch(v) && app.active() != Some(v) {
            return Choice::Switch(v.clone());
        }
        if app.installed_version(v).is_some() {
            return if app.target.is_some() {
                Choice::Target(None)
            } else {
                Choice::Keep
            };
        }
    }
    Choice::Target(selected)
}

pub(super) unsafe fn show(
    parent: HWND,
    app: &App,
    cache: &mut Option<Vec<String>>,
) -> Option<Choice> {
    let tool = app.tool?;
    let (tx, rx) = channel();
    if cache.is_none() {
        thread::spawn(move || {
            let _ = tx.send(versions::available(tool));
        });
    }
    let data = Picker {
        app,
        rx,
        feed: RefCell::new(cache.take().map(Ok)),
        rows: RefCell::new(vec![]),
        chosen: RefCell::new(None),
        error: RefCell::new(String::new()),
    };
    let result = dialog::modal(parent, Some(proc), &data as *const _ as isize);
    *cache = data.feed.into_inner().and_then(|v| v.ok());
    (result == IDOK as isize).then(|| choice(app, data.chosen.into_inner()))
}

// No implicit choice on a partial match. The user may explicitly enter an
// unlisted version when the source is unavailable or only shows recent releases.
fn options(app: &App, feed: &[String], q: &str) -> Vec<Option<String>> {
    let tool = app.tool.unwrap();
    let mut values: Vec<_> = feed
        .iter()
        .chain(app.target.iter())
        .filter(|v| {
            v.starts_with(q)
                && versions::package(tool, v).is_some()
                && app.installed_version(v).is_none()
        })
        .cloned()
        .collect();
    if app.installed_version(q).is_none()
        && versions::package(tool, q).is_some()
        && !values.iter().any(|v| v == q)
        && (values.is_empty() || q.matches('.').count() >= 2)
    {
        values.push(q.into());
    }
    versions::sort(&mut values);
    let mut rows: Vec<_> = app
        .versions
        .iter()
        .filter(|v| {
            v.starts_with(q)
                || app
                    .jdk_packages
                    .iter()
                    .any(|(runtime, package)| runtime == *v && package.starts_with(q))
        })
        .cloned()
        .map(Some)
        .collect();
    rows.sort_by_key(|v| v.as_deref() != app.active());
    if q.is_empty() {
        rows.push(None);
    }
    rows.extend(values.into_iter().map(Some));
    rows
}

fn description(app: &App, v: Option<&str>) -> String {
    match v {
        None => format!("默认安装方案    ·    {}", app.tool.unwrap().detail),
        Some(v) => match app.jdk_packages.iter().find(|(runtime, _)| runtime == v) {
            Some((_, package)) => format!("{v}    ·    安装包 {package}"),
            None => v.into(),
        },
    }
}

unsafe fn query(h: HWND) -> String {
    let mut buf = [0; 32];
    let n = GetDlgItemTextW(h, SEARCH, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize]).trim().into()
}

unsafe fn selected(h: HWND, s: &Picker) -> Option<Option<String>> {
    let i = SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0);
    s.rows.borrow().get(i as usize).cloned()
}

unsafe fn update_action(h: HWND, s: &Picker) {
    let title = match selected(h, s).map(|v| choice(s.app, v)) {
        Some(Choice::Switch(_)) => "切换版本",
        Some(Choice::Keep) => "完成",
        Some(Choice::Target(None)) if s.app.target.is_some() => "恢复默认",
        Some(Choice::Target(Some(_))) => "选为安装版本",
        _ => "应用版本",
    };
    let button = GetDlgItem(h, IDOK);
    set(button, title);
    InvalidateRect(button, null_mut(), 0);
    InvalidateRect(h, null_mut(), 0);
}

unsafe fn refresh_list(h: HWND, s: &Picker, keep: Option<Option<String>>) {
    let list = GetDlgItem(h, LIST);
    if list.is_null() {
        return;
    }
    let q = query(h);
    let choices = options(
        s.app,
        s.feed
            .borrow()
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map_or(&[], Vec::as_slice),
        &q,
    );
    let wanted = keep
        .unwrap_or_else(|| (!q.is_empty()).then_some(q))
        .map(|v| s.app.installed_version(&v).map(String::from).unwrap_or(v));
    let selected = choices.iter().position(|v| *v == wanted);
    let labels = choices
        .iter()
        .map(|v| description(s.app, v.as_deref()))
        .collect::<Vec<_>>();
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    s.rows.replace(choices);
    s.error.borrow_mut().clear();
    for text in labels {
        SendMessageW(list, LB_ADDSTRING, 0, wide(&text).as_ptr() as isize);
    }
    SendMessageW(list, LB_SETCURSEL, selected.unwrap_or(usize::MAX), 0);
    if let Some(index) = selected {
        SendMessageW(list, LB_SETTOPINDEX, index.saturating_sub(2), 0);
    }
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    InvalidateRect(list, null_mut(), 0);
    update_action(h, s);
}

unsafe fn draw_row(d: &DRAWITEMSTRUCT, s: &Picker) {
    if d.itemID == u32::MAX {
        return;
    }
    let Some(v) = s.rows.borrow().get(d.itemID as usize).cloned() else {
        return;
    };
    let dc = d.hDC;
    let r = d.rcItem;
    let on = d.itemState & ODS_SELECTED != 0;
    let bg = if on { TINT } else { PANEL };
    let ink = if on { GREEN } else { INK };
    let value = description(s.app, v.as_deref());
    fill(dc, r, bg);
    if on {
        label(
            dc,
            rect(6, r.top, 24, ITEM),
            "\u{e73e}",
            13,
            true,
            GREEN,
            true,
        );
    }
    label(
        dc,
        rect(
            36,
            r.top,
            r.right - if v.is_some() { 130 } else { 48 },
            ITEM,
        ),
        &value,
        14,
        on,
        ink,
        false,
    );
    if let Some(v) = v {
        let tag = if s.app.active() == Some(v.as_str()) {
            "当前默认"
        } else if s.app.can_switch(&v) {
            "可切换"
        } else if s.app.versions.contains(&v) {
            "已安装"
        } else if s
            .feed
            .borrow()
            .as_ref()
            .is_some_and(|r| r.as_ref().is_ok_and(|vs| vs.contains(&v)))
        {
            ""
        } else {
            "手动指定"
        };
        label(
            dc,
            rect(r.right - 92, r.top, 84, ITEM),
            tag,
            13,
            false,
            if on || tag == "当前默认" {
                GREEN
            } else if tag == "可切换" {
                0x98c9ff
            } else {
                MUTED
            },
            true,
        );
    }
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(dc, &r);
    }
}

unsafe fn paint(h: HWND, s: &Picker) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    let bottom = r.bottom - BOTTOM;
    fill(dc, r, CANVAS);
    label(
        dc,
        rect(24, 14, WIDTH - 48, 34),
        &format!("选择 {} 版本", s.app.name),
        22,
        true,
        INK,
        false,
    );
    let local = if !s.app.jdks.homes.is_empty() {
        format!(
            "默认 JDK  {}    ·    本机已装 {} 个版本",
            s.app.active().unwrap_or("未确认"),
            s.app.versions.len()
        )
    } else if let Some(m) = &s.app.manager {
        format!(
            "{}    ·    默认版本  {}    ·    本机已装 {} 个版本",
            m.name(),
            s.app.active().unwrap_or("未确认"),
            s.app.versions.len()
        )
    } else if s.app.versions.is_empty() {
        s.app.local_status().to_owned()
    } else {
        format!("本机    {}", s.app.versions.join("、"))
    };
    label(
        dc,
        rect(25, 49, WIDTH - 48, 24),
        &local,
        14,
        false,
        MUTED,
        false,
    );
    let focused = GetFocus() == GetDlgItem(h, SEARCH);
    panel(
        dc,
        rect(24, 83, WIDTH - 48, 42),
        16,
        PANEL,
        if focused { GREEN } else { EDGE },
    );
    label(dc, rect(30, 83, 32, 42), "\u{e721}", 15, false, MUTED, true);
    let count = s.rows.borrow().iter().flatten().count();
    let info = match s.feed.borrow().as_ref() {
        None => "正在读取可用版本…".to_string(),
        Some(Ok(_)) => format!("可选版本  ·  {count}"),
        Some(Err(_)) => "在线列表不可用".into(),
    };
    label(dc, rect(25, 130, 210, 38), &info, 13, true, MUTED, false);
    label(
        dc,
        rect(235, 130, WIDTH - 255, 38),
        "输入版本号筛选，或从列表选择",
        13,
        false,
        MUTED,
        true,
    );
    panel(
        dc,
        rect(24, LIST_Y - 6, WIDTH - 48, bottom - LIST_Y + 12),
        16,
        PANEL,
        LINE,
    );
    let bad = !s.error.borrow().is_empty();
    let failed = s.feed.borrow().as_ref().is_some_and(|r| r.is_err());
    let switching = matches!(
        selected(h, s).map(|v| choice(s.app, v)),
        Some(Choice::Switch(_))
    );
    let notice = if bad {
        s.error.borrow().clone()
    } else if switching && s.app.tool.unwrap().key == "java" {
        "将同步设置 JAVA_HOME 和 Path，重新打开终端后生效。".into()
    } else if switching {
        "将切换管理器的默认版本。项目单独指定的版本仍优先生效。".into()
    } else if failed {
        "在线列表暂不可用，仍可选择本机版本或输入完整版本号。".into()
    } else if s.rows.borrow().is_empty() {
        "请输入受支持的完整版本号，或缩短搜索内容。".into()
    } else if s.app.manager.is_some() || !s.app.jdks.homes.is_empty() {
        "已标注「可切换」的版本可以直接使用，新版本可加入安装清单。".into()
    } else if s.app.tool.unwrap().key == "python" {
        "独立安装的 Python 可直接使用。切换默认版本需由 pyenv-win 管理。".into()
    } else if s.app.tool.unwrap().key == "node" {
        "切换默认版本需由 NVM 管理。".into()
    } else {
        "应用后加入待安装清单。部分安装器不支持降级。".into()
    };
    label(
        dc,
        rect(25, bottom + 10, WIDTH - 48, 28),
        &notice,
        13,
        false,
        if bad || (failed && !switching) {
            ERROR
        } else {
            MUTED
        },
        false,
    );
    EndPaint(h, &ps);
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
    }
    let data = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Picker<'_>;
    if data.is_null() {
        return 0;
    }
    let s = &*data;
    match msg {
        WM_INITDIALOG => {
            theme::dark_frame(h);
            set(h, "NewPC  ·  版本管理");
            let mut work = zeroed::<RECT>();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as _, 0);
            let rows = ((work.bottom - work.top - LIST_Y - BOTTOM - 60) / ITEM).clamp(3, 7);
            let height = LIST_Y + ITEM * rows + BOTTOM;
            dialog::center(h, WIDTH, height, work);
            let font = SendMessageW(GetDlgItem(GetParent(h), 10), WM_GETFONT, 0, 0);
            let search = dialog::child(
                h,
                font,
                "EDIT",
                "",
                SEARCH,
                ES_AUTOHSCROLL as u32,
                [66, 94, WIDTH - 104, 23],
            );
            SendMessageW(search, EM_SETLIMITTEXT, 24, 0);
            let list = dialog::child(
                h,
                font,
                "LISTBOX",
                "",
                LIST,
                WS_VSCROLL
                    | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS)
                        as u32,
                [30, LIST_Y, WIDTH - 60, ITEM * rows],
            );
            SendMessageW(list, LB_SETITEMHEIGHT, 0, ITEM as isize);
            if let Some((title, _)) = guide(s.app) {
                dialog::child(
                    h,
                    font,
                    "BUTTON",
                    title,
                    GUIDE,
                    BS_OWNERDRAW as u32,
                    [24, height - 58, 174, 38],
                );
            }
            dialog::child(
                h,
                font,
                "BUTTON",
                "取消",
                IDCANCEL,
                BS_OWNERDRAW as u32,
                [WIDTH - 260, height - 58, 104, 38],
            );
            dialog::child(
                h,
                font,
                "BUTTON",
                "应用版本",
                IDOK,
                BS_OWNERDRAW as u32,
                [WIDTH - 144, height - 58, 120, 38],
            );
            SendMessageW(h, DM_SETDEFID, IDOK as usize, 0);
            let initial = s
                .app
                .target
                .clone()
                .or_else(|| s.app.local_version().map(String::from));
            refresh_list(h, s, Some(initial));
            if s.feed.borrow().is_none() {
                SetTimer(h, 1, 100, None);
            }
            SetFocus(search);
            0
        }
        WM_TIMER if w == 1 => {
            if let Ok(result) = s.rx.try_recv() {
                KillTimer(h, 1);
                let keep = selected(h, s);
                s.feed.replace(Some(result));
                refresh_list(h, s, keep);
            }
            1
        }
        WM_MEASUREITEM if w == LIST as usize => {
            (*(l as *mut MEASUREITEMSTRUCT)).itemHeight = ITEM as u32;
            1
        }
        WM_DRAWITEM if w == LIST as usize => {
            draw_row(&*(l as *const DRAWITEMSTRUCT), s);
            1
        }
        WM_PAINT => {
            paint(h, s);
            1
        }
        WM_SETCURSOR if GetDlgCtrlID(w as HWND) == GUIDE => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        }
        WM_COMMAND if w as u16 as i32 == GUIDE && w >> 16 == 0 => {
            if let Some((_, url)) = guide(s.app) {
                open(h, url);
            }
            1
        }
        WM_COMMAND if w as u16 as i32 == SEARCH => {
            if (w >> 16) as u32 == EN_CHANGE {
                refresh_list(h, s, None);
            } else {
                InvalidateRect(h, null_mut(), 0);
            }
            1
        }
        WM_COMMAND if w as u16 as i32 == LIST && (w >> 16) as u32 == LBN_SELCHANGE => {
            s.error.borrow_mut().clear();
            update_action(h, s);
            1
        }
        WM_COMMAND
            if (w as u16 as i32 == IDOK && w >> 16 == 0)
                || (w as u16 as i32 == LIST && (w >> 16) as u32 == LBN_DBLCLK) =>
        {
            if let Some(choice) = selected(h, s) {
                s.chosen.replace(choice);
                EndDialog(h, IDOK as isize);
            } else {
                s.error
                    .replace("请在列表中选择一项，或输入完整版本号。".into());
                InvalidateRect(h, null_mut(), 0);
            }
            1
        }
        _ => dialog::proc(h, msg, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jdk_package_and_runtime_are_one_installed_choice() {
        let mut app = dev::catalog()
            .into_iter()
            .find(|a| a.tool.unwrap().key == "java")
            .unwrap();
        app.versions.push("17.0.21.1".into());
        app.jdk_packages
            .push(("17.0.21.1".into(), "17.0.21.103".into()));
        let feed = vec!["17.0.21.103".into(), "17.0.21.102".into()];
        assert_eq!(
            options(&app, &feed, ""),
            [Some("17.0.21.1".into()), None, Some("17.0.21.102".into())]
        );
        assert_eq!(
            options(&app, &feed, "17.0.21.103"),
            [Some("17.0.21.1".into())]
        );
        assert_eq!(choice(&app, Some("17.0.21.103".into())), Choice::Keep);
        assert_eq!(
            choice(&app, Some("17.0.21.102".into())),
            Choice::Target(Some("17.0.21.102".into()))
        );
    }
    #[test]
    fn local_jdk_switches_without_a_version_manager_or_online_feed() {
        let mut app = dev::pick("java").unwrap().remove(0);
        app.versions = vec!["21.0.13.1".into(), "17.0.21.1".into()];
        app.jdks.homes = vec![
            ("17.0.21.1".into(), r"C:\jdk17".into()),
            ("21.0.13.1".into(), r"C:\jdk21".into()),
        ];
        app.jdks.current = Some("17.0.21.1".into());
        let rows = options(&app, &[], "");
        assert_eq!(app.local_version(), Some("17.0.21.1"));
        assert_eq!(choice(&app, rows[0].clone()), Choice::Keep);
        assert_eq!(
            choice(&app, rows[1].clone()),
            Choice::Switch("21.0.13.1".into())
        );
        assert_eq!(
            choice(&app, Some("11.0.27.1".into())),
            Choice::Target(Some("11.0.27.1".into()))
        );
    }
    #[test]
    fn filter_keeps_default_and_exact_pins_distinct() {
        let mut app = dev::pick("go@1.25.0").unwrap().remove(0);
        app.versions.push("1.26.3".into());
        let feed = vec!["1.26.3".into(), "1.26.11".into()];
        let all = options(&app, &feed, "");
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].as_deref(), Some("1.26.3"));
        assert!(all[1].is_none());
        assert_eq!(
            options(&app, &feed, "1.26"),
            [Some("1.26.3".into()), Some("1.26.11".into())]
        );
        assert_eq!(options(&app, &[], "1.24.8"), [Some("1.24.8".into())]);
        assert!(options(&app, &[], "--force").is_empty());
    }
}
