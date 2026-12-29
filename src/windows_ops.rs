use crate::{capture, lcu::Result};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::OsString,
    fs,
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, TerminateProcess,
        },
    },
    UI::WindowsAndMessaging::{GetWindowDisplayAffinity, SetWindowDisplayAffinity},
};

const LEAGUE: &[&str] = &[
    "leagueclient.exe",
    "leagueclientux.exe",
    "leagueclientuxrender.exe",
    "leaguecrashhandler.exe",
    "leaguecrashhandler64.exe",
];
const RIOT: &[&str] = &[
    "riotclientservices.exe",
    "riotclientux.exe",
    "riotclientuxrender.exe",
    "riotclientcrashhandler.exe",
    "riot client.exe",
];

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn affinity_result(ok: i32) -> std::result::Result<(), u32> {
    if ok == 0 {
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

#[test]
fn capture_errors_are_sampled_on_failure_and_ignored_on_success() {
    use windows_sys::Win32::Foundation::SetLastError;
    unsafe { SetLastError(5) };
    let set = affinity_result(0);
    unsafe { SetLastError(87) };
    let read = affinity_result(0);
    unsafe { SetLastError(1234) };
    let success = affinity_result(1);
    assert_eq!((set, read, success), (Err(5), Err(87), Ok(())));
}

pub fn capture_exclusion(window: &winit::window::Window, enabled: bool) -> capture::Outcome {
    let Ok(borrowed) = window.window_handle() else {
        return capture::Outcome::NoWindow;
    };
    let RawWindowHandle::Win32(handle) = borrowed.as_raw() else {
        return capture::Outcome::NoWindow;
    };
    // Only the app's own top-level window, synchronously on its event thread.
    // Snapshot each failure before any other Win32 call. The getter may be
    // unavailable (layering/composition), even if the setter succeeded.
    let hwnd = handle.hwnd.get() as _;
    let set =
        affinity_result(unsafe { SetWindowDisplayAffinity(hwnd, capture::affinity(enabled)) });
    let mut value = 0;
    let read =
        affinity_result(unsafe { GetWindowDisplayAffinity(hwnd, &mut value) }).map(|()| value);
    capture::Outcome::Windows { set, read }
}

fn install() -> Result<PathBuf> {
    let lockfile = crate::lcu::lockfile();
    let path = lockfile.parent().ok_or("League install path unavailable")?;
    let root = fs::canonicalize(path).map_err(|_| "League install path unavailable")?;
    if !root.join("LeagueClient.exe").is_file() {
        return Err("LeagueClient.exe not found in the selected installation".into());
    }
    Ok(root)
}

fn process_snapshot() -> Result<Vec<(u32, String)>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err("Could not read running processes".into());
    }
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    let mut processes = Vec::new();
    while found != 0 {
        let len = entry
            .szExeFile
            .iter()
            .position(|ch| *ch == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
        processes.push((entry.th32ProcessID, name));
        found = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    Ok(processes)
}

fn close_process(pid: u32, root: &Path, expected: &str) -> bool {
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
            0,
            pid,
        )
    };
    if process.is_null() {
        return false;
    }
    let process = Handle(process);
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut len) } == 0 {
        return false;
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
    let Ok(path) = fs::canonicalize(path) else {
        return false;
    };
    let matches = path.starts_with(root)
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(expected));
    matches && unsafe { TerminateProcess(process.0, 0) } != 0
}

fn close_clients(league: &Path, riot: Option<&Path>) -> Result<usize> {
    let processes = process_snapshot()?;
    if processes
        .iter()
        .any(|(_, name)| name == "league of legends.exe")
    {
        return Err("Close the running game before using this action".into());
    }
    let mut closed = 0;
    for (pid, name) in processes {
        let root = if LEAGUE.contains(&name.as_str()) {
            Some(league)
        } else if RIOT.contains(&name.as_str()) {
            riot
        } else {
            None
        };
        if let Some(root) = root
            && close_process(pid, root, &name)
        {
            closed += 1;
        }
    }
    Ok(closed)
}

