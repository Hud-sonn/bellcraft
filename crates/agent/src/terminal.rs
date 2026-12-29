//! An embedded terminal for the app: a pseudo-terminal running a shell or a command-line AI
//! agent (Claude Code, Codex, OpenCode, Antigravity), with its screen parsed by `vt100` so the UI can draw it
//! and send it keystrokes. Code that runs here is ordinary desktop code (desktop builds only).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
pub use vt100;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use vt100::Parser;

/// How much scrollback each terminal keeps (rows).
const SCROLLBACK: usize = 1_000;

/// Which program a terminal starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TerminalKind {
    /// The person's login shell (`$SHELL`, or `COMSPEC` on Windows).
    #[default]
    Shell,
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
    /// OpenCode.
    OpenCode,
    /// Antigravity.
    Antigravity,
}

impl TerminalKind {
    /// Every kind, in the order the menu lists them.
    pub const ALL: [TerminalKind; 5] = [
        TerminalKind::Claude,
        TerminalKind::Codex,
        TerminalKind::OpenCode,
        TerminalKind::Antigravity,
        TerminalKind::Shell,
    ];

    /// The name shown on the tab before the program sets a title.
    pub fn label(self) -> &'static str {
        match self {
            TerminalKind::Shell => "Shell",
            TerminalKind::Claude => "Claude Code",
            TerminalKind::Codex => "Codex",
            TerminalKind::OpenCode => "OpenCode",
            TerminalKind::Antigravity => "Antigravity",
        }
    }

    /// The program looked up on `PATH` (for the shell, the executable itself).
    pub fn program(self) -> String {
        match self {
            TerminalKind::Shell => shell_program(),
            TerminalKind::Claude => "claude".into(),
            TerminalKind::Codex => "codex".into(),
            TerminalKind::OpenCode => "opencode".into(),
            TerminalKind::Antigravity => "agy".into(),
        }
    }

    /// The command that installs the program, for the hint shown when it is missing.
    pub fn install_command(self, windows: bool) -> &'static str {
        match self {
            TerminalKind::Shell => "",
            TerminalKind::Claude => {
                if windows {
                    "npm install -g @anthropic-ai/claude-code"
                } else {
                    "curl -fsSL https://claude.ai/install.sh | bash"
                }
            }
            TerminalKind::Codex => "npm install -g @openai/codex",
            TerminalKind::OpenCode => "npm install -g opencode-ai",
            TerminalKind::Antigravity => {
                if windows {
                    r#"powershell -ExecutionPolicy ByPass -c "irm https://antigravity.google/cli/install.ps1 | iex""#
                } else {
                    "curl -fsSL https://antigravity.google/cli/install.sh | bash"
                }
            }
        }
    }

    /// A command-line agent (as opposed to the shell).
    pub fn is_agent(self) -> bool {
        self != TerminalKind::Shell
    }
}

/// The shell to start: `$SHELL`, then `bash`, then `/bin/sh`; `COMSPEC` on Windows.
pub fn shell_program() -> String {
    #[cfg(windows)]
    {
        if let Some(s) = std::env::var_os("COMSPEC")
            && !s.is_empty()
        {
            return PathBuf::from(s).to_string_lossy().into_owned();
        }
        return "cmd.exe".into();
    }
    #[cfg(not(windows))]
    {
        if let Some(s) = std::env::var_os("SHELL")
            && !s.is_empty()
            && Path::new(&s).is_file()
        {
            return PathBuf::from(s).to_string_lossy().into_owned();
        }
        for cand in ["/bin/bash", "/usr/bin/bash", "/bin/sh", "/usr/bin/sh"] {
            if Path::new(cand).is_file() {
                return cand.into();
            }
        }
        "sh".into()
    }
}

/// Find an executable on `PATH` (or as given when it holds a path separator).
pub fn find_program(program: &str) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }
    let p = Path::new(program);
    if p.components().count() > 1 || p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(program);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat", "com"] {
                let cand = dir.join(format!("{program}.{ext}"));
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

/// Whether a kind's program can be started right now.
pub fn available(kind: TerminalKind) -> bool {
    find_program(&kind.program()).is_some()
}

