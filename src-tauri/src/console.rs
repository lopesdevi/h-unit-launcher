//! The launcher's console: everything a runtime prints while the game runs, kept in memory for
//! the Console page, written to `logs\<start>-<entry>.log` and streamed to the interface. When
//! the game ends, the crash analysis (`crash.rs`) and the runtime's `crashes.log` are added.

use crate::crash::Finding;
use crate::state::StateManager;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// Lines kept in memory for the Console page.
pub const kept_lines: usize = 20_000;
/// Session logs kept in `logs\`.
const kept_logs: usize = 30;
/// A session log stops growing past this size.
const largest_log: u64 = 64 << 20;
/// Lines of the session in a copied report.
const report_lines: usize = 400;
const longest_line: usize = 4096;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Line {
    pub seq: u64,
    /// Milliseconds since the session started.
    pub at_ms: u64,
    /// stdout, stderr, launcher, crash or analysis.
    pub source: &'static str,
    /// error, warn, info, debug, trace or plain.
    pub level: &'static str,
    pub text: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Session {
    pub log: String,
    pub game_name: String,
    pub runtime: Option<String>,
    pub started_at: u64,
    pub running: bool,
    pub exit_code: Option<i64>,
    pub exit_title: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Snapshot {
    pub session: Option<Session>,
    pub lines: Vec<Line>,
    /// Lines printed in the session, also those no longer kept in memory.
    pub total: u64,
    pub findings: Vec<Finding>,
    pub crash_report: Option<String>,
    pub live: bool,
}

#[derive(Default)]
struct Inner {
    session: Option<Session>,
    lines: VecDeque<Line>,
    total: u64,
    pending: Vec<Line>,
    file: Option<BufWriter<File>>,
    written: u64,
    started: Option<Instant>,
    findings: Vec<Finding>,
    crash_report: Option<String>,
    /// The session ended and its last lines were handed out.
    closed: bool,
}

#[derive(Clone, Default)]
pub struct ConsoleManager {
    inner: Arc<Mutex<Inner>>,
    readers: Arc<(Mutex<usize>, Condvar)>,
}

/// Removes terminal colour and cursor sequences (`ESC [ ... letter`, `ESC ] ... BEL`).
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if c != '\r' && (!c.is_control() || c == '\t') {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn word_at(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphanumeric())
            && !after.is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

/// Level of a runtime line: the tracing level near its start, or an error or warning prefix.
pub fn level(line: &str) -> &'static str {
    let head: String = line.chars().take(64).collect();
    for (token, level) in [
        ("ERROR", "error"),
        ("WARN", "warn"),
        ("INFO", "info"),
        ("DEBUG", "debug"),
        ("TRACE", "trace"),
    ] {
        if word_at(&head, token) {
            return level;
        }
    }
    let lower = line.trim_start().to_ascii_lowercase();
    if lower.starts_with("error")
        || lower.starts_with("fatal")
        || lower.contains("panicked at")
        || lower.contains("unhandled exception")
    {
        "error"
    } else if lower.starts_with("warning") || lower.starts_with("warn:") {
        "warn"
    } else {
        "plain"
    }
}

/// Hides the Windows user name in paths, for reports people paste in public.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    if let Some(profile) = std::env::var_os("USERPROFILE").map(|p| p.to_string_lossy().into_owned())
    {
        if profile.len() > 3 && profile.is_ascii() {
            let lower = out.to_ascii_lowercase();
            let needle = profile.to_ascii_lowercase();
            let mut result = String::with_capacity(out.len());
            let mut last = 0;
            for (at, _) in lower.match_indices(&needle) {
                result.push_str(&out[last..at]);
                result.push_str("%USERPROFILE%");
                last = at + needle.len();
            }
            result.push_str(&out[last..]);
            out = result;
        } else if profile.len() > 3 {
            out = out.replace(&profile, "%USERPROFILE%");
        }
    }
    // Any other `\Users\<name>\` (another drive, forward slashes).
    let mut result = String::with_capacity(out.len());
    let mut rest = out.as_str();
    loop {
        let lower = rest.to_ascii_lowercase();
        let found = ["\\users\\", "/users/"]
            .iter()
            .filter_map(|n| lower.find(n).map(|at| (at, n.len())))
            .min();
        let Some((at, len)) = found else {
            result.push_str(rest);
            break;
        };
        result.push_str(&rest[..at + len]);
        let tail = &rest[at + len..];
        let end = tail
            .find(['\\', '/', '"', '\'', ' ', '\t', ';'])
            .unwrap_or(tail.len());
        let name = &tail[..end];
        if name.is_empty()
            || name.eq_ignore_ascii_case("public")
            || name.eq_ignore_ascii_case("default")
        {
            result.push_str(name);
        } else {
            result.push_str("<usuário>");
        }
        rest = &tail[end..];
    }
    result
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        ms % 1000
    )
}