fn remove_target(root: &Path, relative: &str) -> Result<bool> {
    let path = root.join(relative);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err.to_string()),
    };
    // Refuse junctions/symlinks and any target redirected by an ancestor.
    let actual = fs::canonicalize(&path).map_err(|err| err.to_string())?;
    if actual != path || !actual.starts_with(root) || meta.file_attributes() & 0x400 != 0 {
        return Err("Skipped a redirected log target".into());
    }
    if meta.is_dir() {
        fs::remove_dir_all(actual)
    } else {
        fs::remove_file(actual)
    }
    .map_err(|err| err.to_string())?;
    Ok(true)
}

pub struct Maintenance {
    pub clean: bool,
    league: PathBuf,
    riot: Option<PathBuf>,
}

// A redirected sibling is outside the folder the user reviewed.
fn riot_sibling(league: &Path) -> Result<Option<PathBuf>> {
    let path = league
        .parent()
        .ok_or("Expected an installation folder")?
        .join("Riot Client");
    match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(meta)
            if meta.is_dir()
                && meta.file_attributes() & 0x400 == 0
                && fs::canonicalize(&path).as_ref().ok() == Some(&path) =>
        {
            Ok(Some(path))
        }
        _ => Err("Cannot verify the adjacent Riot Client folder.".into()),
    }
}

impl Maintenance {
    pub fn prepare(clean: bool, visible: &str) -> Result<Self> {
        let league = install()?;
        let visible = visible.trim();
        if !visible.is_empty() && fs::canonicalize(visible).as_ref().ok() != Some(&league) {
            return Err("Client maintenance blocked. The active installation differs from the folder shown.".into());
        }
        Ok(Self {
            clean,
            riot: riot_sibling(&league)?,
            league,
        })
    }

    pub fn target(&self) -> &Path {
        &self.league
    }

    pub fn riot(&self) -> Option<&Path> {
        self.riot.as_deref()
    }

    fn verify(&self, current: &Path, riot: Option<&Path>) -> Result<()> {
        if current != self.league || riot != self.riot() {
            return Err("Installation changed. Review the new target before continuing.".into());
        }
        Ok(())
    }
}

#[test]
fn maintenance_rejects_a_changed_target_before_process_or_file_operations() {
    let approved = Maintenance {
        clean: true,
        league: PathBuf::from("synthetic-A"),
        riot: None,
    };
    assert!(approved.verify(Path::new("synthetic-A"), None).is_ok());
    assert!(approved.verify(Path::new("synthetic-B"), None).is_err());
    assert!(
        approved
            .verify(Path::new("synthetic-A"), Some(Path::new("changed")))
            .is_err()
    );
}