/// The `bellcraft-cli` beside this app (or `$BELLCRAFT_CLI`), so terminals can register the MCP
/// server and launch the CLI without the person typing its path.
pub fn cli_binary() -> Option<PathBuf> {
    if let Some(given) = std::env::var_os("BELLCRAFT_CLI")
        && !given.is_empty()
    {
        let p = PathBuf::from(given);
        if p.is_file() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for name in ["bellcraft-cli", "bellcraft-cli.exe"] {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// What to start and where.
pub struct SpawnOptions {
    pub kind: TerminalKind,
    /// Extra arguments after the program.
    pub args: Vec<String>,
    /// Working folder; the file's folder when omitted.
    pub cwd: Option<PathBuf>,
    /// The open file, passed to the program through `BELLCRAFT_FILE`.
    pub file: Option<PathBuf>,
    pub rows: u16,
    pub cols: u16,
    /// Called from the reader thread whenever new output arrived (wakes the UI).
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

/// One running terminal.
pub struct Terminal {
    kind: TerminalKind,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    parser: Arc<Mutex<Parser>>,
    child: Box<dyn Child + Send + Sync>,
    reader: Option<JoinHandle<()>>,
    closed: Arc<AtomicBool>,
    exit_note: Arc<Mutex<Option<String>>>,
    rows: u16,
    cols: u16,
}

impl Terminal {
    /// Start a program in a new pseudo-terminal.
    pub fn spawn(opts: SpawnOptions) -> Result<Terminal, String> {
        let program = opts.kind.program();
        let resolved = find_program(&program).ok_or_else(|| {
            if opts.kind.is_agent() {
                format!(
                    "`{program}` is not installed or not on PATH. Install it with: {}",
                    opts.kind.install_command(cfg!(windows))
                )
            } else {
                format!("`{program}` was not found on PATH")
            }
        })?;
        let rows = opts.rows.max(2);
        let cols = opts.cols.max(8);
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| format!("can't open a terminal: {e}"))?;
        let mut cmd = CommandBuilder::new(&resolved);
        for arg in &opts.args {
            cmd.arg(arg);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "BellCraft");
        if let Some(cli) = cli_binary() {
            cmd.env("BELLCRAFT_CLI", cli);
        }
        if let Some(file) = opts.file.as_deref() {
            cmd.env("BELLCRAFT_FILE", file);
        }
        let dir = opts.cwd.or_else(|| opts.file.as_deref().and_then(Path::parent).map(Path::to_path_buf));
        if let Some(dir) = dir.filter(|d| d.is_dir()) {
            cmd.cwd(dir);
        }
        let child = pair.slave.spawn_command(cmd).map_err(|e| format!("can't start `{program}`: {e}"))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| format!("can't read the terminal: {e}"))?;
        let writer = pair.master.take_writer().map_err(|e| format!("can't write to the terminal: {e}"))?;
        let Some(rows_nz) = std::num::NonZeroU16::new(rows) else {
            return Err("invalid terminal size".into());
        };
        let Some(cols_nz) = std::num::NonZeroU16::new(cols) else {
            return Err("invalid terminal size".into());
        };
        let parser = Arc::new(Mutex::new(Parser::new(rows_nz, cols_nz, SCROLLBACK)));
        let closed = Arc::new(AtomicBool::new(false));
        let exit_note: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let thread_parser = Arc::clone(&parser);
        let thread_closed = Arc::clone(&closed);
        let thread_note = Arc::clone(&exit_note);
        let wake = Arc::clone(&opts.wake);
        let handle = std::thread::Builder::new()
            .name("bellcraft-terminal".into())
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Ok(mut p) = thread_parser.lock() {
                                p.process(&buf[..n]);
                            }
                            wake();
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                thread_closed.store(true, Ordering::Release);
                if let Ok(mut note) = thread_note.lock() {
                    *note = Some("Process finished".into());
                }
                wake();
            })
            .map_err(|e| format!("can't start the terminal reader: {e}"))?;
        Ok(Terminal {
            kind: opts.kind,
            master: pair.master,
            writer,
            parser,
            child,
            reader: Some(handle),
            closed,
            exit_note,
            rows,
            cols,
        })
    }

    pub fn kind(&self) -> TerminalKind {
        self.kind
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Send keystrokes (or paste) to the program.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.writer.write_all(bytes).map_err(|e| e.to_string())?;
        self.writer.flush().map_err(|e| e.to_string())
    }

    /// Resize the pseudo-terminal and the screen grid.
    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(2);
        let cols = cols.max(8);
        if rows == self.rows && cols == self.cols {
            return;
        }
        self.rows = rows;
        self.cols = cols;
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        if let (Some(r), Some(c), Ok(mut p)) = (std::num::NonZeroU16::new(rows), std::num::NonZeroU16::new(cols), self.parser.lock()) {
            p.set_size(r, c);
        }
    }

    /// Read the screen with the parser locked: draw it, or read the visible text.
    pub fn with_screen<R>(&self, f: impl FnOnce(&vt100::Screen) -> R) -> R {
        match self.parser.lock() {
            Ok(p) => f(p.screen()),
            Err(poisoned) => f(poisoned.into_inner().screen()),
        }
    }

    /// Scroll the view back (positive) or forward (negative) through the scrollback. Returns the
    /// offset now in effect.
    pub fn scroll(&mut self, delta: i32) -> usize {
        match self.parser.lock() {
            Ok(mut p) => {
                let now = p.screen().scrollback() as i64;
                let cap = p.screen().scrollback_capacity() as i64;
                let next = (now + i64::from(delta)).clamp(0, cap) as usize;
                p.screen_mut().set_scrollback(next);
                next
            }
            Err(poisoned) => poisoned.into_inner().screen().scrollback(),
        }
    }

    /// Scroll to the bottom of the scrollback.
    pub fn scroll_to_bottom(&mut self) {
        if let Ok(mut p) = self.parser.lock() {
            p.screen_mut().set_scrollback(0);
        }
    }

    /// The visible screen as plain text (for Copy all).
    pub fn text(&self) -> String {
        self.with_screen(|s| s.contents())
    }

    /// Whether the program has exited (its output stream closed).
    pub fn finished(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// A one-line status once the program ended (set by the reader thread).
    pub fn exit_note(&self) -> Option<String> {
        self.exit_note.lock().ok().and_then(|n| n.clone())
    }

    /// End the program and stop reading from the terminal.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        if let Some(handle) = self.reader.take() {
            let _ = handle.join();
        }
    }
}
