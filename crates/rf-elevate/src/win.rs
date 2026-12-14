//! The part of the helper that talks to Windows: who the user is, whether this process has administrator rights, the scheduled task,
//! the pipe (both ends) and Windows' prompt. The rules it keeps are in the crate's comment.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, ERROR_BROKEN_PIPE, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
    GetDriveTypeW, GetVolumeInformationW, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    WriteFile,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PeekNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::IO::CancelIoEx;
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{BSTR, HSTRING, PWSTR, w};

use crate::{EXE_NAME, INSTALL_DIR_NAME, Request, exit, wire};

/// The string SID of the user this process runs as.
pub fn user_sid() -> Option<String> {
    // SAFETY: the token handle is this process's own and is closed before the block ends; Windows writes no more than the length it
    // was given, and the string it allocates for the SID is freed with LocalFree once copied.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        // (u64s, not bytes: TOKEN_USER holds pointers, and a reference to it must be aligned for them; plan item 6)
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as *mut _), len, &mut len);
        let _ = CloseHandle(token);
        ok.ok()?;
        // SAFETY: the buffer holds the TOKEN_USER Windows just wrote, and a u64 buffer is aligned for its pointers.
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut _)));
        out.filter(|x| crate::valid_sid(x))
    }
}

/// Whether this process has administrator rights (an elevated token).
pub fn is_elevated() -> bool {
    // SAFETY: the token is this process's own and is closed in the block; TokenElevation is written into a TOKEN_ELEVATION of the
    // size given.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut e = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TokenElevation, Some(&mut e as *mut _ as *mut _), size_of::<TOKEN_ELEVATION>() as u32, &mut len);
        let _ = CloseHandle(token);
        ok.is_ok() && e.TokenIsElevated != 0
    }
}

