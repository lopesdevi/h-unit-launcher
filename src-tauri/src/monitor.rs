use crate::hardware::GpuInfo;
use serde::Serialize;
use std::mem::size_of;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

const pdh_more_data: u32 = 0x8000_07D2;
const mebibyte: u64 = 1024 * 1024;

#[derive(Serialize, Clone, Default, Debug)]
pub struct PerformanceSample {
    pub cpu_percent: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub gpu_percent: Option<f32>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: u64,
    pub process_cpu_percent: Option<f32>,
    pub process_memory_mb: Option<u64>,
    /// Effective CPU clock from the Processor Information counters.
    pub cpu_clock_mhz: Option<u32>,
    /// GPU sensors. Read through nvidia-smi on NVIDIA; other vendors need their SDKs.
    pub gpu_temperature_c: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
    pub gpu_power_w: Option<f32>,
}

struct CpuCounters {
    query: PDH_HQUERY,
    frequency: PDH_HCOUNTER,
    performance: PDH_HCOUNTER,
}

impl CpuCounters {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut frequency = PDH_HCOUNTER::default();
        let mut performance = PDH_HCOUNTER::default();
        let ok = unsafe {
            PdhAddEnglishCounterW(
                query,
                &HSTRING::from(r"\Processor Information(_Total)\Processor Frequency"),
                0,
                &mut frequency,
            ) == 0
                && PdhAddEnglishCounterW(
                    query,
                    &HSTRING::from(r"\Processor Information(_Total)\% Processor Performance"),
                    0,
                    &mut performance,
                ) == 0
        };
        if !ok {
            return None;
        }
        unsafe { PdhCollectQueryData(query) };
        Some(Self {
            query,
            frequency,
            performance,
        })
    }

    fn read(&self) -> Option<u32> {
        use windows::Win32::System::Performance::{
            PdhGetFormattedCounterValue, PDH_FMT_COUNTERVALUE,
        };
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let value = |counter| {
            let mut out = PDH_FMT_COUNTERVALUE::default();
            (unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut out) } == 0)
                .then_some(unsafe { out.Anonymous.doubleValue })
        };
        let (base, percent) = (value(self.frequency)?, value(self.performance)?);
        let mhz = base * percent / 100.0;
        (mhz.is_finite() && (100.0..20_000.0).contains(&mhz)).then_some(mhz as u32)
    }
}

/// Parses `nvidia-smi --query-gpu=temperature.gpu,clocks.gr,power.draw --format=csv,noheader,nounits`.
pub fn parse_nvidia_smi(text: &str) -> Option<(f32, u32, Option<f32>)> {
    let line = text.lines().next()?;
    let mut parts = line.split(',').map(str::trim);
    let temperature: f32 = parts.next()?.parse().ok()?;
    let clock: u32 = parts.next()?.parse().ok()?;
    let power = parts.next().and_then(|p| p.parse::<f32>().ok());
    ((-20.0..130.0).contains(&temperature) && clock < 10_000).then_some((temperature, clock, power))
}

#[test]
#[ignore = "prints raw GPU counter instances"]
fn print_gpu_counters() {
    let gpu = crate::hardware::probe().primary_gpu.unwrap();
    let counters = GpuCounters::open(&gpu.counter_instance).expect("open");
    for _ in 0..2 {
        thread::sleep(Duration::from_secs(1));
        unsafe { PdhCollectQueryData(counters.query) };
        let memory = counters.values(counters.memory);
        let engines = counters.values(counters.utilization);
        println!(
            "instance {} · memory {:?} · engines {}",
            counters.instance,
            memory,
            engines.len()
        );
    }
}

#[test]
#[ignore = "prints live samples of this machine"]
fn print_live_samples() {
    let gpu = crate::hardware::probe().primary_gpu;
    for sample in live_samples(gpu) {
        println!(
            "cpu {:.1}% {:?} MHz · gpu {:?}% · vram {:?} MB · temp {:?} · clock {:?} · power {:?}",
            sample.cpu_percent,
            sample.cpu_clock_mhz,
            sample.gpu_percent,
            sample.vram_used_mb,
            sample.gpu_temperature_c,
            sample.gpu_clock_mhz,
            sample.gpu_power_w
        );
    }
}