pub fn cleanup(approved: Maintenance) -> Result<String> {
    let league = install()?;
    approved.verify(&league, riot_sibling(&league)?.as_deref())?;
    let closed = close_clients(&league, approved.riot())?;
    if !approved.clean {
        return Ok(format!("Closed {closed} client processes"));
    }
    for _ in 0..20 {
        let still_running = process_snapshot()?.iter().any(|(_, name)| {
            LEAGUE.contains(&name.as_str())
                || RIOT.contains(&name.as_str())
                || name == "league of legends.exe"
        });
        if !still_running {
            let mut removed = 0;
            let mut failed = 0;
            let mut targets = vec![(league, &["Logs", "debug.log", "Game\\Logs"][..])];
            if let Some(local) = std::env::var_os("LOCALAPPDATA")
                && let Ok(local) = fs::canonicalize(PathBuf::from(local))
            {
                let local = local.join("Riot Games");
                for (dir, paths) in [
                    ("League of Legends", &["Logs", "HttpCache"][..]),
                    ("Riot Client", &["Logs", "Crashes", "HttpCache"][..]),
                ] {
                    let path = local.join(dir);
                    if let Ok(meta) = fs::symlink_metadata(&path)
                        && meta.file_attributes() & 0x400 == 0
                        && let Ok(root) = fs::canonicalize(&path)
                        && root == path
                    {
                        targets.push((root, paths));
                    }
                }
            }
            for (root, paths) in targets {
                for path in paths {
                    match remove_target(&root, path) {
                        Ok(true) => removed += 1,
                        Ok(false) => {}
                        Err(_) => failed += 1,
                    }
                }
            }
            return Ok(format!(
                "Closed {closed} clients, removed {removed} log targets, {failed} skipped"
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("Client processes are still running; logs were kept".into())
}
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        handle: HANDLE,
        class: u32,
        buffer: *mut std::ffi::c_void,
        size: u32,
        used: *mut u32,
    ) -> i32;
}

#[repr(C)]
struct UnicodeString {
    len: u16,
    capacity: u16,
    buffer: *const u16,
}

fn command_line(pid: u32) -> Result<Vec<OsString>> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err("Cannot open the selected client process".into());
    }
    let process = Handle(process);
    let mut required = 0;
    // ProcessCommandLineInformation, queried on the selected League UX process only.
    unsafe {
        NtQueryInformationProcess(process.0, 60, std::ptr::null_mut(), 0, &mut required);
    }
    if required < std::mem::size_of::<UnicodeString>() as u32 || required > 128 * 1024 {
        return Err("League process arguments unavailable".into());
    }
    let mut buffer = vec![0u8; required as usize];
    if unsafe {
        NtQueryInformationProcess(
            process.0,
            60,
            buffer.as_mut_ptr().cast(),
            required,
            &mut required,
        )
    } < 0
    {
        return Err("Could not read League process arguments".into());
    }
    let header = unsafe { buffer.as_ptr().cast::<UnicodeString>().read_unaligned() };
    let begin = buffer.as_ptr() as usize;
    let text = header.buffer as usize;
    let bytes = header.len as usize;
    if !bytes.is_multiple_of(2)
        || !text.is_multiple_of(2)
        || text < begin
        || text
            .checked_add(bytes)
            .is_none_or(|end| end > begin + buffer.len())
    {
        return Err("Invalid League process arguments".into());
    }
    let mut utf16 = unsafe { std::slice::from_raw_parts(header.buffer, bytes / 2) }.to_vec();
    utf16.push(0);
    let mut argc = 0;
    let argv =
        unsafe { windows_sys::Win32::UI::Shell::CommandLineToArgvW(utf16.as_ptr(), &mut argc) };
    if argv.is_null() || argc <= 0 {
        return Err("Could not parse League process arguments".into());
    }
    let args = unsafe { std::slice::from_raw_parts(argv, argc as usize) }
        .iter()
        .map(|arg| {
            let mut len = 0;
            while unsafe { *arg.add(len) } != 0 {
                len += 1;
            }
            OsString::from_wide(unsafe { std::slice::from_raw_parts(*arg, len) })
        })
        .collect();
    unsafe {
        windows_sys::Win32::Foundation::LocalFree(argv.cast());
    }
    Ok(args)
}

pub fn league_clients() -> Result<Vec<u32>> {
    let mut candidates: Vec<_> = process_snapshot()?
        .into_iter()
        .filter(|(_, name)| name == "leagueclientux.exe")
        .map(|(pid, _)| pid)
        .collect();
    candidates.sort_unstable();
    Ok(candidates)
}

pub fn league_connection(pid: u32) -> Result<(u16, String)> {
    league_process_connection(pid, "--app-port=", "--remoting-auth-token=")
}

pub fn riot_connection(pid: u32) -> Result<(u16, String)> {
    league_process_connection(pid, "--riotclient-app-port=", "--riotclient-auth-token=")
}