/// `C:\Program Files` (the native one), as the machine's own settings name it.
///
/// WHY NOT `%ProgramW6432%` / `%ProgramFiles%`: the copy is safe only because it lies where nobody but an administrator writes (see
/// lib.rs). The environment is the user's: any program of theirs can put a `ProgramW6432` of its own in `HKCU\Environment`, and an
/// elevated process is given the user's variables too. `install` would then copy the helper into a folder that program writes, and
/// register a task that runs it with the highest rights without asking again. `ProgramFilesDir` under HKLM is written by
/// administrators only, and this process reads the native view of it (x64 and ARM64 builds alike).
fn program_files() -> PathBuf {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let mut buf = [0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: Windows writes at most `len` bytes (the buffer's size) into `buf` and sets `len` to what it wrote; it is read below
    // no further than the buffer.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion"),
            w!("ProgramFilesDir"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    let n = (len as usize / 2).min(buf.len());
    let dir = String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string();
    if read.is_ok() && !dir.is_empty() { PathBuf::from(dir) } else { PathBuf::from(r"C:\Program Files") }
}

/// Where the task's copy of the helper lies.
pub fn installed_exe() -> PathBuf {
    program_files().join(INSTALL_DIR_NAME).join(EXE_NAME)
}

fn task_service() -> windows::core::Result<ITaskService> {
    // SAFETY: COM calls on the object made here; the empty VARIANTs mean this machine and the calling user.
    unsafe {
        // (an apartment set up already by the caller is fine: the task service works in either)
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        s.Connect(&VARIANT::default(), &VARIANT::default(), &VARIANT::default(), &VARIANT::default())?;
        Ok(s)
    }
}

fn root_folder() -> windows::core::Result<ITaskFolder> {
    // SAFETY: a COM call on the service just made; the BSTR lives until it returns.
    unsafe { task_service()?.GetFolder(&BSTR::from("\\")) }
}

/// Registers (or replaces) the user's task, running `exe serve`.
pub fn register_task(sid: &str, exe: &Path) -> windows::core::Result<()> {
    let xml = crate::task_xml(sid, &exe.to_string_lossy());
    let sddl = crate::task_sddl(sid);
    // SAFETY: COM calls with strings that live until they return.
    unsafe {
        root_folder()?.RegisterTask(
            &BSTR::from(crate::task_name(sid)),
            &BSTR::from(xml),
            TASK_CREATE_OR_UPDATE.0,
            &VARIANT::default(),
            &VARIANT::default(),
            TASK_LOGON_INTERACTIVE_TOKEN,
            &VARIANT::from(sddl.as_str()),
        )?;
    }
    Ok(())
}

/// Removes the user's task; one that is not there counts as removed.
pub fn delete_task(sid: &str) -> windows::core::Result<()> {
    // SAFETY: a COM call; the BSTR lives until it returns.
    match unsafe { root_folder()?.DeleteTask(&BSTR::from(crate::task_name(sid)), 0) } {
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        r => r,
    }
}

/// Whether the user's task is there (the user may read it: see `task_sddl`).
pub fn task_exists(sid: &str) -> bool {
    // SAFETY: as in `delete_task`.
    root_folder().and_then(|f| unsafe { f.GetTask(&BSTR::from(crate::task_name(sid))) }).is_ok()
}

/// Starts the user's task (no prompt: the task already has the rights).
pub fn run_task(sid: &str) -> windows::core::Result<()> {
    // SAFETY: COM calls on the task folder and the task it gives; the empty VARIANT is no argument.
    unsafe {
        let t = root_folder()?.GetTask(&BSTR::from(crate::task_name(sid)))?;
        t.Run(&VARIANT::default())?;
    }
    Ok(())
}

/// `install --user <sid>`, run through Windows' prompt: copy this program into Program Files, register the task.
pub fn install(sid: &str) -> u32 {
    if !is_elevated() {
        return exit::NOT_ELEVATED;
    }
    let target = installed_exe();
    let copied = (|| -> std::io::Result<()> {
        let src = std::env::current_exe()?;
        if same_file(&src, &target) {
            return Ok(());
        }
        std::fs::create_dir_all(target.parent().expect("a folder"))?;
        // A copy that is running (serving) can't be overwritten but can be renamed: the old one goes aside and is removed at the
        // next start of Windows.
        if target.exists() && std::fs::remove_file(&target).is_err() {
            let aside = target.with_extension(format!("old-{}", std::process::id()));
            std::fs::rename(&target, &aside)?;
            delete_at_reboot(&aside);
        }
        std::fs::copy(&src, &target)?;
        Ok(())
    })();
    if copied.is_err() {
        return exit::FAILED;
    }
    match register_task(sid, &target) {
        Ok(()) => exit::OK,
        Err(_) => exit::FAILED,
    }
}

/// `uninstall --user <sid>`, run through Windows' prompt: remove the task and the Program Files copy.
pub fn uninstall(sid: &str) -> u32 {
    if !is_elevated() {
        return exit::NOT_ELEVATED;
    }
    let task = delete_task(sid);
    let exe = installed_exe();
    // (another user of the machine may still use the copy: it stays while any task of the helper is left)
    let others = other_tasks_left();
    if !others && exe.exists() && std::fs::remove_file(&exe).is_err() {
        // serving right now: it exits by itself within a minute; gone at the next start of Windows at the latest
        delete_at_reboot(&exe);
    }
    if !others {
        let _ = std::fs::remove_dir(exe.parent().expect("a folder"));
    }
    if task.is_ok() { exit::OK } else { exit::FAILED }
}

/// Whether another user's helper task is still registered.
fn other_tasks_left() -> bool {
    let Ok(folder) = root_folder() else { return true };
    // SAFETY: (the four COM calls below) calls on the collection the folder gives; get_Item counts from 1 as the Task Scheduler
    // does, and an index past the end is an error, not a read past it.
    let Ok(tasks) = (unsafe { folder.GetTasks(0) }) else { return true };
    let n = unsafe { tasks.Count() }.unwrap_or(0);
    (1..=n).any(|i| {
        unsafe { tasks.get_Item(&VARIANT::from(i)) }
            .and_then(|t| unsafe { t.Name() })
            .is_ok_and(|name| name.to_string().starts_with("rusty-explorer helper "))
    })
}

fn delete_at_reboot(p: &Path) {
    // SAFETY: the path lives until the call returns; a delete at the next start only records it.
    let _ = unsafe { MoveFileExW(&HSTRING::from(p.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// The security descriptor of an SDDL string, freed with the guard.
struct Sd(PSECURITY_DESCRIPTOR);

impl Sd {
    fn new(sddl: &str) -> Option<Sd> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: Windows allocates the descriptor and `Sd` frees it with LocalFree, as the function asks.
        unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(sddl), SDDL_REVISION_1, &mut sd, None) }.ok()?;
        Some(Sd(sd))
    }
}

impl Drop for Sd {
    fn drop(&mut self) {
        // SAFETY: the descriptor that ConvertStringSecurityDescriptorToSecurityDescriptorW allocated, freed once, here.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

fn read_line(h: HANDLE) -> Option<String> {
    let mut out = Vec::new();
    let mut b = [0u8; 512];
    while out.len() < 4096 {
        let mut n = 0u32;
        // SAFETY: a synchronous read of at most `b.len()` bytes into `b`, on a pipe handle that is open for the whole call.
        unsafe { ReadFile(h, Some(&mut b), Some(&mut n), None) }.ok()?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&b[..n as usize]);
        if out.contains(&b'\n') {
            break;
        }
    }
    let end = out.iter().position(|&c| c == b'\n').unwrap_or(out.len());
    String::from_utf8(out[..end].to_vec()).ok()
}

fn write_line(h: HANDLE, s: &str) -> bool {
    let mut data = s.as_bytes().to_vec();
    data.push(b'\n');
    let mut n = 0u32;
    // SAFETY: a synchronous write of `data`, which lives until the call returns.
    unsafe { WriteFile(h, Some(&data), Some(&mut n), None) }.is_ok() && n as usize == data.len()
}

/// A pipe handle as `Read` and `Write` (the framed answers of [`wire`] go through it). `stop` makes a read fail at once: the other
/// thread that sets it also calls `CancelIoEx`, which ends a read that is waiting.
struct PipeIo {
    h: HANDLE,
    stop: Option<Arc<AtomicBool>>,
}

impl std::io::Read for PipeIo {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.stop.as_ref().is_some_and(|s| s.load(Ordering::Relaxed)) {
            // (not ErrorKind::Interrupted: read_exact would try again)
            return Err(std::io::Error::other("stopped"));
        }
        let mut n = 0u32;
        // SAFETY: a synchronous read into `buf` on the pipe this reader was made with, which stays open while the reader lives.
        match unsafe { ReadFile(self.h, Some(buf), Some(&mut n), None) } {
            Ok(()) => Ok(n as usize),
            // the other end closed: the end of the stream
            Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
            Err(e) => Err(e.into()),
        }
    }
}

impl std::io::Write for PipeIo {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut n = 0u32;
        // SAFETY: a synchronous write of `buf` on the same pipe.
        unsafe { WriteFile(self.h, Some(buf), Some(&mut n), None) }.map_err(std::io::Error::from)?;
        Ok(n as usize)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// How long the helper reads a file table at the longest (the same drive took 38 s for 4.3 million entries on a hard disk; a
/// damaged or very slow one must not keep the helper busy for ever).
const MFT_TIME_LIMIT: Duration = Duration::from_secs(15 * 60);

/// Whether `letter:` is a fixed local drive with NTFS on it (the only thing `mft` reads: a network or removable drive, another
/// file system is refused here, whatever the app asked).
fn is_fixed_ntfs(letter: char) -> bool {
    if !letter.is_ascii_uppercase() {
        return false;
    }
    let root = HSTRING::from(format!("{letter}:\\"));
    // DRIVE_FIXED
    // SAFETY: the root path lives until the call returns.
    if unsafe { GetDriveTypeW(&root) } != 3 {
        return false;
    }
    let mut fs = [0u16; 32];
    // SAFETY: Windows writes the file system's name into `fs`, no more than its length.
    unsafe { GetVolumeInformationW(&root, None, None, None, None, Some(&mut fs)) }.is_ok()
        && String::from_utf16_lossy(&fs[..fs.iter().position(|&c| c == 0).unwrap_or(0)]) == "NTFS"
}

/// Answers `mft <letter>`: reads the volume's file table and streams the names back ([`wire`]). Never writes anything to disk.
/// While it reads, a watcher notices that the app closed its end of the pipe (or that the time limit passed) and stops the read.
/// A panic inside the reader is caught: it ends this answer, not the helper.
fn serve_mft(pipe: HANDLE, letter: char) {
    let out = PipeIo { h: pipe, stop: None };
    if !is_fixed_ntfs(letter) {
        let _ = wire::write_error(out, wire::code::NOT_NTFS);
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let addr = pipe.0 as usize;
    let watcher = {
        let (cancel, done) = (cancel.clone(), done.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            while !done.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
                // a pipe whose client has gone fails a peek with a broken pipe
                // SAFETY: the pipe stays open until this thread has been joined (`serve_mft` joins it before it returns); the peek
                // reads nothing.
                let gone = unsafe { PeekNamedPipe(HANDLE(addr as *mut _), None, 0, None, None, None) }.is_err();
                if gone || started.elapsed() > MFT_TIME_LIMIT {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        })
    };
    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::mft::read_volume(&format!("{letter}:"), &cancel)));
    done.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    match read {
        Ok(Ok(table)) => {
            // (a write that fails: the app went away; nothing left to do)
            let _ = crate::send_table(&table, letter, out);
        }
        Ok(Err(_)) => {
            let code = if cancel.load(Ordering::Relaxed) { wire::code::CANCELLED } else { wire::code::READ_FAILED };
            let _ = wire::write_error(out, code);
        }
        Err(_) => {
            let _ = wire::write_error(out, wire::code::READ_FAILED);
        }
    }
}

/// How long the helper has been idle at `now`, when its last request was at `last` (both in ms since it started). `last` is written by
/// the serving thread and may be later than the `now` this thread read just before it: that is no time at all, not a subtraction
/// past zero, which a release build wraps to a huge idle time and the helper exited in the middle of a request (plan item 6).
fn idle_ms(now: u64, last: u64) -> u64 {
    now.saturating_sub(last)
}

/// `serve`: what the task runs. Listens on the user's pipe, answers one request per connection, exits after a minute without one.
/// The pipe is made as the first and only instance of its name: if another program holds the name already, the helper does not
/// serve (and the app, which checks the other end, does not believe that program either).
pub fn serve() -> u32 {
    let Some(sid) = user_sid() else { return exit::FAILED };
    let Some(sd) = Sd::new(&crate::pipe_sddl(&sid)) else { return exit::FAILED };
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0.0, bInheritHandle: false.into() };
    // SAFETY: the name and `sa` (with the descriptor it points to, kept by `sd`) live until the call returns.
    let pipe = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(crate::pipe_name(&sid)),
            FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0 | FILE_FLAG_FIRST_PIPE_INSTANCE.0),
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            Some(&sa),
        )
    };
    if pipe.is_invalid() {
        return exit::FAILED;
    }
    let last = Arc::new(AtomicU64::new(0));
    // set while a long request (a file table) is being answered: that is not idleness
    let busy = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    {
        let (last, busy) = (last.clone(), busy.clone());
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let idle = idle_ms(started.elapsed().as_millis() as u64, last.load(Ordering::Relaxed));
                if idle > crate::IDLE_EXIT_MS && !busy.load(Ordering::Relaxed) {
                    std::process::exit(exit::OK as i32);
                }
            }
        });
    }
    let elevated = is_elevated();
    loop {
        // (a client that connected between the create and this call is already there: ERROR_PIPE_CONNECTED)
        // SAFETY: the pipe made above, open for the life of the process.
        if let Err(e) = unsafe { ConnectNamedPipe(pipe, None) }
            && e.code() != windows::Win32::Foundation::ERROR_PIPE_CONNECTED.to_hresult()
        {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        last.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
        match read_line(pipe).as_deref().and_then(Request::parse) {
            Some(Request::Version) => {
                write_line(pipe, &crate::version_answer(elevated));
            }
            Some(Request::Mft(letter)) => {
                busy.store(true, Ordering::Relaxed);
                serve_mft(pipe, letter);
                busy.store(false, Ordering::Relaxed);
            }
            None => {
                write_line(pipe, "refused");
            }
        }
        // SAFETY: the same pipe.
        let _ = unsafe { DisconnectNamedPipe(pipe) };
        last.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
}

/// Why a request to the helper did not get an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallError {
    /// The switch was never turned on for this user (no task).
    NoTask,
    /// The helper did not come up in time.
    NotReached,
    /// Something else holds the pipe: not the Program Files copy. Its answer is not believed.
    WrongServer,
    /// The helper answered nothing readable.
    NoAnswer,
}