#[test]
fn reads_nvidia_smi_line() {
    assert_eq!(
        parse_nvidia_smi("65, 1830, 120.50\n"),
        Some((65.0, 1830, Some(120.5)))
    );
    assert_eq!(
        parse_nvidia_smi("65, 1830, [N/A]"),
        Some((65.0, 1830, None))
    );
    assert_eq!(parse_nvidia_smi("garbage"), None);
    assert_eq!(parse_nvidia_smi("500, 1, 1"), None);
}

#[derive(Clone, Default, Debug)]
pub struct SessionStats {
    samples: u32,
    cpu_sum: f64,
    gpu_samples: u32,
    gpu_sum: f64,
    pub peak_memory_mb: u64,
    pub peak_vram_mb: Option<u64>,
    /// Every sample of the session, for the bench record.
    pub timeline: crate::bench::Timeline,
}

impl SessionStats {
    fn record(&mut self, sample: &PerformanceSample) {
        self.samples += 1;
        self.cpu_sum += sample.process_cpu_percent.unwrap_or(sample.cpu_percent) as f64;
        self.peak_memory_mb = self
            .peak_memory_mb
            .max(sample.process_memory_mb.unwrap_or(0));
        if let Some(gpu_percent) = sample.gpu_percent {
            self.gpu_samples += 1;
            self.gpu_sum += gpu_percent as f64;
        }
        if let Some(vram_used_mb) = sample.vram_used_mb {
            self.peak_vram_mb = Some(self.peak_vram_mb.unwrap_or(0).max(vram_used_mb));
        }
    }

    pub fn average_cpu_percent(&self) -> f32 {
        if self.samples == 0 {
            return 0.0;
        }
        (self.cpu_sum / self.samples as f64) as f32
    }

    pub fn average_gpu_percent(&self) -> Option<f32> {
        (self.gpu_samples > 0).then(|| (self.gpu_sum / self.gpu_samples as f64) as f32)
    }
}

#[test]
fn session_statistics() {
    let mut stats = SessionStats::default();
    assert_eq!(stats.average_gpu_percent(), None);
    stats.record(&PerformanceSample {
        gpu_percent: Some(70.),
        process_cpu_percent: Some(20.),
        process_memory_mb: Some(40),
        ..Default::default()
    });
    stats.record(&PerformanceSample {
        process_cpu_percent: Some(40.),
        ..Default::default()
    });
    assert_eq!(stats.average_cpu_percent(), 30.);
    assert_eq!(stats.average_gpu_percent(), Some(70.));
    assert_eq!(stats.peak_memory_mb, 40);
}

pub struct MonitorManager {
    tracked: Mutex<Option<(u32, SessionStats)>>,
}

impl MonitorManager {
    pub fn new() -> Self {
        Self {
            tracked: Mutex::new(None),
        }
    }

    pub fn begin_session(&self, process_id: u32) {
        if let Ok(mut tracked) = self.tracked.lock() {
            let stats = SessionStats {
                timeline: crate::bench::Timeline::starting_now(),
                ..SessionStats::default()
            };
            *tracked = Some((process_id, stats));
        }
    }

    pub fn end_session(&self) -> SessionStats {
        self.tracked
            .lock()
            .ok()
            .and_then(|mut tracked| tracked.take())
            .map(|(_, stats)| stats)
            .unwrap_or_default()
    }

    fn tracked_process(&self) -> Option<u32> {
        self.tracked
            .lock()
            .ok()
            .and_then(|tracked| tracked.as_ref().map(|(process_id, _)| *process_id))
    }