/// UTC date and time of a Unix time, `2026-12-14 07:13 UTC`.
pub fn utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let (hour, minute) = (seconds % 86_400 / 3600, seconds % 3600 / 60);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
}

fn file_line(line: &Line) -> String {
    format!("[{}] [{}] {}\n", clock(line.at_ms), line.source, line.text)
}

/// A line of a saved session log back into a console line.
pub(crate) fn parse_file_line(seq: u64, text: &str) -> Option<Line> {
    let rest = text.strip_prefix('[')?;
    let (time, rest) = rest.split_once("] [")?;
    let (source, body) = rest.split_once("] ")?;
    let mut parts = time.split([':', '.']).map(|p| p.parse::<u64>().ok());
    let (h, m, s, ms) = (
        parts.next()??,
        parts.next()??,
        parts.next()??,
        parts.next()??,
    );
    let source = match source {
        "stdout" => "stdout",
        "stderr" => "stderr",
        "launcher" => "launcher",
        "crash" => "crash",
        "analysis" => "analysis",
        _ => return None,
    };
    Some(Line {
        seq,
        at_ms: ((h * 60 + m) * 60 + s) * 1000 + ms,
        source,
        level: line_level(source, body),
        text: body.to_string(),
    })
}

fn line_level(source: &str, text: &str) -> &'static str {
    match source {
        "launcher" | "analysis" => "info",
        "crash" => "error",
        _ => level(text),
    }
}

pub fn logs_directory(base: &Path) -> PathBuf {
    base.join("logs")
}

fn prune(folder: &Path) {
    let Ok(read) = fs::read_dir(folder) else {
        return;
    };
    let mut logs: Vec<PathBuf> = read
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .collect();
    logs.sort();
    while logs.len() >= kept_logs {
        let _ = fs::remove_file(logs.remove(0));
    }
}

