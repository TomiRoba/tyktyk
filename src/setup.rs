//! Installer and uninstaller. The installer is this very exe under the name TykTyk-Setup.exe:
//! it copies itself into the chosen folder, so there is nothing to unpack.
//! Everything is per user, no administrator rights; that also keeps self-updates working.

use crate::{app, art, config, gfx::{Align, Surface}, motion::*, update, win::*};
use std::{cell::Cell, fs, io, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, time::Duration};
use tiny_skia::{FillRule, LineCap, LineJoin, Stroke, Transform};
use windows::{core::*, Win32::{
    Foundation::*, Graphics::Gdi::*, System::{Com::*, Registry::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
}};

const CLASS: PCWSTR = w!("TykTykSetup");
const EXE: &str = "tyktyk.exe";
const LINK: &str = "TykTyk.lnk";
const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TykTyk");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
struct Plan {
    dir: PathBuf,
    start_menu: bool,
    desktop: bool,
    autostart: bool,
    launch: bool,
}

/// Runs the installer or uninstaller when asked to; returns whether it did.
pub fn handle(args: &[String]) -> bool {
    let has = |a: &str| args.iter().any(|x| x == a);
    let named_setup = std::env::current_exe().ok()
        .and_then(|p| Some(p.file_stem()?.to_str()?.to_lowercase().contains("setup")))
        .unwrap_or(false);
    unsafe {
        if has("--uninstall") {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            uninstall(has("--silent"));
            return true;
        }
        if !named_setup && !has("--install") {
            return false;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut plan = Plan { dir: default_dir(), start_menu: true, desktop: false, autostart: app::autostart(), launch: true };
        if let Some(d) = args.iter().position(|a| a == "--dir").and_then(|i| args.get(i + 1)) {
            plan.dir = PathBuf::from(d);
        }
        if has("--silent") {
            plan.launch = has("--launch");
            std::process::exit(install(&plan).is_err() as i32);
        }
        window(plan);
    }
    true
}

/// The previous install folder, or the usual place for per-user programs.
fn default_dir() -> PathBuf {
    installed_dir().unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("TykTyk"))
}

fn installed_dir() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, w!("InstallLocation"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) }.ok().ok()?;
    let s = String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]);
    (!s.is_empty()).then(|| PathBuf::from(s))
}

/// Asks a running copy to quit and waits for it.
fn close_running() {
    unsafe {
        if let Ok(h) = FindWindowW(app::CLASS, None) {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            if let Ok(p) = process {
                WaitForSingleObject(p, 5000);
                let _ = CloseHandle(p);
            }
        }
    }
}

fn install(plan: &Plan) -> io::Result<()> {
    let me = std::env::current_exe()?;
    fs::create_dir_all(&plan.dir)?;
    let target = plan.dir.join(EXE);
    // Prove the folder is writable before the running copy is touched.
    let fresh = plan.dir.join("tyktyk.new");
    fs::copy(&me, &fresh)?;
    close_running();
    let mut tries = 0;
    while let Err(e) = fs::rename(&fresh, &target) {
        tries += 1;
        if tries > 20 {
            let _ = fs::remove_file(&fresh);
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(150)); // antivirus may still hold the old file
    }
    for (folder, wanted) in [(&FOLDERID_Programs, plan.start_menu), (&FOLDERID_Desktop, plan.desktop)] {
        if let Some(link) = known(folder).map(|d| d.join(LINK)) {
            if wanted {
                shortcut(&link, &target).map_err(io::Error::other)?;
            } else {
                let _ = fs::remove_file(link);
            }
        }
    }
    if plan.autostart {
        app::autostart_exe(&target);
    } else {
        app::set_autostart(false);
    }
    register_uninstall(&plan.dir, &target);
    if plan.launch {
        Command::new(&target).spawn()?;
    }
    Ok(())
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

fn shortcut(link: &Path, target: &Path) -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(d) = target.parent() {
            l.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?;
        }
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(link.as_os_str()), true)
    }
}

fn set_text(name: PCWSTR, v: &str) {
    let v = wide(v);
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, KEY, name, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2);
    }
}