    fn record(&self, sample: &PerformanceSample) {
        if let Ok(mut tracked) = self.tracked.lock() {
            if let Some((process_id, stats)) = tracked.as_mut() {
                stats.record(sample);
                stats.timeline.record(sample, *process_id);
            }
        }
    }
}

fn filetime_ticks(time: FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

struct SystemTimes {
    idle: u64,
    busy_and_idle: u64,
}

fn system_times() -> Option<SystemTimes> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some(SystemTimes {
        idle: filetime_ticks(idle),
        busy_and_idle: filetime_ticks(kernel) + filetime_ticks(user),
    })
}

struct ProcessUsage {
    cpu_ticks: u64,
    memory_mb: u64,
}

fn process_usage(process_id: u32) -> Option<ProcessUsage> {
    let handle =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;
    let (mut creation, mut exit, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let times =
        unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let memory = unsafe {
        K32GetProcessMemoryInfo(
            handle,
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    let _ = unsafe { CloseHandle(handle) };

    times.ok()?;
    if !memory.as_bool() {
        return None;
    }
    Some(ProcessUsage {
        cpu_ticks: filetime_ticks(kernel) + filetime_ticks(user),
        memory_mb: counters.WorkingSetSize as u64 / mebibyte,
    })
}

struct GpuCounters {
    query: PDH_HQUERY,
    utilization: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    instance: String,
}

impl GpuCounters {
    fn open(instance: &str) -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut utilization = PDH_HCOUNTER::default();
        let mut memory = PDH_HCOUNTER::default();
        let utilization_status = unsafe {
            PdhAddEnglishCounterW(
                query,
                &HSTRING::from(r"\GPU Engine(*)\Utilization Percentage"),
                0,
                &mut utilization,
            )
        };
        let memory_status = unsafe {
            PdhAddEnglishCounterW(
                query,
                &HSTRING::from(r"\GPU Adapter Memory(*)\Dedicated Usage"),
                0,
                &mut memory,
            )
        };
        if utilization_status != 0 || memory_status != 0 {
            return None;
        }
        unsafe { PdhCollectQueryData(query) };
        Some(Self {
            query,
            utilization,
            memory,
            instance: instance.to_ascii_lowercase(),
        })
    }

    fn values(&self, counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        let (mut size, mut count) = (0u32, 0u32);
        if unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
        } != pdh_more_data
        {
            return Vec::new();
        }
        let mut buffer = vec![0u64; size as usize / 8 + 1];
        let items = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items),
            )
        } != 0
        {
            return Vec::new();
        }
        (0..count as usize)
            .filter_map(|index| {
                let item = unsafe { &*items.add(index) };
                let name = unsafe { item.szName.to_string() }.ok()?;
                Some((name.to_ascii_lowercase(), unsafe {
                    item.FmtValue.Anonymous.doubleValue
                }))
            })
            .collect()
    }

    fn read(&self) -> (Option<f32>, Option<u64>) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return (None, None);
        }
        let engines: Vec<f64> = self
            .values(self.utilization)
            .into_iter()
            .filter(|(name, _)| name.contains(&self.instance) && name.contains("engtype_3d"))
            .map(|(_, value)| value)
            .collect();
        let utilization: f64 = engines.iter().fold(0.0, |sum, value| sum + value);
        let memory = self
            .values(self.memory)
            .into_iter()
            .find(|(name, _)| name.contains(&self.instance))
            .map(|(_, value)| value as u64 / mebibyte);
        // An adapter without its own engine counters reports nothing rather than 0%.
        (
            (!engines.is_empty()).then_some(utilization.clamp(0.0, 100.0) as f32),
            memory,
        )
    }
}

fn percentage(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    (part as f64 / whole as f64 * 100.0).clamp(0.0, 100.0) as f32
}

