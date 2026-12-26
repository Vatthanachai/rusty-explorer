//! The desktop's thumbnailer programs (`/usr/share/thumbnailers`: one line each that says which program makes a picture of which
//! types), for the types our decoders do not know: PDF, fonts, HEIF, a video where the desktop has such a program.
//!
//! WHY the walls around them: opening a folder is enough to start one, on a file that may just have been downloaded, and these
//! programs are big readers of difficult formats. GNOME runs them in `bwrap`, which Ubuntu 24.04 refuses to a program it does not
//! know (its AppArmor rule for user namespaces). So the kernel's own Landlock is asked, which needs no rights: the program reads the
//! system's files and the one file, and writes only to a folder of its own that is deleted afterwards. Landlock does not cover
//! sockets, and one to the session's bus would lead out of it, so a seccomp filter refuses those. Where the kernel cannot do both,
//! no program is started and the file keeps its symbol. The programs that show a PDF (`look::pdf`) run behind the same walls.

use std::collections::HashMap;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// A program that takes longer is ended.
const PATIENCE: Duration = Duration::from_secs(10);
const MAX_MEMORY: u64 = 4 << 30;
const MAX_WRITTEN: u64 = 64 << 20;
/// The list of types is some tens of kilobytes, a thumbnailer's file less than one.
const MAX_LIST: u64 = 4 << 20;
const MAX_ENTRY: u64 = 256 << 10;
/// What a program may read (and run) beside the file: the system, never the user's folders.
const SYSTEM: [&str; 12] = [
    "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/nix/store", "/gnu/store", "/var/cache/fontconfig", "/var/lib/ghostscript",
    "/sys/devices/system/cpu",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Thumbnailer {
    program: PathBuf,
    /// Its arguments, with `%i`, `%u`, `%o` and `%s` still in them.
    args: Vec<String>,
}

/// What the desktop has, read once: a program installed later is found after a restart.
#[derive(Default)]
struct Known {
    /// Types by extension (lower case), those of the highest weight only.
    types: HashMap<String, Vec<String>>,
    programs: HashMap<String, Thumbnailer>,
}

impl Known {
    fn read(dirs: &[PathBuf]) -> Known {
        let mut types = HashMap::new();
        let mut programs = HashMap::new();
        for d in dirs {
            if let Some(text) = read_text(&d.join("mime/globs2"), MAX_LIST) {
                read_globs(&text, &mut types);
            }
            let Ok(entries) = std::fs::read_dir(d.join("thumbnailers")) else { continue };
            let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "thumbnailer")).take(1000).collect();
            files.sort();
            for f in files {
                let Some((t, mimes)) = read_text(&f, MAX_ENTRY).and_then(|text| read_entry(&text)) else { continue };
                for m in mimes {
                    programs.entry(m).or_insert_with(|| t.clone());
                }
            }
        }
        Known { types: types.into_iter().map(|(ext, (_, list))| (ext, list)).collect(), programs }
    }

    fn for_file(&self, path: &Path) -> Option<&Thumbnailer> {
        self.for_ext(path.extension()?.to_str()?)
    }

    fn for_ext(&self, ext: &str) -> Option<&Thumbnailer> {
        let types = self.types.get(&ext.to_ascii_lowercase())?;
        // (`.ts` is a film or a text: a folder of source code must not start a program for each of its files)
        if types.iter().any(|t| t.starts_with("text/")) {
            return None;
        }
        types.iter().find_map(|t| self.programs.get(t))
    }
}