/// Makes TykTyk show up in Windows Settings → Apps.
fn register_uninstall(dir: &Path, exe: &Path) {
    set_text(w!("DisplayName"), "TykTyk");
    set_text(w!("DisplayVersion"), update::VERSION);
    set_text(w!("Publisher"), "TykTyk contributors");
    set_text(w!("URLInfoAbout"), env!("CARGO_PKG_REPOSITORY"));
    set_text(w!("InstallLocation"), &dir.display().to_string());
    set_text(w!("DisplayIcon"), &exe.display().to_string());
    set_text(w!("UninstallString"), &format!("\"{}\" --uninstall", exe.display()));
    set_text(w!("QuietUninstallString"), &format!("\"{}\" --uninstall --silent", exe.display()));
    let kb = fs::metadata(exe).map_or(0, |m| m.len() as u32 / 1024);
    for (name, v) in [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), kb)] {
        unsafe {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, KEY, name, REG_DWORD.0, Some(&v as *const _ as _), 4);
        }
    }
}

fn is_installed_here() -> bool {
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    here.is_some() && here == installed_dir()
}

/// A self-update replaces only the exe; keep the version shown by Windows honest.
pub fn sync_version() {
    if is_installed_here() {
        set_text(w!("DisplayVersion"), update::VERSION);
    }
}

fn uninstall(silent: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    if !is_installed_here() {
        return; // a portable copy has nothing to remove
    }
    if !silent {
        let text = tr("Remove TykTyk and its settings from this computer?", "Удалить TykTyk и его настройки с этого компьютера?");
        if unsafe { MessageBoxW(None, &HSTRING::from(text), w!("TykTyk"), MB_YESNO | MB_ICONQUESTION) } != IDYES {
            return;
        }
    }
    close_running();
    for folder in [&FOLDERID_Programs, &FOLDERID_Desktop] {
        if let Some(d) = known(folder) {
            let _ = fs::remove_file(d.join(LINK));
        }
    }
    if app::autostart_target().is_some_and(|t| Path::new(&t) == exe) {
        app::set_autostart(false);
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, KEY);
    }
    config::remove();
    // An exe cannot delete itself while it runs. Only our own files go, and the folder only if it is empty then.
    let _ = Command::new("cmd.exe")
        .raw_arg("/d /c ping -n 3 127.0.0.1 >nul & del /f /q tyktyk.exe tyktyk.old tyktyk.new & cd .. & rmdir \"%TYKTYK_DIR%\"")
        .env("TYKTYK_DIR", dir)
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if !silent {
        unsafe { MessageBoxW(None, &HSTRING::from(tr("TykTyk is removed. Bye!", "TykTyk удалён. Пока!")), w!("TykTyk"), MB_OK | MB_ICONINFORMATION) };
    }
}

// ---- window ----

const W: f32 = 620.0;
const H: f32 = 424.0;
const TIMER: usize = 1;
const MSG_BROWSE: u32 = WM_APP + 1;
type Rect = (f32, f32, f32, f32);
const BROWSE: Rect = (488.0, 92.0, 112.0, 38.0);
const INSTALL: Rect = (232.0, 346.0, 368.0, 56.0);
const CHECKS: usize = 4;
/// Keyboard order: folder, checkboxes, install.
const STOPS: usize = CHECKS + 2;

fn stop_rect(i: usize) -> Rect {
    match i {
        0 => BROWSE,
        i if i <= CHECKS => (232.0, 150.0 + 42.0 * (i - 1) as f32, 368.0, 38.0),
        _ => INSTALL,
    }
}

struct Ui {
    hwnd: HWND,
    scale: f32,
    plan: Plan,
    surface: Option<Surface>,
    hover: Option<usize>,
    focus: Option<usize>,
    error: Option<&'static str>,
    done: bool,
    tap: Tap,
    series: Series,
    flash: Option<(u8, f64)>,
}

thread_local!(static UI: Cell<*mut Ui> = const { Cell::new(std::ptr::null_mut()) });

unsafe fn window(plan: Plan) {
    let Some((hwnd, scale)) = open_panel(CLASS, w!("TykTyk Setup"), wndproc, W, H) else { return };
    let mut ui = Ui {
        hwnd,
        scale,
        plan,
        surface: None,
        hover: None,
        focus: None,
        error: None,
        done: false,
        tap: Tap::default(),
        series: Series::default(),
        flash: None,
    };
    UI.set(&mut ui);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        DispatchMessageW(&msg);
    }
    UI.set(std::ptr::null_mut());
}

unsafe fn browse(owner: HWND, start: &Path) -> Option<PathBuf> {
    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
    if let Some(parent) = start.ancestors().skip(1).find(|p| p.is_dir()) {
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(parent.as_os_str()), None) {
            let _ = d.SetFolder(&item);
        }
    }
    d.Show(owner).ok()?;
    let name = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let path = name.to_string().ok().map(PathBuf::from);
    CoTaskMemFree(Some(name.0 as _));
    path.map(own_folder)
}