fn sampler(gpu: Option<GpuInfo>) -> impl FnMut(&MonitorManager) -> PerformanceSample {
    let counters = gpu
        .as_ref()
        .and_then(|gpu| GpuCounters::open(&gpu.counter_instance));
    let vram_total_mb = gpu.as_ref().map(|gpu| gpu.vram_mb).unwrap_or(0);
    let mut previous_system = system_times();
    let mut previous_process: Option<(u32, u64)> = None;
    let cpu_counters = CpuCounters::open();
    let nvidia = gpu
        .as_ref()
        .is_some_and(|g| g.vendor == crate::hardware::GpuVendor::Nvidia);
    let mut sensors: Option<(f32, u32, Option<f32>)> = None;
    let mut tick: u32 = 0;

    move |manager| {
        let mut sample = PerformanceSample {
            vram_total_mb,
            ..Default::default()
        };
        sample.cpu_clock_mhz = cpu_counters.as_ref().and_then(CpuCounters::read);
        // nvidia-smi costs a process start, so it is read every fifth sample.
        if nvidia && tick.is_multiple_of(5) {
            sensors = crate::hardware::system_tool(
                "nvidia-smi.exe",
                &[
                    "--query-gpu=temperature.gpu,clocks.gr,power.draw",
                    "--format=csv,noheader,nounits",
                ],
            )
            .and_then(|text| parse_nvidia_smi(&text));
        }
        tick = tick.wrapping_add(1);
        if let Some((temperature, clock, power)) = sensors {
            sample.gpu_temperature_c = Some(temperature);
            sample.gpu_clock_mhz = Some(clock);
            sample.gpu_power_w = power;
        }

        let current_system = system_times();
        let mut elapsed_ticks = 0;
        if let (Some(previous), Some(current)) = (&previous_system, &current_system) {
            elapsed_ticks = current.busy_and_idle.saturating_sub(previous.busy_and_idle);
            let idle_ticks = current.idle.saturating_sub(previous.idle);
            sample.cpu_percent =
                percentage(elapsed_ticks.saturating_sub(idle_ticks), elapsed_ticks);
        }
        previous_system = current_system;

        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
            sample.memory_total_mb = memory.ullTotalPhys / mebibyte;
            sample.memory_used_mb = (memory.ullTotalPhys - memory.ullAvailPhys) / mebibyte;
        }

        if let Some(counters) = &counters {
            (sample.gpu_percent, sample.vram_used_mb) = counters.read();
        }

        let usage = manager
            .tracked_process()
            .and_then(|process_id| process_usage(process_id).map(|usage| (process_id, usage)));
        match usage {
            Some((process_id, usage)) => {
                sample.process_memory_mb = Some(usage.memory_mb);
                if let Some((_, previous_ticks)) =
                    previous_process.filter(|(previous_id, _)| *previous_id == process_id)
                {
                    sample.process_cpu_percent = Some(percentage(
                        usage.cpu_ticks.saturating_sub(previous_ticks),
                        elapsed_ticks,
                    ));
                }
                previous_process = Some((process_id, usage.cpu_ticks));
            }
            None => previous_process = None,
        }

        manager.record(&sample);

        sample
    }
}

#[cfg(test)]
pub fn live_samples(gpu: Option<GpuInfo>) -> Vec<PerformanceSample> {
    let manager = MonitorManager::new();
    manager.begin_session(std::process::id());
    let mut next = sampler(gpu);
    let samples: Vec<_> = (0..6)
        .map(|_| {
            thread::sleep(Duration::from_secs(1));
            let sample = next(&manager);
            assert!(sample.memory_total_mb >= sample.memory_used_mb && sample.memory_used_mb > 0);
            assert!(sample.process_memory_mb.is_some_and(|n| n > 0));
            assert!((0.0..=100.0).contains(&sample.cpu_percent));
            sample
        })
        .collect();
    assert_eq!(manager.end_session().samples, 6);
    samples
}

pub fn start(app: AppHandle, gpu: Option<GpuInfo>) {
    thread::spawn(move || {
        let mut sample_next = sampler(gpu);
        loop {
            thread::sleep(Duration::from_millis(1000));
            let sample = sample_next(&app.state::<MonitorManager>());
            let _ = app.emit("performance_sample", &sample);
        }
    });
}