fn read_text(path: &Path, most: u64) -> Option<String> {
    let f = std::fs::File::open(path).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    f.take(most).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The `weight:type:*.ext` lines of shared-mime-info's `globs2`.
fn read_globs(text: &str, into: &mut HashMap<String, (u32, Vec<String>)>) {
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let mut parts = line.split(':');
        let (Some(weight), Some(mime), Some(glob)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let (Ok(weight), Some(ext)) = (weight.parse::<u32>(), glob.strip_prefix("*.")) else { continue };
        if ext.is_empty() || ext.contains(['*', '?', '[', '.']) {
            continue;
        }
        let (best, types) = into.entry(ext.to_ascii_lowercase()).or_default();
        if weight > *best {
            *best = weight;
            types.clear();
        }
        if weight == *best && !types.iter().any(|t| t == mime) {
            types.push(mime.to_string());
        }
    }
}

/// A `.thumbnailer` file's program and types; `None` when the program is not there or the line gives it no place to write to.
fn read_entry(text: &str) -> Option<(Thumbnailer, Vec<String>)> {
    let (mut exec, mut try_exec, mut mimes) = ("", "", "");
    let mut ours = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            ours = line == "[Thumbnailer Entry]";
        } else if ours && let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "Exec" => exec = v.trim(),
                "TryExec" => try_exec = v.trim(),
                "MimeType" => mimes = v.trim(),
                _ => {}
            }
        }
    }
    let found = |name: &str| crate::shell::find_program(std::ffi::OsStr::new(name));
    if !try_exec.is_empty() {
        found(try_exec)?;
    }
    let mut words = split_words(exec)?.into_iter();
    let program = found(&words.next()?)?;
    let args: Vec<String> = words.collect();
    if !args.iter().any(|a| a.contains("%o")) {
        return None;
    }
    Some((Thumbnailer { program, args }, mimes.split(';').filter(|m| !m.is_empty()).map(str::to_string).collect()))
}

/// A command line's words, with a shell's quotes; `None` when a quote is left open.
fn split_words(line: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => out.extend(word.take()),
            '\'' => {
                let w = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => w.push(c),
                    }
                }
            }
            '"' => {
                let w = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => w.push(chars.next()?),
                        c => w.push(c),
                    }
                }
            }
            '\\' => word.get_or_insert_default().push(chars.next()?),
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    Some(out)
}

/// An argument with its `%` fields filled in. In bytes: a file's name need not be text.
fn fill(arg: &str, path: &Path, uri: &str, out: &Path, size: u32) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    let mut bytes = Vec::new();
    let mut rest = arg.bytes();
    while let Some(b) = rest.next() {
        if b != b'%' {
            bytes.push(b);
            continue;
        }
        match rest.next() {
            Some(b'i') => bytes.extend(path.as_os_str().as_bytes()),
            Some(b'u') => bytes.extend(uri.as_bytes()),
            Some(b'o') => bytes.extend(out.as_os_str().as_bytes()),
            Some(b's') => bytes.extend(size.to_string().bytes()),
            Some(b'%') => bytes.push(b'%'),
            _ => {}
        }
    }
    std::ffi::OsString::from_vec(bytes)
}

/// Read by the first caller: a few small files of the system.
fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| Known::read(&crate::apps::data_dirs()))
}

/// Whether the desktop has a program that makes thumbnails of files with this extension (no dot).
pub fn has(ext: &str) -> bool {
    known().for_ext(ext).is_some()
}

/// The PNG the desktop's program for this type makes of the file; `None` when there is no such program, it failed, or it cannot be
/// confined here. Blocks for as long as the program takes, `PATIENCE` at most.
pub fn make(path: &Path, size: u32) -> Option<Vec<u8>> {
    let t = known().for_file(path)?;
    match run(t, path, size.clamp(64, 1024)) {
        Ok(png) => Some(png),
        Err(e) => {
            log::debug!("thumbnails: {}: {e}", t.program.display());
            None
        }
    }
}

/// The program's own folder, gone with everything in it when this is dropped.
struct OwnDir(PathBuf);