/// The image path of the process at the other end of a pipe.
fn server_image(pipe: HANDLE) -> Option<PathBuf> {
    // SAFETY: the process handle is opened and closed here; Windows writes at most `len` characters into `buf` and sets `len` to
    // what it wrote.
    unsafe {
        let mut pid = 0u32;
        GetNamedPipeServerProcessId(pipe, &mut pid).ok()?;
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// A connection to the helper whose other end is the Program Files copy; closed when dropped.
struct Conn(HANDLE);

impl Drop for Conn {
    fn drop(&mut self) {
        // SAFETY: the handle CreateFileW gave, closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Connects to the helper, starting the task when the helper is not running, and checks who is at the other end.
fn connect() -> Result<Conn, CallError> {
    let sid = user_sid().ok_or(CallError::NoTask)?;
    let name = HSTRING::from(crate::pipe_name(&sid));
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut started = false;
    let pipe = loop {
        // SAFETY: the name lives until the call returns; the handle it gives is owned by `Conn`, which closes it.
        let h = unsafe {
            CreateFileW(
                &name,
                (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                // (the server may only identify us, never act as us)
                FILE_FLAGS_AND_ATTRIBUTES(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0),
                None,
            )
        };
        match h {
            Ok(h) => break Conn(h),
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {
                // SAFETY: the name lives until the call returns.
                let _ = unsafe { WaitNamedPipeW(&name, 2000) };
            }
            Err(_) => {
                if !started {
                    if !task_exists(&sid) {
                        return Err(CallError::NoTask);
                    }
                    run_task(&sid).map_err(|_| CallError::NotReached)?;
                    started = true;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        if Instant::now() > deadline {
            return Err(CallError::NotReached);
        }
    };
    if server_image(pipe.0).is_some_and(|img| same_file(&img, &installed_exe())) { Ok(pipe) } else { Err(CallError::WrongServer) }
}

/// Sends one request to the helper and returns its answer line, starting the task when the helper is not running. For the
/// requests that answer one line (not `mft`: see [`call_mft`]).
pub fn call(req: &Request) -> Result<String, CallError> {
    let pipe = connect()?;
    let answer = if write_line(pipe.0, &req.line()) { read_line(pipe.0) } else { None };
    answer.filter(|a| !a.is_empty()).ok_or(CallError::NoAnswer)
}

/// Why asking the helper for a file table gave nothing (the app then walks the folders instead).
#[derive(Debug)]
pub enum MftError {
    /// The helper could not be reached or is not the Program Files copy.
    Call(CallError),
    /// What came back was not a good stream. [`wire::WireError::BadMagic`] means an old helper that does not know the request.
    Wire(wire::WireError),
    /// The caller cancelled.
    Cancelled,
    /// [`MFT_CLIENT_TIME_LIMIT`] passed.
    TimedOut,
}

/// How long the app waits for a whole file table (the helper's own limit is shorter: this one is for a helper that hangs).
pub const MFT_CLIENT_TIME_LIMIT: Duration = Duration::from_secs(20 * 60);

/// Asks the helper for the file table of `letter:` and hands every name to `on_link` as it arrives; `progress` gets the number of
/// links so far. Blocks (never on the interface's thread). `cancel` set: the read stops and the pipe is closed, which stops the helper
/// too. The caller drops what `on_link` collected when this is `Err`.
pub fn call_mft(
    letter: char,
    cancel: &AtomicBool,
    on_link: impl FnMut(&wire::WireLink<'_>),
    progress: impl FnMut(u64),
) -> Result<u64, MftError> {
    let pipe = connect().map_err(MftError::Call)?;
    if !write_line(pipe.0, &Request::Mft(letter).line()) {
        return Err(MftError::Call(CallError::NoAnswer));
    }
    let stop = Arc::new(AtomicBool::new(false));
    let timed_out = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    let addr = pipe.0.0 as usize;
    let result = std::thread::scope(|sc| {
        // a read that waits cannot see the flag: this one ends it
        sc.spawn(|| {
            let deadline = Instant::now() + MFT_CLIENT_TIME_LIMIT;
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) || Instant::now() > deadline {
                    timed_out.store(!cancel.load(Ordering::Relaxed), Ordering::Relaxed);
                    stop.store(true, Ordering::Relaxed);
                    // SAFETY: the pipe stays open until the scope ends, after this thread has been joined (std::thread::scope).
                    let _ = unsafe { CancelIoEx(HANDLE(addr as *mut _), None) };
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let mut io = PipeIo { h: pipe.0, stop: Some(stop.clone()) };
        let r = wire::read_stream(&mut io, on_link, progress);
        done.store(true, Ordering::Relaxed);
        r
    });
    match result {
        Ok((_, n)) => Ok(n),
        Err(_) if cancel.load(Ordering::Relaxed) => Err(MftError::Cancelled),
        Err(_) if timed_out.load(Ordering::Relaxed) => Err(MftError::TimedOut),
        Err(e) => Err(MftError::Wire(e)),
    }
}

/// What came of asking Windows for administrator rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptResult {
    /// The helper ran with the rights and returned this exit code ([`crate::exit`]).
    Ran(u32),
    /// The user said no in Windows' prompt.
    Declined,
    /// The helper could not be started (missing beside the app?).
    NotStarted,
}

/// Runs the helper that lies beside the app with `args` through Windows' prompt (UAC) and waits for it. Blocks: never on the
/// interface's thread.
pub fn run_elevated(helper: &Path, args: &str) -> PromptResult {
    let file = HSTRING::from(helper.as_os_str());
    let params = HSTRING::from(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: windows::core::PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: `info` and the strings it points to (`file`, `params`, the verb) live until the call returns.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        return if e.code() == ERROR_CANCELLED.to_hresult() { PromptResult::Declined } else { PromptResult::NotStarted };
    }
    if info.hProcess.is_invalid() {
        return PromptResult::NotStarted;
    }
    let mut code = exit::FAILED;
    // SAFETY: the process handle ShellExecuteExW gave (SEE_MASK_NOCLOSEPROCESS), waited on and closed once, here.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
    }
    PromptResult::Ran(code)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_request_stamped_after_the_clock_was_read_is_not_idleness() {
        assert_eq!(super::idle_ms(5_000, 5_001), 0);
        assert!(super::idle_ms(5_000, 5_001) <= crate::IDLE_EXIT_MS);
        assert_eq!(super::idle_ms(65_000, 5_000), 60_000);
    }

    #[test]
    fn the_user_of_this_process_is_read() {
        let sid = super::user_sid().expect("the token's user");
        assert!(sid.starts_with("S-1-") && crate::valid_sid(&sid), "{sid}");
    }

    /// A `ProgramW6432` / `ProgramFiles` of the user's own must not move where the helper is copied (see `program_files`).
    #[test]
    fn program_files_is_not_taken_from_the_environment() {
        let real = super::program_files();
        assert!(real.is_absolute(), "{}", real.display());
        let planted = std::env::temp_dir().join("rf-elevate-planted");
        // SAFETY: set_var is a danger only while another thread reads the environment; no other test of this crate reads
        // these variables
        unsafe {
            std::env::set_var("ProgramW6432", &planted);
            std::env::set_var("ProgramFiles", &planted);
        }
        assert_eq!(super::program_files(), real);
        assert!(!super::installed_exe().starts_with(&planted));
    }
}