impl ConsoleManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new session and its log file; returns the file's name.
    pub fn begin(
        &self,
        base: &Path,
        entry_id: &str,
        game_name: &str,
        runtime: Option<String>,
        started_at: u64,
    ) -> String {
        let folder = logs_directory(base);
        let _ = fs::create_dir_all(&folder);
        prune(&folder);
        let safe_id: String = entry_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(40)
            .collect();
        let name = format!("{started_at}-{safe_id}.log");
        let file = File::create(folder.join(&name)).ok().map(BufWriter::new);
        {
            let mut inner = self.inner.lock().unwrap();
            *inner = Inner {
                session: Some(Session {
                    log: name.clone(),
                    game_name: game_name.to_string(),
                    runtime: runtime.clone(),
                    started_at,
                    running: true,
                    exit_code: None,
                    exit_title: None,
                }),
                file,
                started: Some(Instant::now()),
                ..Inner::default()
            };
        }
        *self.readers.0.lock().unwrap() = 0;
        self.push(
            "launcher",
            &format!(
                "H-Unit Launcher {} · {} · {} · início {}",
                env!("CARGO_PKG_VERSION"),
                game_name,
                runtime.as_deref().unwrap_or("executável direto"),
                utc(started_at)
            ),
        );
        name
    }

    pub fn push(&self, source: &'static str, text: &str) {
        let mut text = text.trim_end().to_string();
        if let Some((at, _)) = text.char_indices().nth(longest_line) {
            text.truncate(at);
            text.push('…');
        }
        let mut inner = self.inner.lock().unwrap();
        let at_ms = inner
            .started
            .map(|s| s.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let line = Line {
            seq: inner.total,
            at_ms,
            source,
            level: line_level(source, &text),
            text,
        };
        inner.total += 1;
        let entry = file_line(&line);
        if inner.written < largest_log {
            inner.written += entry.len() as u64;
            let full = inner.written >= largest_log;
            if let Some(file) = inner.file.as_mut() {
                let _ = file.write_all(entry.as_bytes());
                if full {
                    let _ = file.write_all(
                        "[--:--:--.---] [launcher] Log da sessão no limite de 64 MB; o resto fica só no console.\n"
                            .as_bytes(),
                    );
                }
            }
        }
        inner.pending.push(line.clone());
        inner.lines.push_back(line);
        while inner.lines.len() > kept_lines {
            inner.lines.pop_front();
        }
    }

    /// Reads the child's stdout and stderr line by line until they close.
    pub fn capture(&self, child: &mut Child) {
        fn reader<R: Read + Send + 'static>(
            console: ConsoleManager,
            source: &'static str,
            stream: R,
        ) {
            *console.readers.0.lock().unwrap() += 1;
            thread::spawn(move || {
                let mut stream = BufReader::new(stream);
                let mut buffer = Vec::new();
                loop {
                    buffer.clear();
                    match stream.read_until(b'\n', &mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            console.push(source, &strip_ansi(&String::from_utf8_lossy(&buffer)))
                        }
                    }
                }
                let (count, done) = &*console.readers;
                *count.lock().unwrap() -= 1;
                done.notify_all();
            });
        }
        if let Some(out) = child.stdout.take() {
            reader(self.clone(), "stdout", out);
        }
        if let Some(err) = child.stderr.take() {
            reader(self.clone(), "stderr", err);
        }
    }

    /// Waits for the readers to see the end of their pipes.
    pub fn wait_readers(&self, limit: Duration) -> bool {
        let (count, done) = &*self.readers;
        let guard = count.lock().unwrap();
        let (guard, _) = done.wait_timeout_while(guard, limit, |n| *n > 0).unwrap();
        *guard == 0
    }

    /// Writes what the session log has buffered, so the file can be read while it is open.
    pub fn flush(&self) {
        if let Some(file) = self.inner.lock().unwrap().file.as_mut() {
            let _ = file.flush();
        }
    }

    /// Texts the runtime printed, oldest first, for the crash analysis.
    pub fn runtime_lines(&self) -> Vec<String> {
        self.inner
            .lock()
            .unwrap()
            .lines
            .iter()
            .filter(|l| matches!(l.source, "stdout" | "stderr"))
            .map(|l| l.text.clone())
            .collect()
    }

    pub fn finish(
        &self,
        code: i64,
        title: &str,
        findings: Vec<Finding>,
        crash_report: Option<String>,
    ) {
        if let Some(report) = &crash_report {
            self.push("launcher", "Relatório de falha da camada (crashes.log):");
            for line in report.lines().filter(|l| !l.trim().is_empty()) {
                self.push("crash", line);
            }
        }
        self.push(
            "launcher",
            &format!(
                "Processo encerrado: código {code} (0x{:08X}) · {title}",
                code as u32
            ),
        );
        for f in &findings {
            self.push("analysis", &format!("{}: {}", f.title, f.cause));
            for fix in &f.fixes {
                self.push("analysis", &format!("  → {fix}"));
            }
        }
        let mut inner = self.inner.lock().unwrap();
        if let Some(session) = inner.session.as_mut() {
            session.running = false;
            session.exit_code = Some(code);
            session.exit_title = Some(title.to_string());
        }
        inner.findings = findings;
        inner.crash_report = crash_report;
        if let Some(file) = inner.file.as_mut() {
            let _ = file.flush();
        }
        inner.file = None;
    }

    /// Lines not yet sent to the interface; `None` once the session ended and all were sent.
    pub fn take_pending(&self) -> Option<Vec<Line>> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(file) = inner.file.as_mut() {
            let _ = file.flush();
        }
        let batch = std::mem::take(&mut inner.pending);
        let ended = inner.session.as_ref().is_none_or(|s| !s.running);
        if batch.is_empty() && ended {
            inner.closed = true;
            return None;
        }
        Some(batch)
    }

    /// Sends new lines to the interface every 150 ms until the session ends.
    pub fn stream(&self, app: AppHandle) {
        let console = self.clone();
        thread::spawn(move || {
            while let Some(batch) = console.take_pending() {
                if !batch.is_empty() {
                    let _ = app.emit("console_lines", &batch);
                }
                thread::sleep(Duration::from_millis(150));
            }
        });
    }

    pub fn snapshot(&self, limit: usize) -> Snapshot {
        let inner = self.inner.lock().unwrap();
        let skip = inner.lines.len().saturating_sub(limit);
        Snapshot {
            session: inner.session.clone(),
            lines: inner.lines.iter().skip(skip).cloned().collect(),
            total: inner.total,
            findings: inner.findings.clone(),
            crash_report: inner.crash_report.clone(),
            live: inner.session.as_ref().is_some_and(|s| s.running),
        }
    }

    /// Plain-text report of the session without the Windows user name.
    pub fn report(&self) -> String {
        let snapshot = self.snapshot(report_lines);
        let mut out = String::new();
        out.push_str(&format!("H-Unit Launcher {}\n", env!("CARGO_PKG_VERSION")));
        if let Some(s) = &snapshot.session {
            out.push_str(&format!("Jogo: {}\n", s.game_name));
            out.push_str(&format!(
                "Camada: {}\n",
                s.runtime.as_deref().unwrap_or("executável direto")
            ));
            out.push_str(&format!("Início: {}\n", utc(s.started_at)));
            if let Some(code) = s.exit_code {
                out.push_str(&format!(
                    "Saída: {code} (0x{:08X}) · {}\n",
                    code as u32,
                    s.exit_title.as_deref().unwrap_or("")
                ));
            }
        }
        if !snapshot.findings.is_empty() {
            out.push_str("\nAnálise:\n");
            for f in &snapshot.findings {
                out.push_str(&format!("- {} ({})\n  {}\n", f.title, f.source, f.cause));
                for fix in &f.fixes {
                    out.push_str(&format!("  * {fix}\n"));
                }
                for line in &f.evidence {
                    out.push_str(&format!("  > {line}\n"));
                }
            }
        }
        if let Some(report) = &snapshot.crash_report {
            out.push_str("\ncrashes.log:\n");
            out.push_str(report.trim_end());
            out.push('\n');
        }
        out.push_str(&format!(
            "\nÚltimas {} de {} linhas:\n",
            snapshot.lines.len(),
            snapshot.total
        ));
        for line in &snapshot.lines {
            out.push_str(&file_line(line));
        }
        redact(&out)
    }
}