impl OwnDir {
    fn new() -> anyhow::Result<OwnDir> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The name is one that the AppArmor profile of Ubuntu's and Debian's evince-thumbnailer lets it write to: it refuses any other.
        // (0700, and an error if the name is taken: nobody else can have prepared it)
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        let dir = PathBuf::from(format!("/tmp/evince-thumbnailer-rusty-{}-{}-{now:x}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(OwnDir(dir))
    }
}

impl Drop for OwnDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(t: &Thumbnailer, path: &Path, size: u32) -> anyhow::Result<Vec<u8>> {
    let uri = crate::thumb_os::file_uri(path).ok_or_else(|| anyhow::anyhow!("not a full path"))?;
    let dir = OwnDir::new()?;
    let out = dir.0.join("out.png");
    let mut c = bare(&t.program, &dir.0);
    c.args(t.args.iter().map(|a| fill(a, path, &uri, &out, size)));
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    confined(&t.program, path, Some(&dir.0), || {
        let s = wait_for(&mut start(c, PATIENCE)?, PATIENCE)?;
        anyhow::ensure!(s.success(), "{s}");
        Ok(())
    })?;
    // (what it wrote is as little to be trusted as the file: a link or a pipe is no picture)
    let m = std::fs::symlink_metadata(&out)?;
    anyhow::ensure!(m.is_file() && m.len() <= crate::thumb_os::MAX_CACHED, "wrote no picture");
    let mut png = Vec::new();
    std::fs::File::open(&out)?.take(crate::thumb_os::MAX_CACHED).read_to_end(&mut png)?;
    Ok(png)
}

/// What a program answered on its output.
pub(crate) struct Said {
    pub ok: bool,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

/// Runs `program` behind the same walls to read `file`, and takes what it writes to its output, `most` bytes at most (one that
/// writes more is stopped by it). An error when it cannot be confined, does not start or takes longer than `patience`.
pub(crate) fn ask(program: &Path, args: &[std::ffi::OsString], file: &Path, most: u64, patience: Duration) -> anyhow::Result<Said> {
    // (it needs no folder to write to: none is made, which would stay behind when our process is ended meanwhile)
    let mut c = bare(program, Path::new("/"));
    // (what it says is read by us, so in English)
    c.args(args).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    confined(program, file, None, || {
        let mut child = start(c, patience)?;
        let read = |from: Option<Box<dyn Read + Send>>, most: u64| {
            let mut bytes = Vec::new();
            from.map_or(Ok(0), |f| f.take(most).read_to_end(&mut bytes)).map(|_| bytes)
        };
        let (out, err) = (child.stdout.take().map(|o| Box::new(o) as _), child.stderr.take().map(|e| Box::new(e) as _));
        std::thread::scope(|s| {
            let (out, err) = (s.spawn(move || read(out, most)), s.spawn(move || read(err, 64 << 10)));
            let status = wait_for(&mut child, patience);
            let done = |t: std::thread::ScopedJoinHandle<'_, std::io::Result<Vec<u8>>>| t.join().unwrap_or_else(|_| Err(std::io::Error::other("panicked")));
            let (out, err) = (done(out), done(err));
            Ok(Said { ok: status?.success(), out: out?, err: err? })
        })
    })
}

/// Whether the kernel here can confine a program.
pub(crate) fn can_confine() -> bool {
    let any = Path::new("/dev/null");
    confined(any, any, None, || Ok(())).inspect_err(|e| log::info!("programs that read files can't be confined: {e}")).is_ok()
}

/// `program` with nothing of our environment that names the session, its bus or a library to load.
fn bare(program: &Path, dir: &Path) -> Command {
    let mut c = Command::new(program);
    c.env_clear().current_dir(dir);
    for keep in ["PATH", "LANG", "LC_ALL", "LC_CTYPE", "XDG_DATA_DIRS"] {
        if let Some(v) = std::env::var_os(keep) {
            c.env(keep, v);
        }
    }
    for own in ["HOME", "TMPDIR", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"] {
        c.env(own, dir);
    }
    c.env("GIO_USE_VFS", "local").env("GSETTINGS_BACKEND", "memory");
    c
}

/// Does `work` behind the walls: what it starts reads `file` and the system and writes to `dir` only, if anywhere.
fn confined<T: Send>(program: &Path, file: &Path, dir: Option<&Path>, work: impl FnOnce() -> anyhow::Result<T> + Send) -> anyhow::Result<T> {
    // Both walls hold for the thread that asks for them and for what it starts, so a thread of its own does: nothing has to run
    // between fork and exec, and our other threads keep their rights.
    std::thread::scope(|s| {
        let work = std::thread::Builder::new().name("rf-thumbnailer".into()).spawn_scoped(s, || {
            confine(program, file, dir)?;
            work()
        })?;
        work.join().unwrap_or_else(|_| Err(anyhow::anyhow!("panicked")))
    })
}

fn start(mut c: Command, patience: Duration) -> anyhow::Result<Child> {
    use rustix::process::{Pid, Resource, Rlimit, prlimit};
    use std::os::unix::process::CommandExt;
    let child = c.process_group(0).spawn()?;
    let pid = Pid::from_child(&child);
    let secs = patience.as_secs().max(1);
    for (what, most) in [(Resource::As, MAX_MEMORY), (Resource::Cpu, secs), (Resource::Fsize, MAX_WRITTEN), (Resource::Core, 0)] {
        let _ = prlimit(Some(pid), what, Rlimit { current: Some(most), maximum: Some(most) });
    }
    Ok(child)
}

/// The end of a program [`start`]ed; it is ended when it takes longer than `patience`.
fn wait_for(child: &mut Child, patience: Duration) -> anyhow::Result<ExitStatus> {
    use rustix::process::{Pid, Signal, kill_process_group};
    let until = Instant::now() + patience;
    loop {
        match child.try_wait()? {
            Some(s) => return Ok(s),
            None if Instant::now() >= until => break,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    let _ = child.wait();
    anyhow::bail!("took too long")
}

/// Takes from the calling thread, for good, every right a thumbnailer has no use for. An error means it is not (fully) confined and
/// must start nothing.
fn confine(program: &Path, file: &Path, own: Option<&Path>) -> anyhow::Result<()> {
    use landlock::{ABI, Access, AccessFs, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope};
    // (the third version, Linux 6.2: before it a file could still be cut to nothing)
    let abi = ABI::V3;
    let read = AccessFs::from_read(abi);
    let mut rules = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(abi))?
        // (signals to other programs: only newer kernels know that one)
        .set_compatibility(CompatLevel::BestEffort)
        .scope(Scope::from_all(ABI::V6))?
        .create()?
        .set_compatibility(CompatLevel::HardRequirement);
    for dir in SYSTEM {
        if let Ok(fd) = PathFd::new(dir) {
            rules = rules.add_rule(PathBeneath::new(fd, read))?;
        }
    }
    for device in ["/dev/null", "/dev/zero", "/dev/urandom", "/dev/random"] {
        if let Ok(fd) = PathFd::new(device) {
            rules = rules.add_rule(PathBeneath::new(fd, AccessFs::ReadFile | AccessFs::WriteFile))?;
        }
    }
    // (a program the user installed is outside the system's folders)
    if let Some(own) = own {
        rules = rules.add_rule(PathBeneath::new(PathFd::new(own)?, AccessFs::from_all(abi) & !AccessFs::Execute))?;
    }
    let status = rules
        .add_rule(PathBeneath::new(PathFd::new(program)?, AccessFs::ReadFile | AccessFs::Execute))?
        .add_rule(PathBeneath::new(PathFd::new(file)?, AccessFs::ReadFile))?
        .restrict_self()?;
    anyhow::ensure!(status.ruleset != RulesetStatus::NotEnforced && status.no_new_privs, "no Landlock here");
    refuse_sockets()
}

/// The processor as the kernel names it to a filter, and its numbers of `socket` and `connect`.
#[cfg(target_arch = "x86_64")]
const CALLS: Option<(u32, [u32; 2])> = Some((0xC000_003E, [41, 42]));
#[cfg(target_arch = "aarch64")]
const CALLS: Option<(u32, [u32; 2])> = Some((0xC000_00B7, [198, 203]));
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const CALLS: Option<(u32, [u32; 2])> = None;

/// No new socket for the calling thread and what it starts. Needs "no new privileges", which Landlock has set.
fn refuse_sockets() -> anyhow::Result<()> {
    /// `struct sock_filter` and `struct sock_fprog` of `linux/filter.h`.
    #[repr(C)]
    struct Step {
        code: u16,
        yes: u8,
        no: u8,
        k: u32,
    }
    #[repr(C)]
    struct Program {
        len: u16,
        steps: *const Step,
    }
    unsafe extern "C" {
        fn prctl(option: std::ffi::c_int, ...) -> std::ffi::c_int;
    }
    const PR_SET_SECCOMP: std::ffi::c_int = 22;
    const SECCOMP_MODE_FILTER: std::ffi::c_ulong = 2;
    // load a word of the call's data, compare with `k`, end
    const LOAD: u16 = 0x20;
    const EQUAL: u16 = 0x15;
    const AT_LEAST: u16 = 0x35;
    const END: u16 = 0x06;
    const ALLOW: u32 = 0x7fff_0000;
    const REFUSE: u32 = 0x0005_0000 | 13; // EACCES
    // (io_uring opens sockets without either call)
    const IO_URING_SETUP: u32 = 425;
    // (x86-64's second set of numbers for the same calls)
    const X32: u32 = 0x4000_0000;
    let Some((arch, [socket, connect])) = CALLS else { anyhow::bail!("no filter for this processor") };
    let step = |code, yes, no, k| Step { code, yes, no, k };
    let steps = [
        step(LOAD, 0, 0, 4),
        // another processor's calls (32-bit ones) have other numbers: none of them
        step(EQUAL, 0, 5, arch),
        step(LOAD, 0, 0, 0),
        step(AT_LEAST, 3, 0, X32),
        step(EQUAL, 2, 0, socket),
        step(EQUAL, 1, 0, connect),
        step(EQUAL, 0, 1, IO_URING_SETUP),
        step(END, 0, 0, REFUSE),
        step(END, 0, 0, ALLOW),
    ];
    let program = Program { len: steps.len() as u16, steps: steps.as_ptr() };
    // SAFETY: `program` and its steps have the kernel's layout and live through the call, which copies them.
    let r = unsafe { prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &program as *const Program) };
    anyhow::ensure!(r == 0, "seccomp: {}", std::io::Error::last_os_error());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-thumbnailers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// `script` run as a thumbnailer of `file`; `None` (said aloud) where the kernel cannot confine it.
    fn run_script(script: &str, file: &Path) -> Option<anyhow::Result<Vec<u8>>> {
        let (f, own) = (file.to_path_buf(), file.parent().unwrap().to_path_buf());
        if let Err(e) = std::thread::spawn(move || confine(Path::new("/bin/sh"), &f, Some(&own))).join().unwrap() {
            println!("NOT RUN: {e}");
            return None;
        }
        let args = ["-c", script, "x", "%i", "%o", "%s", "%u"].map(str::to_string).to_vec();
        Some(run(&Thumbnailer { program: "/bin/sh".into(), args }, file, 96))
    }

    #[test]
    fn a_program_reads_its_file_and_writes_its_picture() {
        let dir = temp("ok");
        let file = dir.join("a b ไทย.pdf");
        std::fs::write(&file, b"the file").unwrap();
        if let Some(r) = run_script(r#"cat "$1" > "$2"; echo " $3 $4" >> "$2""#, &file) {
            let said = String::from_utf8(r.unwrap()).unwrap();
            assert_eq!(said, format!("the file 96 {}\n", crate::thumb_os::file_uri(&file).unwrap()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_reaches_nothing_else() {
        let dir = temp("walls");
        let (file, secret) = (dir.join("a.pdf"), dir.join("secret"));
        std::fs::write(&file, b"the file").unwrap();
        std::fs::write(&secret, b"secret").unwrap();
        let (d, s) = (dir.display(), secret.display());
        // each line that gets through leaves its name in the picture
        let script = format!(
            r#"exec 2>/dev/null; echo start > "$2"
            cat {s} >/dev/null && echo read >> "$2"
            ls {d} >/dev/null && echo list >> "$2"
            (echo x > {s}) && echo write >> "$2"
            (echo x > "$1") && echo file >> "$2"
            truncate -s 0 {s} && echo cut >> "$2"
            rm -f {s} && echo delete >> "$2"
            touch {d}/new && echo create >> "$2"
            cp /bin/true ./t && ./t && echo run >> "$2"
            true"#
        );
        if let Some(r) = run_script(&script, &file) {
            assert_eq!(String::from_utf8(r.unwrap()).unwrap(), "start\n");
        }
        assert_eq!(std::fs::read(&secret).unwrap(), b"secret");
        assert_eq!(std::fs::read(&file).unwrap(), b"the file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Neither the thread nor what it starts gets a socket, and the other threads still do.
    #[test]
    fn a_program_gets_no_socket() {
        use std::os::unix::net::{UnixDatagram, UnixStream};
        let dir = temp("sockets");
        let file = dir.join("a.pdf");
        std::fs::write(&file, b"x").unwrap();
        let (f, own) = (file.clone(), dir.clone());
        let inside = std::thread::spawn(move || {
            confine(Path::new("/bin/sh"), &f, Some(&own))?;
            // (a pair joined to each other leads nowhere: programs use it inside themselves)
            UnixStream::pair()?;
            let asks = "import socket\ntry: socket.socket(socket.AF_UNIX)\nexcept PermissionError: raise SystemExit(7)";
            let child = Command::new("/usr/bin/python3").args(["-I", "-c", asks]).stderr(Stdio::null()).status().ok().and_then(|s| s.code());
            anyhow::Ok((UnixDatagram::unbound().is_err(), std::net::TcpStream::connect("127.0.0.1:9").unwrap_err().kind(), child))
        });
        match inside.join().unwrap() {
            Ok((refused, tcp, child)) => {
                assert!(refused);
                assert_eq!(tcp, std::io::ErrorKind::PermissionDenied);
                assert!(matches!(child, Some(7) | None), "{child:?}");
            }
            Err(e) => println!("NOT RUN: {e}"),
        }
        assert!(UnixDatagram::unbound().is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_program_says_is_taken_up_to_a_limit() {
        let dir = temp("said");
        let file = dir.join("a.pdf");
        std::fs::write(&file, b"the file").unwrap();
        if !can_confine() {
            println!("NOT RUN");
            return;
        }
        let ask = |script: &str, patience| ask(Path::new("/bin/sh"), &["-c", script, "x", file.to_str().unwrap()].map(Into::into), &file, 1000, patience);
        let long = Duration::from_secs(10);
        let said = ask(r#"cat "$1"; echo no >&2; exit 3"#, long).unwrap();
        assert_eq!((said.ok, &said.out[..], &said.err[..]), (false, &b"the file"[..], &b"no\n"[..]));
        let endless = ask("while :; do echo 12345678; done", long).unwrap();
        assert_eq!((endless.ok, endless.out.len()), (false, 1000));
        assert!(ask("sleep 30", Duration::from_millis(100)).is_err());
        let wrote = ask(r#"for f in "$1" /tmp/rf-wrote ./rf-wrote; do (echo x >> "$f") 2>/dev/null && echo "$f"; done; true"#, long).unwrap();
        assert_eq!((wrote.ok, &wrote.out[..]), (true, &b""[..]), "it writes nowhere");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_no_picture_file_is_an_error() {
        let dir = temp("bad");
        let file = dir.join("a.pdf");
        std::fs::write(&file, b"x").unwrap();
        for script in ["true", "echo x > \"$2\"; exit 3", "ln -s \"$1\" \"$2\"", "mkfifo \"$2\""] {
            if let Some(r) = run_script(script, &file) {
                assert!(r.is_err(), "{script}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn types_and_programs_are_read_from_the_desktops_files() {
        let dir = temp("known");
        for d in ["mime", "thumbnailers"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let globs = "# a comment\n50:application/pdf:*.pdf\n40:text/x-other:*.pdf\n50:text/vnd.trolltech.linguist:*.ts\n50:video/mp2t:*.ts\n50:image/vnd.djvu+multipage:*.djvu\n\
            50:image/vnd.djvu:*.djvu\n50:x:*.tar.gz\n50:x:README*\nbroken\n::\n9999999999:x:*.big\n50:y:*.\n50:font/ttf:*.TTF:cs\n";
        std::fs::write(dir.join("mime/globs2"), globs).unwrap();
        let entry = |exec: &str, mimes: &str| format!("[Other]\nExec=no\n[Thumbnailer Entry]\nTryExec=/bin/sh\nExec={exec}\nMimeType={mimes}\n");
        let put = |name: &str, text: String| std::fs::write(dir.join("thumbnailers").join(name), text).unwrap();
        put("a.thumbnailer", entry("/bin/sh -s %s %u %o", "application/pdf;video/mp2t;image/vnd.djvu;"));
        put("b.thumbnailer", entry("/bin/sh second %o", "application/pdf;font/ttf"));
        put("c.thumbnailer", entry("/no/such/program %o", "x"));
        put("d.thumbnailer", entry("/bin/sh writes-nowhere", "x"));
        put("e.txt", entry("/bin/sh %o", "x"));
        let known = Known::read(&[dir.join("none"), dir.clone()]);
        let args = |name: &str| known.for_file(Path::new(name)).map(|t| t.args.join(" "));
        assert_eq!(args("/a/b.PDF").as_deref(), Some("-s %s %u %o"), "the first file that names the type");
        assert_eq!(args("/a/b.djvu").as_deref(), Some("-s %s %u %o"), "the second of its types");
        assert_eq!(args("/a/b.ttf").as_deref(), Some("second %o"));
        for none in ["/a/b.ts", "/a/b.gz", "/a/b.big", "/a/pdf", "/a/b.", "/a/README"] {
            assert_eq!(args(none), None, "{none}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_command_line_is_split_as_a_shell_does() {
        assert_eq!(split_words(r#" a  'b c' "d \" e"f g\ h '' "#).unwrap(), ["a", "b c", "d \" ef", "g h", ""]);
        for open in ["'a", "\"a", "a\\", "\"a\\"] {
            assert_eq!(split_words(open), None, "{open}");
        }
        let f = |a| fill(a, Path::new("/p %u"), "file:///p", Path::new("/o"), 128);
        assert_eq!((f("%i"), f("x=%s%%"), f("%u:%o"), f("%")), ("/p %u".into(), "x=128%".into(), "file:///p:/o".into(), "".into()));
    }

    #[test]
    fn fuzz_a_changed_thumbnailer_file() {
        let text = "[Thumbnailer Entry]\nTryExec=/bin/sh\nExec=/bin/sh -c 'a \\ b' \"c \\\" d\" %i %o %s %% x\\ y\nMimeType=video/mp4;image/x;\n";
        crate::fuzz::changed_text(&[text], 2000, |t| {
            if let Some((r, _)) = read_entry(t) {
                assert!(r.args.iter().any(|a| a.contains("%o")));
                r.args.iter().for_each(|a| drop(fill(a, Path::new("/a"), "file:///a", Path::new("/o"), 256)));
            }
        });
        crate::fuzz::changed_text(&["# a\n50:video/mp4:*.mp4\n60:image/x:*.ก\n50:a/b:*.tar.gz\n"], 3000, |t| {
            let mut all = HashMap::new();
            read_globs(t, &mut all);
            assert!(all.keys().all(|e| !e.is_empty() && !e.contains('.')));
        });
    }
}