fn league_process_connection(pid: u32, port_arg: &str, token_arg: &str) -> Result<(u16, String)> {
    let args = command_line(pid)?;
    let executable = args.first().ok_or("Missing League executable")?;
    if !Path::new(executable)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("LeagueClientUx.exe"))
    {
        return Err("The selected process is not LeagueClientUx".into());
    }
    let arg = |prefix| {
        args.iter()
            .filter_map(|arg| arg.to_str())
            .find_map(|arg| arg.strip_prefix(prefix))
    };
    let port = arg(port_arg)
        .and_then(|port| port.parse::<u16>().ok())
        .filter(|port| *port > 0)
        .ok_or("League process port unavailable")?;
    let token = arg(token_arg)
        .filter(|token| !token.is_empty())
        .ok_or("League process token unavailable")?;
    Ok((port, token.to_owned()))
}
fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn open_url(url: &reqwest::Url) -> Result<()> {
    if url.scheme() != "https" {
        return Err("Expected an HTTPS address".into());
    }
    use windows_sys::Win32::{UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL};
    let address = wide(std::ffi::OsStr::new(url.as_str()));
    let launched = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            address.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if launched as isize <= 32 {
        Err("Could not open the browser".into())
    } else {
        Ok(())
    }
}

pub fn rename_executable() -> Result<PathBuf> {
    use std::{collections::hash_map::RandomState, hash::BuildHasher};
    let exe = std::env::current_exe().map_err(|_| "Could not locate the running F1t executable")?;
    let dir = fs::canonicalize(exe.parent().ok_or("Could not locate the F1t directory")?)
        .map_err(|_| "Could not locate the F1t directory")?;
    let original = dir.join(
        exe.file_name()
            .ok_or("Could not locate the F1t executable")?,
    );
    let random = RandomState::new().hash_one(&original);
    let target = dir.join(format!("{:010x}.exe", random & 0xffffffffff));
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileW(
            wide(original.as_os_str()).as_ptr(),
            wide(target.as_os_str()).as_ptr(),
        )
    } == 0
    {
        return Err("Windows could not rename the F1t executable".into());
    }
    Ok(target)
}

pub fn spawn_without_elevation(exe: &Path, args: &str, directory: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::{
        Security::{
            DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ASSIGN_PRIMARY,
            TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation, TokenPrimary,
        },
        System::Threading::{
            CreateProcessWithTokenW, GetCurrentProcess, OpenProcessToken, PROCESS_INFORMATION,
            STARTUPINFOW,
        },
        UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId},
    };
    let mut own = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own) } == 0 {
        return Err("Could not read F1t's elevation state".into());
    }
    let own = Handle(own);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0;
    if unsafe {
        GetTokenInformation(
            own.0,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    } == 0
    {
        return Err("Could not read F1t's elevation state".into());
    }
    if elevation.TokenIsElevated == 0 {
        std::process::Command::new(exe)
            .current_dir(directory)
            .raw_arg(args)
            .spawn()
            .map_err(|_| "Could not launch the client")?;
        return Ok(());
    }

    let shell = unsafe { GetShellWindow() };
    let mut pid = 0;
    if shell.is_null() || unsafe { GetWindowThreadProcessId(shell, &mut pid) } == 0 || pid == 0 {
        return Err("Windows Explorer session unavailable".into());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err("Could not open Windows Explorer".into());
    }
    let process = Handle(process);
    let mut source = std::ptr::null_mut();
    if unsafe { OpenProcessToken(process.0, TOKEN_DUPLICATE | TOKEN_QUERY, &mut source) } == 0 {
        return Err("Could not read the desktop session token".into());
    }
    let source = Handle(source);
    let mut token = std::ptr::null_mut();
    if unsafe {
        DuplicateTokenEx(
            source.0,
            TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY,
            std::ptr::null(),
            SecurityImpersonation,
            TokenPrimary,
            &mut token,
        )
    } == 0
    {
        return Err("Could not prepare the desktop session token".into());
    }
    let token = Handle(token);
    let mut command = OsString::from("\"");
    command.push(exe.as_os_str());
    command.push("\" ");
    command.push(args);
    let mut command = wide(&command);
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    if unsafe {
        CreateProcessWithTokenW(
            token.0,
            0,
            wide(exe.as_os_str()).as_ptr(),
            command.as_mut_ptr(),
            0,
            std::ptr::null(),
            wide(directory.as_os_str()).as_ptr(),
            &startup,
            &mut info,
        )
    } == 0
    {
        return Err("Windows could not launch the client without elevation".into());
    }
    let _process = Handle(info.hProcess);
    let _thread = Handle(info.hThread);
    Ok(())
}