#[derive(Serialize)]
pub struct LogFile {
    name: String,
    started_at: u64,
    title: String,
    bytes: u64,
}

fn log_path(base: &Path, name: &str) -> Result<PathBuf, String> {
    let valid = name.len() <= 80
        && name.ends_with(".log")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.contains("..");
    if !valid {
        return Err("Log inválido.".into());
    }
    let path = logs_directory(base).join(name);
    path.is_file()
        .then_some(path)
        .ok_or_else(|| "Log não encontrado.".into())
}

/// The file of a saved session log.
pub fn log_file(base: &Path, name: &str) -> Result<PathBuf, String> {
    log_path(base, name)
}

/// Every line of a saved session log, oldest first, read whole (`load` keeps only the end).
/// Continuation lines of a multi-line message are skipped.
pub fn each_line(base: &Path, name: &str, mut each: impl FnMut(&Line)) -> Result<(), String> {
    let file = File::open(log_path(base, name)?).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(file);
    let mut buffer = Vec::new();
    let mut seq = 0;
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&buffer);
        if let Some(line) = parse_file_line(seq, text.trim_end_matches(['\r', '\n'])) {
            each(&line);
            seq += 1;
        }
    }
    Ok(())
}

pub fn history(base: &Path) -> Vec<LogFile> {
    let mut list: Vec<LogFile> = fs::read_dir(logs_directory(base))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let started_at = name.split('-').next()?.parse::<u64>().ok()?;
            let bytes = e.metadata().ok()?.len();
            let mut head = String::new();
            let _ = File::open(e.path())
                .ok()?
                .take(600)
                .read_to_string(&mut head);
            let title = head
                .lines()
                .next()
                .and_then(|l| l.split(" · ").nth(1))
                .unwrap_or("")
                .to_string();
            Some(LogFile {
                name,
                started_at,
                title,
                bytes,
            })
        })
        .collect();
    list.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.name.cmp(&a.name)));
    list
}

