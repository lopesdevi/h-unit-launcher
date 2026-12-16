use crate::{catalog, packages, state::StateManager};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Metrics {
    pub fps: f64,
    pub frame_ms: f64,
    pub low: f64,
    pub samples: usize,
}

fn summarize(mut data: Vec<f64>) -> Option<Metrics> {
    let samples = data.len();
    if samples < 100 {
        return None;
    }
    let frame_ms = data.iter().sum::<f64>() / samples as f64;
    let count = samples.div_ceil(100);
    data.select_nth_unstable_by(count, |a, b| b.total_cmp(a));
    let low = 1000. * count as f64 / data[..count].iter().sum::<f64>();
    Some(Metrics {
        fps: 1000. / frame_ms,
        frame_ms,
        low,
        samples,
    })
}

fn read(stream: impl BufRead, pid: u32, mut emit: impl FnMut(f64)) -> Option<Metrics> {
    let mut columns = None;
    let mut chains = HashMap::<String, Vec<f64>>::new();
    let mut total = 0;
    let mut recent = 0.;
    let mut count = 0;
    let mut current = String::new();
    for line in stream.split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        let row: Vec<_> = line
            .trim()
            .split(',')
            .map(|s| s.trim_matches('"'))
            .collect();
        let col = |key: &str| row.iter().position(|s| s.eq_ignore_ascii_case(key));
        if let (Some(a), Some(b), Some(c)) = (
            col("ProcessID"),
            col("SwapChainAddress"),
            col("msBetweenPresents"),
        ) {
            columns = Some((a, b, c, row.len()));
            continue;
        }
        let Some((a, b, c, len)) = columns else {
            continue;
        };
        if row.len() != len || row[a].parse::<u32>() != Ok(pid) || row[b].is_empty() {
            continue;
        }
        let Ok(ms) = row[c].parse::<f64>() else {
            continue;
        };
        if !ms.is_finite()
            || ms <= 0.
            || total >= 4_000_000
            || (chains.len() >= 32 && !chains.contains_key(row[b]))
        {
            continue;
        }
        let old = chains.get(&current).map_or(0, Vec::len);
        let data = chains.entry(row[b].to_owned()).or_default();
        data.push(ms);
        total += 1;
        if current != row[b] && data.len() > old {
            current = row[b].into();
            recent = 0.;
            count = 0;
        }
        if current == row[b] {
            recent += ms;
            count += 1;
            if recent >= 1000. && count >= 2 {
                emit(1000. * count as f64 / recent);
                count = 0;
                recent = 0.;
            }
        }
    }
    summarize(chains.into_values().max_by_key(Vec::len)?)
}

pub struct Capture {
    child: Child,
    reader: JoinHandle<Option<Metrics>>,
    name: String,
    exe: PathBuf,
    hash: String,
}

pub fn clean_env(command: &mut Command) {
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("ANTHROPIC_")
            || name.starts_with("TAURI_SIGNING_")
            || name.starts_with("CLOUDFLARE_")
            || matches!(
                name.as_str(),
                "HUNIT_CLIENT_TOKEN"
                    | "CATALOG_PRIVATE_PEM"
                    | "GITHUB_TOKEN"
                    | "GH_TOKEN"
                    | "OPENAI_API_KEY"
            )
        {
            command.env_remove(key);
        }
    }
}
pub fn start(state: &StateManager, app: AppHandle, pid: u32) -> Result<Option<Capture>, String> {
    let Some(hash) = state.snapshot().tools.active else {
        return Ok(None);
    };
    let base = state.base_directory();
    let package = catalog::cached(base)?
        .packages
        .into_iter()
        .find(|p| p.kind == "presentmon" && p.sha256 == hash)
        .ok_or("Versão da captura ausente no catálogo.")?;
    let exe = packages::verified(base, &package)?;
    let name = format!("HUnit-{}", crate::library::new_identifier());
    let mut cmd = Command::new(&exe);
    clean_env(&mut cmd);
    let mut child = cmd
        .current_dir(base.join("components"))
        .creation_flags(0x08000000)
        .args([
            "--process_id",
            &pid.to_string(),
            "--session_name",
            &name,
            "--no_track_input",
            "--output_stdout",
            "--no_console_stats",
            "--v1_metrics",
            "--terminate_on_proc_exit",
            "--timed",
            "14400",
            "--terminate_after_timed",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Não foi possível iniciar PresentMon.")?;
    let stream = child.stdout.take().ok_or("Sem canal de captura.")?;
    let reader = thread::spawn(move || {
        read(BufReader::new(stream), pid, |fps| {
            crate::bench::note_fps(pid, fps);
            let _ = app.emit("frame-rate", (pid, fps));
        })
    });
    Ok(Some(Capture {
        child,
        reader,
        exe,
        name,
        hash,
    }))
}

pub fn finish(capture: Result<Option<Capture>, String>) -> (Option<Metrics>, Option<String>) {
    let mut cap = match capture {
        Ok(Some(c)) => c,
        Ok(None) => return (None, None),
        Err(e) => return (None, Some(e)),
    };
    for i in 0..25 {
        if cap.child.try_wait().ok().flatten().is_some() {
            break;
        }
        if i == 10 && crate::studio::file_hash(&cap.exe).is_ok_and(|v| v == cap.hash) {
            let mut stop = Command::new(&cap.exe);
            clean_env(&mut stop);
            let _ = stop
                .creation_flags(0x08000000)
                .args(["--session_name", &cap.name, "--terminate_existing_session"])
                .output();
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = cap.child.kill();
    let _ = cap.child.wait();
    match cap.reader.join().ok().flatten(){
        Some(data)=>(Some(data),None),
        None=>(None,Some("PresentMon sem 100 intervalos válidos. Verifique o acesso ao ETW e a duração da sessão.".into()))
    }
}

#[test]
#[ignore = "requires a captured PresentMon v1 CSV"]
fn real_capture() {
    let file = std::fs::File::open(std::env::var("HUNIT_FRAME_FILE").unwrap()).unwrap();
    let pid = std::env::var("HUNIT_FRAME_PID").unwrap().parse().unwrap();
    let mut events = 0;
    let result = read(BufReader::new(file), pid, |_| {
        events += 1;
    })
    .unwrap();
    assert!(events > 0 && result.fps.is_finite() && result.low <= result.fps);
    println!("{result:?} events={events}");
}

#[test]
fn measured_frames() {
    let mut csv = String::from("Application,ProcessID,SwapChainAddress,msBetweenPresents\n");
    for _ in 0..99 {
        csv.push_str("game,11,a,10\ngame,22,a,100\ngame,11,b,200\n");
    }
    assert!(read(csv.as_bytes(), 11, |_| {}).is_none());
    csv.push_str("game,11,a,NaN\ngame,11,a,0\ngame,11,a,50\n");
    let m = read(csv.as_bytes(), 11, |_| {}).unwrap();
    assert_eq!(m.samples, 100);
    assert_eq!(m.low, 20.);
    assert_eq!(m.frame_ms, 10.4);
    assert!((m.fps - 96.1538).abs() < 0.001);
}