/// Never spill into a shared folder: picking D:\Apps installs into D:\Apps\TykTyk.
fn own_folder(p: PathBuf) -> PathBuf {
    let ours = p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("tyktyk"));
    if ours { p } else { p.join("TykTyk") }
}

impl Ui {
    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    fn poke(&mut self) {
        let t = now();
        let hit = self.series.press(t, 0.6);
        self.tap.press(hit, t);
        unsafe { SetTimer(self.hwnd, TIMER, 15, None) };
    }

    fn tick(&mut self) {
        let t = now();
        if let (_, Some(hit)) = self.tap.step(t) {
            self.flash = (hit.flash > 0).then_some((hit.flash, t));
        }
        if self.flash.is_some_and(|(_, b)| flash_at(t - b).is_none()) {
            self.flash = None;
        }
        if self.tap.idle() && self.flash.is_none() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER);
            }
        }
        self.redraw();
    }

    fn activate(&mut self, i: usize) {
        unsafe {
            if i == STOPS - 1 {
                if self.done {
                    let _ = DestroyWindow(self.hwnd);
                    return;
                }
                match install(&self.plan) {
                    Ok(()) if self.plan.launch => {
                        let _ = DestroyWindow(self.hwnd);
                        return;
                    }
                    Ok(()) => (self.done, self.error) = (true, None),
                    Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                        self.error = Some(tr("No access to this folder, pick another one", "Нет доступа к этой папке, выберите другую"))
                    }
                    Err(_) => self.error = Some(tr("Could not install here, try another folder", "Сюда не установить, попробуйте другую папку")),
                }
            } else if self.done {
                return;
            } else if i == 0 {
                let _ = PostMessageW(self.hwnd, MSG_BROWSE, WPARAM(0), LPARAM(0));
            } else {
                let p = &mut self.plan;
                let flag = [&mut p.start_menu, &mut p.desktop, &mut p.autostart, &mut p.launch].into_iter().nth(i - 1).unwrap();
                *flag = !*flag;
            }
        }
        self.poke();
        self.redraw();
    }

    fn paint(&mut self) {
        let s = self.scale;
        let (pw, ph) = ((W * s) as i32, (H * s) as i32);
        let Some(mut surface) = self.surface.take().or_else(|| Surface::new(pw, ph)) else { return };
        let t = now();
        let tf = Transform::from_scale(s, s);
        let flags = [self.plan.start_menu, self.plan.desktop, self.plan.autostart, self.plan.launch];
        {
            let mut pm = surface.pixmap();
            let pm = &mut pm;
            pm.fill(art::rgb(art::SUN, 1.0));
            let bx = |pm: &mut tiny_skia::PixmapMut, b: Rect, r: f32, c: u32| {
                pm.fill_path(&art::round_rect(b.0, b.1, b.2, b.3, r), &art::paint(art::rgb(c, 1.0)), FillRule::Winding, tf, None);
            };
            let (pose, _) = self.tap.step(t);
            let tip = (76.0 * s, 128.0 * s);
            if let Some((level, born)) = self.flash {
                if let Some((k, _)) = flash_at(t - born) {
                    art::draw_flash(pm, level, tip, 70.0 * k * s);
                }
            }
            art::draw_pointer(pm, 0, 0xFFFFFF, art::placement(tip, 1.35 * s, 0.3, pose), pose);
            bx(pm, (216.0, 52.0, W - 216.0, H - 52.0), 0.1, art::SUN);
            bx(pm, (232.0, 92.0, 248.0, 38.0), 10.0, 0xFFF1C2);
            bx(pm, BROWSE, 10.0, if self.hover == Some(0) { 0xFFFAE8 } else { 0xFFF1C2 });
            for (i, on) in flags.into_iter().enumerate() {
                let b = stop_rect(i + 1);
                let c = (b.0, b.1 + 7.0, 24.0, 24.0);
                bx(pm, c, 7.0, if on { art::BERRY } else if self.hover == Some(i + 1) { 0xFFFAE8 } else { 0xFFF1C2 });
                let edge = Stroke { width: 2.0, ..Default::default() };
                pm.stroke_path(&art::round_rect(c.0, c.1, c.2, c.3, 7.0), &art::paint(art::rgb(art::INK, 1.0)), &edge, tf, None);
                if on {
                    let tick = art::path(&format!("M {} {} L {} {} L {} {}", c.0 + 6.5, c.1 + 12.5, c.0 + 10.5, c.1 + 16.5, c.0 + 17.5, c.1 + 8.0));
                    let st = Stroke { width: 3.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
                    pm.stroke_path(&tick, &art::paint(art::rgb(0xFFFFFF, 1.0)), &st, tf, None);
                }
            }
            bx(pm, INSTALL, 14.0, if self.hover == Some(STOPS - 1) { 0x392E63 } else { art::INK });
            if let Some(f) = self.focus {
                let b = stop_rect(f);
                let ring = art::round_rect(b.0 - 4.0, b.1 - 4.0, b.2 + 8.0, b.3 + 8.0, 14.0);
                pm.stroke_path(&ring, &art::paint(art::rgb(0xFFFFFF, 1.0)), &Stroke { width: 2.0, ..Default::default() }, tf, None);
            }
        }
        let say = |r: Rect, text: &str, size: f32, weight: i32, color: u32, a: Align| surface.text(s, r, text, size, weight, color, a);
        let title = if self.done { tr("All set!", "Готово!") } else { tr("Install TykTyk", "Установка TykTyk") };
        say((232.0, 10.0, 360.0, 42.0), title, 27.0, 800, art::INK, Align::Left);
        let (sub, color) = match self.error {
            Some(e) => (e, 0xB3123A),
            None => (tr("Folder", "Папка установки"), art::INK),
        };
        say((232.0, 62.0, 368.0, 26.0), sub, 14.0, if self.error.is_some() { 700 } else { 500 }, color, Align::Left);
        say((244.0, 92.0, 226.0, 38.0), &self.plan.dir.display().to_string(), 13.0, 500, art::INK, Align::Left);
        say(BROWSE, tr("Browse…", "Выбрать…"), 14.0, 600, art::INK, Align::Center);
        let labels = [
            tr("Add to the Start menu", "Добавить в меню «Пуск»"),
            tr("Shortcut on the desktop", "Ярлык на рабочем столе"),
            tr("Start with Windows", "Запускать вместе с Windows"),
            tr("Launch right after installing", "Запустить после установки"),
        ];
        for (i, l) in labels.into_iter().enumerate() {
            let b = stop_rect(i + 1);
            say((b.0 + 36.0, b.1, b.2 - 36.0, b.3), l, 15.0, 500, art::INK, Align::Left);
        }
        say(INSTALL, if self.done { tr("Close", "Закрыть") } else { tr("Install", "Установить") }, 19.0, 700, 0xFFFFFF, Align::Center);
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(self.hwnd, &mut ps);
            let _ = BitBlt(dc, 0, 0, pw, ph, surface.dc, 0, 0, SRCCOPY);
            let _ = EndPaint(self.hwnd, &ps);
        }
        self.surface = Some(surface);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(u) = UI.get().as_mut() else { return DefWindowProcW(hwnd, msg, wp, lp) };
    let p = ((lp.0 & 0xFFFF) as i16 as f32 / u.scale, (lp.0 >> 16 & 0xFFFF) as i16 as f32 / u.scale);
    let hit = || (0..STOPS).find(|&i| {
        let b = stop_rect(i);
        p.0 >= b.0 && p.0 < b.0 + b.2 && p.1 >= b.1 && p.1 < b.1 + b.3
    });
    match msg {
        WM_PAINT => u.paint(),
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => u.tick(),
        WM_MOUSEMOVE => {
            let h = hit();
            if h != u.hover {
                u.hover = h;
                u.redraw();
            }
        }
        WM_LBUTTONDOWN => {
            u.focus = None;
            match hit() {
                Some(i) => u.activate(i),
                None if p.0 < 216.0 => u.poke(),
                None => u.redraw(),
            }
        }
        WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_TAB => {
                let back = GetKeyState(VK_SHIFT.0 as i32) < 0;
                u.focus = Some(match u.focus {
                    None => if back { STOPS - 1 } else { 0 },
                    Some(i) => (i + if back { STOPS - 1 } else { 1 }) % STOPS,
                });
                u.redraw();
            }
            VK_SPACE => {
                if let Some(i) = u.focus {
                    u.activate(i);
                }
            }
            VK_RETURN => u.activate(u.focus.unwrap_or(STOPS - 1)),
            VK_ESCAPE => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        },
        MSG_BROWSE => {
            let start = u.plan.dir.clone();
            if let Some(d) = browse(hwnd, &start) {
                u.plan.dir = d;
                u.error = None;
            }
            u.redraw();
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_folder_gets_its_own_subfolder() {
        assert_eq!(own_folder(r"D:\Apps".into()), PathBuf::from(r"D:\Apps\TykTyk"));
        assert_eq!(own_folder(r"D:\tyktyk".into()), PathBuf::from(r"D:\tyktyk"));
        assert_eq!(own_folder(r"D:\".into()), PathBuf::from(r"D:\TykTyk"));
    }
}