/// A saved session, read from its last 4 MB.
pub fn load(base: &Path, name: &str) -> Result<Snapshot, String> {
    let path = log_path(base, name)?;
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let start = size.saturating_sub(4 << 20);
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<Line> = Vec::new();
    for raw in text.lines().skip(usize::from(start > 0)) {
        match parse_file_line(lines.len() as u64, raw) {
            Some(line) => lines.push(line),
            // A runtime line with line breaks of its own continues the previous one.
            None => {
                if let Some(last) = lines.last_mut() {
                    last.text.push('\n');
                    last.text.push_str(raw);
                }
            }
        }
    }
    let total = lines.len() as u64;
    let skip = lines.len().saturating_sub(kept_lines);
    let lines: Vec<Line> = lines.into_iter().skip(skip).collect();
    let started_at = name
        .split('-')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let exit = lines
        .iter()
        .rev()
        .find(|l| l.source == "launcher" && l.text.starts_with("Processo encerrado: código "));
    let exit_code = exit.and_then(|l| {
        l.text["Processo encerrado: código ".len()..]
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    });
    Ok(Snapshot {
        session: Some(Session {
            log: name.to_string(),
            game_name: lines
                .first()
                .and_then(|l| l.text.split(" · ").nth(1))
                .unwrap_or("")
                .to_string(),
            runtime: lines
                .first()
                .and_then(|l| l.text.split(" · ").nth(2))
                .map(str::to_string),
            started_at,
            running: false,
            exit_code,
            exit_title: exit
                .and_then(|l| l.text.split(" · ").nth(1))
                .map(str::to_string),
        }),
        lines,
        total,
        findings: Vec::new(),
        crash_report: None,
        live: false,
    })
}

#[tauri::command]
pub fn console_snapshot(console: State<ConsoleManager>) -> Snapshot {
    console.snapshot(5000)
}

#[tauri::command(async)]
pub fn console_history(state: State<StateManager>) -> Vec<LogFile> {
    history(state.base_directory())
}

#[tauri::command(async)]
pub fn console_load(state: State<StateManager>, name: String) -> Result<Snapshot, String> {
    load(state.base_directory(), &name)
}

