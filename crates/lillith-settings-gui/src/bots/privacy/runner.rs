//! Argument-list-only command runner for the Privacy bot (Balam).
//!
//! Never spawns a shell (sh -c, cmd /c, powershell -c are refused).
//! Always uses lillith_core::proc::command so Windows keeps CREATE_NO_WINDOW.
//! Steps needing root on Linux use pkexec with an explicit argument list and
//! never store a password.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// Target platform observed by a CommandRunner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
    Other,
}

impl Platform {
    /// Returns the host platform at compile time.
    pub fn current() -> Self {
        if cfg!(target_os = "linux") {
            Platform::Linux
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Other
        }
    }
}

/// Captured output of one argument-list command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn ok(stdout: impl Into<String>) -> Self {
        Self {
            status: 0,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    pub fn fail(status: i32, stderr: impl Into<String>) -> Self {
        Self {
            status,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }

    pub fn success(&self) -> bool {
        self.status == 0
    }
}

/// Errors from running an external tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerError {
    ShellForbidden(String),
    MissingTool(String),
    AdminUnsupported(String),
    SpawnFailed { program: String, detail: String },
}

/// Validates that program is not a shell interpreter.
pub fn forbid_shell(program: &str) -> Result<(), RunnerError> {
    let base = std::path::Path::new(program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    let forbidden = matches!(
        base.as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "dash"
            | "ksh"
            | "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
    );
    if forbidden {
        return Err(RunnerError::ShellForbidden(program.into()));
    }
    Ok(())
}

/// Abstraction over local OS commands so tests can run 100% against fixtures.
pub trait CommandRunner: Send + Sync {
    /// Platform this runner represents.
    fn platform(&self) -> Platform;

    /// Returns true if program is available in PATH.
    fn which(&self, program: &str) -> bool;

    /// Runs program with exact args (no shell).
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, RunnerError>;

    /// Runs program with args elevated through the platform's existing admin route.
    /// On Linux this invokes pkexec <program> <args...> so polkit shows its own prompt
    /// and no password is ever handled or stored by Lillith.
    fn run_admin(&self, program: &str, args: &[&str]) -> Result<CommandOutput, RunnerError> {
        forbid_shell(program)?;
        match self.platform() {
            Platform::Linux => {
                if !self.which("pkexec") {
                    return Err(RunnerError::MissingTool("pkexec".into()));
                }
                let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 1);
                argv.push(program);
                argv.extend_from_slice(args);
                self.run("pkexec", &argv)
            }
            Platform::Windows | Platform::Other => {
                Err(RunnerError::AdminUnsupported(program.into()))
            }
        }
    }
}

/// Real OS runner backed by lillith_core::proc::command.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealRunner;

impl CommandRunner for RealRunner {
    fn platform(&self) -> Platform {
        Platform::current()
    }

    fn which(&self, program: &str) -> bool {
        if program.contains('/') || program.contains('\\') {
            return std::path::Path::new(program).is_file();
        }
        let Some(paths) = std::env::var_os("PATH") else {
            return false;
        };
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(program);
            if candidate.is_file() {
                return true;
            }
            #[cfg(windows)]
            {
                let exe = dir.join(format!("{program}.exe"));
                if exe.is_file() {
                    return true;
                }
            }
        }
        false
    }

    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, RunnerError> {
        forbid_shell(program)?;
        if !self.which(program) {
            return Err(RunnerError::MissingTool(program.into()));
        }
        // Started through the stop-tracked helper: Stop all ends it.
        let mut cmd = lillith_core::proc::command(program);
        cmd.args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let output = lillith_core::access::owned::spawn_tied(cmd, true)
            .and_then(|child| child.wait_with_output())
            .map_err(|e| RunnerError::SpawnFailed {
                program: program.into(),
                detail: e.to_string(),
            })?;
        Ok(CommandOutput {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Recorded command call in FakeRunner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCall {
    pub program: String,
    pub args: Vec<String>,
}

/// Deterministic mock runner for tests (never touches real OS tools or network).
pub struct FakeRunner {
    platform: Platform,
    tools: Mutex<Vec<String>>,
    responses: Mutex<HashMap<String, VecDeque<Result<CommandOutput, RunnerError>>>>,
    default_ok: bool,
    calls: Mutex<Vec<RecordedCall>>,
}

impl FakeRunner {
    pub fn new(platform: Platform, tools: &[&str]) -> Self {
        Self {
            platform,
            tools: Mutex::new(tools.iter().map(|s| s.to_string()).collect()),
            responses: Mutex::new(HashMap::new()),
            default_ok: true,
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn with_default_fail(mut self) -> Self {
        self.default_ok = false;
        self
    }

    /// Queues one response for (program, args). Multiple calls pop in FIFO order.
    pub fn push_response(
        &self,
        program: &str,
        args: &[&str],
        resp: Result<CommandOutput, RunnerError>,
    ) {
        let key = format_key(program, args);
        self.responses
            .lock()
            .unwrap()
            .entry(key)
            .or_default()
            .push_back(resp);
    }

    /// Returns every command executed so far.
    pub fn calls(&self) -> Vec<RecordedCall> {
        self.calls.lock().unwrap().clone()
    }
}

fn format_key(program: &str, args: &[&str]) -> String {
    if args.is_empty() {
        program.to_string()
    } else {
        format!("{program} {}", args.join(" "))
    }
}

impl CommandRunner for FakeRunner {
    fn platform(&self) -> Platform {
        self.platform
    }

    fn which(&self, program: &str) -> bool {
        self.tools.lock().unwrap().iter().any(|t| t == program)
    }

    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, RunnerError> {
        forbid_shell(program)?;
        if !self.which(program) {
            return Err(RunnerError::MissingTool(program.into()));
        }
        self.calls.lock().unwrap().push(RecordedCall {
            program: program.to_string(),
            args: args.iter().map(|s| s.to_string()).collect(),
        });
        let key = format_key(program, args);
        if let Some(q) = self.responses.lock().unwrap().get_mut(&key) {
            if let Some(r) = q.pop_front() {
                return r;
            }
        }
        if self.default_ok {
            Ok(CommandOutput::ok(""))
        } else {
            Ok(CommandOutput::fail(1, format!("unexpected call: {key}")))
        }
    }
}

impl std::fmt::Display for RunnerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ShellForbidden(p) => write!(f, "refused: shell invocation is not allowed ({p})"),
            Self::MissingTool(p) => write!(f, "missing tool: {p}"),
            Self::AdminUnsupported(p) => write!(
                f,
                "admin elevation is not supported on this platform for {p}"
            ),
            Self::SpawnFailed { program, detail } => {
                write!(f, "command failed to start ({program}): {detail}")
            }
        }
    }
}

impl std::error::Error for RunnerError {}