/// The live session's report, or a saved one's, ready to paste.
#[tauri::command(async)]
pub fn console_report(
    state: State<StateManager>,
    console: State<ConsoleManager>,
    name: Option<String>,
) -> Result<String, String> {
    match name {
        None => Ok(console.report()),
        Some(name) => {
            let snapshot = load(state.base_directory(), &name)?;
            let skip = snapshot.lines.len().saturating_sub(report_lines * 4);
            let text: String = snapshot.lines[skip..].iter().map(file_line).collect();
            Ok(redact(&format!(
                "H-Unit Launcher {}\nLog: {name}\n\n{text}",
                env!("CARGO_PKG_VERSION")
            )))
        }
    }
}

#[tauri::command]
pub fn console_reveal(state: State<StateManager>) -> Result<(), String> {
    let folder = logs_directory(state.base_directory());
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_tracing_and_error_prefixes() {
        assert_eq!(
            level("2026-12-14T07:13:25.841Z ERROR larp::gpu: device lost"),
            "error"
        );
        assert_eq!(
            level("2026-12-14T07:13:25.841Z  WARN larp::x: slow"),
            "warn"
        );
        assert_eq!(level(" INFO larp: ready"), "info");
        assert_eq!(level("[DEBUG] something"), "debug");
        assert_eq!(level("Error: no replacement shaders"), "error");
        assert_eq!(
            level("larp: unhandled exception 0x80000003 at x.dll+0x1"),
            "error"
        );
        assert_eq!(level("INFORMATION is not a level"), "plain");
        assert_eq!(level("compiling 1200/26762 shaders"), "plain");
    }

    #[test]
    fn colours_and_control_characters_are_removed() {
        assert_eq!(
            strip_ansi("\u{1b}[2m2026\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m ok\r"),
            "2026  INFO ok"
        );
        assert_eq!(strip_ansi("\u{1b}]0;title\u{7}text\tok"), "text\tok");
    }

    #[test]
    fn reports_hide_the_user_name() {
        let text = r"C:\Users\Maria\AppData\Local\x and D:/Users/joao/game and C:\Users\Public\y";
        let out = redact(text);
        assert!(!out.contains("Maria") && !out.contains("joao"), "{out}");
        assert!(out.contains(r"\Users\Public\y"));
        if let Ok(profile) = std::env::var("USERPROFILE") {
            assert!(redact(&format!("{profile}\\file")).starts_with("%USERPROFILE%"));
        }
    }

    #[test]
    fn dates_are_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc(1_797_232_415), "2026-12-14 07:13 UTC");
    }

    #[test]
    fn a_session_is_captured_saved_and_read_back() {
        let base = std::env::temp_dir().join(crate::library::new_identifier());
        let console = ConsoleManager::new();
        let name = console.begin(
            &base,
            "abc",
            "Jogo",
            Some("Clancy 1.8.6".into()),
            1_797_232_415,
        );
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/C", "echo first & echo ERROR second 1>&2 & echo third"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        console.capture(&mut child);
        let status = child.wait().unwrap();
        assert!(console.wait_readers(Duration::from_secs(5)));
        let lines = console.runtime_lines();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.contains(&"ERROR second".to_string()));
        console.finish(
            status.code().unwrap_or(-1).into(),
            "Normal",
            Vec::new(),
            Some("#0 crash line".into()),
        );
        let snap = console.snapshot(100);
        assert!(!snap.live);
        assert!(snap
            .lines
            .iter()
            .any(|l| l.source == "stderr" && l.level == "error"));
        assert!(snap.lines.iter().any(|l| l.source == "crash"));
        assert!(console.take_pending().is_some_and(|b| !b.is_empty()));
        assert!(console.take_pending().is_none(), "ended and drained");

        let saved = load(&base, &name).unwrap();
        assert_eq!(saved.lines.len(), snap.lines.len());
        assert_eq!(saved.session.as_ref().unwrap().game_name, "Jogo");
        assert_eq!(saved.session.as_ref().unwrap().exit_code, Some(0));
        assert_eq!(history(&base)[0].title, "Jogo");
        assert!(load(&base, "../state.json").is_err());
        assert!(console.report().contains("Camada: Clancy 1.8.6"));
        fs::remove_dir_all(base).unwrap();
    }
}
