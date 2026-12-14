use serde::Serialize;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_12_0,
    D3D_FEATURE_LEVEL_12_1, D3D_FEATURE_LEVEL_12_2,
};
use windows::Win32::Graphics::Direct3D12::{
    D3D12CreateDevice, ID3D12Device, D3D12_FEATURE, D3D12_FEATURE_D3D12_OPTIONS,
    D3D12_FEATURE_D3D12_OPTIONS1, D3D12_FEATURE_D3D12_OPTIONS12, D3D12_FEATURE_D3D12_OPTIONS5,
    D3D12_FEATURE_D3D12_OPTIONS7, D3D12_FEATURE_DATA_D3D12_OPTIONS,
    D3D12_FEATURE_DATA_D3D12_OPTIONS1, D3D12_FEATURE_DATA_D3D12_OPTIONS12,
    D3D12_FEATURE_DATA_D3D12_OPTIONS5, D3D12_FEATURE_DATA_D3D12_OPTIONS7,
    D3D12_FEATURE_DATA_FEATURE_LEVELS, D3D12_FEATURE_DATA_SHADER_MODEL,
    D3D12_FEATURE_FEATURE_LEVELS, D3D12_FEATURE_SHADER_MODEL, D3D12_MESH_SHADER_TIER_NOT_SUPPORTED,
    D3D12_RAYTRACING_TIER_NOT_SUPPORTED, D3D_SHADER_MODEL, D3D_SHADER_MODEL_6_0,
    D3D_SHADER_MODEL_6_9,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const mebibyte: u64 = 1024 * 1024;
const display_class_key: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum GpuFamily {
    NvidiaRtx50,
    NvidiaRtx40,
    NvidiaRtx30,
    NvidiaRtx20,
    NvidiaGtx16,
    NvidiaLegacy,
    AmdRdna4,
    AmdRdna3,
    AmdRdna2,
    AmdLegacy,
    IntelArc,
    Integrated,
    Unknown,
}

/// Capabilities reported by the system Direct3D 12 runtime for one adapter.
/// `None` means the runtime or driver did not answer the query, which is
/// different from "unsupported".
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct D3d12Caps {
    pub feature_level: Option<String>,
    pub shader_model: Option<String>,
    pub resource_binding_tier: Option<u8>,
    pub enhanced_barriers: Option<bool>,
    pub wave_lane_min: Option<u32>,
    pub wave_lane_max: Option<u32>,
    pub mesh_shader_tier: Option<u8>,
    pub raytracing_tier: Option<String>,
}

impl D3d12Caps {
    pub fn shader_model_at_least(&self, major: u32, minor: u32) -> Option<bool> {
        let (a, b) = self.shader_model.as_deref()?.split_once('.')?;
        Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?) >= (major, minor))
    }
    pub fn wave32(&self) -> Option<bool> {
        Some(self.wave_lane_min? <= 32 && 32 <= self.wave_lane_max?)
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum GpuSegment {
    Consumer,
    Workstation,
    Datacenter,
    Integrated,
    Virtual,
    Unknown,
}

#[derive(Serialize, Clone, Debug)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    pub family: GpuFamily,
    pub segment: GpuSegment,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_mb: u64,
    pub shared_memory_mb: u64,
    pub dxgi_budget_mb: Option<u64>,
    pub vulkan: Option<String>,
    pub virtualized: bool,
    pub integrated: bool,
    pub direct3d12: bool,
    pub mesh_shaders: bool,
    pub ray_tracing: bool,
    pub caps: D3d12Caps,
    pub upscalers: Vec<String>,
    pub frame_generators: Vec<String>,
    pub driver_version: String,
    pub counter_instance: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct CpuInfo {
    pub name: String,
    pub logical_cores: u32,
    pub physical_cores: u32,
    pub avx2: bool,
    pub avx512: bool,
    /// AVX2, BMI1, BMI2, FMA, F16C, LZCNT and MOVBE: the x86-64-v3 level some runtimes require.
    pub x86_64_v3: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct MemoryInfo {
    pub total_mb: u64,
    pub available_mb: u64,
    pub commit_limit_mb: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct SystemInfo {
    pub os_name: String,
    pub os_build: u32,
    pub laptop: bool,
    pub on_battery: bool,
    pub hybrid_graphics: bool,
    /// SMBIOS manufacturer and product, used only to recognise virtual machines and cloud hosts.
    pub machine: String,
    pub virtual_machine: bool,
    pub cloud_instance: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct HardwareProfile {
    pub gpus: Vec<GpuInfo>,
    pub primary_gpu: Option<GpuInfo>,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub display: DisplayInfo,
    pub system: SystemInfo,
}

fn wide_to_string(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
        .trim()
        .to_string()
}

fn model_number(name: &str, marker: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let start = upper.find(marker)? + marker.len();
    let digits: String = upper[start..]
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(|character| character.is_ascii_digit())
        .collect();
    if digits.len() < 3 {
        return None;
    }
    digits.parse().ok()
}

fn classify_vendor(vendor_id: u32) -> GpuVendor {
    match vendor_id {
        0x10DE => GpuVendor::Nvidia,
        0x1002 | 0x1022 => GpuVendor::Amd,
        0x8086 => GpuVendor::Intel,
        _ => GpuVendor::Other,
    }
}

fn classify_nvidia(name: &str) -> GpuFamily {
    // Workstation model numbers (e.g. RTX PRO 4000) do not identify a GeForce generation.
    let upper = name.to_ascii_uppercase();
    if upper.contains("RTX") && !upper.contains("GEFORCE RTX") {
        return GpuFamily::Unknown;
    }
    if let Some(model) = model_number(name, "RTX") {
        return match model / 1000 {
            5 => GpuFamily::NvidiaRtx50,
            4 => GpuFamily::NvidiaRtx40,
            3 => GpuFamily::NvidiaRtx30,
            2 => GpuFamily::NvidiaRtx20,
            _ => GpuFamily::Unknown,
        };
    }
    match model_number(name, "GTX") {
        Some(model) if model / 100 == 16 => GpuFamily::NvidiaGtx16,
        Some(_) => GpuFamily::NvidiaLegacy,
        None => GpuFamily::Unknown,
    }
}

fn classify_amd(name: &str) -> GpuFamily {
    match model_number(name, "RX").map(|model| model / 1000) {
        Some(9) => GpuFamily::AmdRdna4,
        Some(7) => GpuFamily::AmdRdna3,
        Some(6) => GpuFamily::AmdRdna2,
        Some(_) => GpuFamily::AmdLegacy,
        None => GpuFamily::Unknown,
    }
}

fn classify_family(vendor: GpuVendor, name: &str, integrated: bool) -> GpuFamily {
    if integrated {
        return GpuFamily::Integrated;
    }
    match vendor {
        GpuVendor::Nvidia => classify_nvidia(name),
        GpuVendor::Amd => classify_amd(name),
        GpuVendor::Intel if name.to_ascii_uppercase().contains("ARC") => GpuFamily::IntelArc,
        _ => GpuFamily::Unknown,
    }
}

fn read_driver_version(adapter_name: &str) -> String {
    let Ok(class_key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(display_class_key) else {
        return String::new();
    };
    for subkey_name in class_key.enum_keys().flatten() {
        let Ok(subkey) = class_key.open_subkey(&subkey_name) else {
            continue;
        };
        let description: String = subkey.get_value("DriverDesc").unwrap_or_default();
        if description.trim() != adapter_name {
            continue;
        }
        return subkey.get_value("DriverVersion").unwrap_or_default();
    }
    String::new()
}

fn feature<T: Default>(device: &ID3D12Device, kind: D3D12_FEATURE, mut data: T) -> Option<T> {
    unsafe {
        device.CheckFeatureSupport(
            kind,
            &mut data as *mut T as *mut c_void,
            size_of::<T>() as u32,
        )
    }
    .ok()
    .map(|_| data)
}

fn feature_level_name(level: D3D_FEATURE_LEVEL) -> Option<String> {
    let value = level.0 as u32;
    if value < 0x9000 {
        return None;
    }
    Some(format!("{}_{}", value >> 12, (value >> 8) & 0xF))
}

/// Queries the adapter through the system D3D12 runtime. The runtimes managed by the
/// launcher may ship a newer Agility SDK, so a missing answer here is reported as unknown.
fn query_device_features(adapter: &IDXGIAdapter1) -> D3d12Caps {
    let mut device: Option<ID3D12Device> = None;
    if unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_err() {
        return D3d12Caps::default();
    }
    let Some(device) = device else {
        return D3d12Caps::default();
    };
    let mut caps = D3d12Caps::default();

    let levels = [
        D3D_FEATURE_LEVEL_12_2,
        D3D_FEATURE_LEVEL_12_1,
        D3D_FEATURE_LEVEL_12_0,
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
    ];
    let request = D3D12_FEATURE_DATA_FEATURE_LEVELS {
        NumFeatureLevels: levels.len() as u32,
        pFeatureLevelsRequested: levels.as_ptr(),
        ..Default::default()
    };
    caps.feature_level = feature(&device, D3D12_FEATURE_FEATURE_LEVELS, request)
        .and_then(|data| feature_level_name(data.MaxSupportedFeatureLevel));

    // The runtime rejects shader models it does not know, so walk down from the newest.
    caps.shader_model = (D3D_SHADER_MODEL_6_0.0..=D3D_SHADER_MODEL_6_9.0)
        .rev()
        .find_map(|model| {
            let data = D3D12_FEATURE_DATA_SHADER_MODEL {
                HighestShaderModel: D3D_SHADER_MODEL(model),
            };
            feature(&device, D3D12_FEATURE_SHADER_MODEL, data)
        })
        .map(|data| {
            let model = data.HighestShaderModel.0 as u32;
            format!("{}.{}", model >> 4, model & 0xF)
        });

    if let Some(options) = feature(
        &device,
        D3D12_FEATURE_D3D12_OPTIONS,
        D3D12_FEATURE_DATA_D3D12_OPTIONS::default(),
    ) {
        caps.resource_binding_tier = Some(options.ResourceBindingTier.0 as u8);
    }
    if let Some(options1) = feature(
        &device,
        D3D12_FEATURE_D3D12_OPTIONS1,
        D3D12_FEATURE_DATA_D3D12_OPTIONS1::default(),
    ) {
        if options1.WaveOps.as_bool() {
            caps.wave_lane_min = Some(options1.WaveLaneCountMin);
            caps.wave_lane_max = Some(options1.WaveLaneCountMax);
        }
    }
    caps.enhanced_barriers = feature(
        &device,
        D3D12_FEATURE_D3D12_OPTIONS12,
        D3D12_FEATURE_DATA_D3D12_OPTIONS12::default(),
    )
    .map(|options12| options12.EnhancedBarriersSupported.as_bool());
    caps.mesh_shader_tier = feature(
        &device,
        D3D12_FEATURE_D3D12_OPTIONS7,
        D3D12_FEATURE_DATA_D3D12_OPTIONS7::default(),
    )
    .map(|options7| {
        if options7.MeshShaderTier == D3D12_MESH_SHADER_TIER_NOT_SUPPORTED {
            0
        } else {
            (options7.MeshShaderTier.0 / 10) as u8
        }
    });
    caps.raytracing_tier = feature(
        &device,
        D3D12_FEATURE_D3D12_OPTIONS5,
        D3D12_FEATURE_DATA_D3D12_OPTIONS5::default(),
    )
    .map(|options5| match options5.RaytracingTier {
        D3D12_RAYTRACING_TIER_NOT_SUPPORTED => "0".to_string(),
        tier => format!("{}.{}", tier.0 / 10, tier.0 % 10),
    });
    caps
}

fn segment(vendor: GpuVendor, name: &str, integrated: bool, virtualized: bool) -> GpuSegment {
    let upper = name.to_ascii_uppercase();
    let has = |words: &[&str]| words.iter().any(|word| upper.contains(word));
    if virtualized || has(&["BASIC RENDER", "VIRTUAL", "VMWARE SVGA", "PARALLELS"]) {
        return GpuSegment::Virtual;
    }
    if integrated {
        return GpuSegment::Integrated;
    }
    match vendor {
        GpuVendor::Nvidia if has(&["GEFORCE", "TITAN"]) => GpuSegment::Consumer,
        GpuVendor::Nvidia
            if has(&[
                "TESLA", "GRID", " A10", " A16", " A40", " L4", " L40", " T4", " A100", " H100",
                " H200", " B200",
            ]) =>
        {
            GpuSegment::Datacenter
        }
        GpuVendor::Nvidia
            if has(&["RTX PRO", "QUADRO", "RTX A", " ADA GENERATION", "BLACKWELL"]) =>
        {
            GpuSegment::Workstation
        }
        GpuVendor::Amd if has(&["RADEON PRO V", "INSTINCT"]) => GpuSegment::Datacenter,
        GpuVendor::Amd if has(&["RADEON PRO", "FIREPRO"]) => GpuSegment::Workstation,
        GpuVendor::Amd if has(&["RADEON"]) => GpuSegment::Consumer,
        GpuVendor::Intel if has(&["ARC PRO"]) => GpuSegment::Workstation,
        GpuVendor::Intel if has(&["ARC"]) => GpuSegment::Consumer,
        _ => GpuSegment::Unknown,
    }
}

/// Upscalers the adapter can plausibly run. FSR and XeSS (DP4a path) are shader based;
/// DLSS needs NVIDIA tensor cores, which the RTX name together with DXR support indicates.
fn upscaler_support(vendor: GpuVendor, name: &str, caps: &D3d12Caps) -> Vec<String> {
    let mut list = Vec::new();
    if caps.feature_level.is_none() {
        return list;
    }
    let raytracing = caps
        .raytracing_tier
        .as_deref()
        .is_some_and(|tier| tier != "0");
    if vendor == GpuVendor::Nvidia && name.to_ascii_uppercase().contains("RTX") && raytracing {
        list.push("dlss".to_string());
    }
    list.push("fsr".to_string());
    if caps.shader_model_at_least(6, 4) == Some(true) {
        list.push("xess".to_string());
    }
    list
}

fn frame_generator_support(family: GpuFamily, caps: &D3d12Caps, integrated: bool) -> Vec<String> {
    let mut list = Vec::new();
    if matches!(family, GpuFamily::NvidiaRtx40 | GpuFamily::NvidiaRtx50) {
        list.push("dlss".to_string());
    }
    if !integrated && caps.shader_model_at_least(6, 2) == Some(true) {
        list.push("fsr".to_string());
    }
    list
}

pub(crate) fn system_tool(tool: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let system = Path::new(&std::env::var_os("SystemRoot")?).join("System32");
    let mut cmd = Command::new(system.join(tool));
    crate::frames::clean_env(&mut cmd);
    let mut child = cmd
        .current_dir(system)
        .args(args)
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        out.take(131072).read_to_end(&mut data).ok()?;
        Some(String::from_utf8_lossy(&data).into_owned())
    });
    let start = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(4) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !child.wait().ok()?.success() {
        return None;
    }
    reader.join().ok()?
}

pub fn storage(path: &Path) -> Option<String> {
    let drive = path.to_str()?.chars().next()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    let script=format!("$d=Get-Partition -DriveLetter {drive} -ErrorAction Stop | Get-Disk; (Get-PhysicalDisk | Where-Object DeviceId -eq $d.Number).MediaType");
    let kind = system_tool(
        r"WindowsPowerShell\v1.0\powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )?;
    match kind.trim() {
        "SSD" | "HDD" | "SCM" => Some(kind.trim().into()),
        _ => None,
    }
}

fn vk_info(summary: &str, vendor: u32, device: u32) -> Option<(String, String)> {
    let mut matches = summary.split("\nGPU").filter_map(|block| {
        let get = |key: &str| {
            block
                .lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| v.trim())
        };
        let id = |k| u32::from_str_radix(get(k)?.trim_start_matches("0x"), 16).ok();
        if id("vendorID") != Some(vendor) || id("deviceID") != Some(device) {
            return None;
        }
        let v = get("apiVersion")?;
        if v.len() > 24 || !v.split('.').all(|part| part.parse::<u32>().is_ok()) {
            return None;
        }
        Some((v.to_string(), get("deviceType")?.to_string()))
    });
    let result = matches.next()?;
    if matches.next().is_some() {
        None
    } else {
        Some(result)
    }
}

fn budget(adapter: &IDXGIAdapter1) -> Option<u64> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::{
        IDXGIAdapter3, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
    };
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    let dev = adapter.cast::<IDXGIAdapter3>().ok()?;
    unsafe {
        dev.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
            .ok()?;
    }
    Some(info.Budget.saturating_sub(info.CurrentUsage) / mebibyte)
}

#[test]
fn vk_matches_ids() {
    let row="\nGPU0:\napiVersion = 1.3.5\nvendorID = 0x1002\ndeviceID = 0x73ff\ndeviceType = PHYSICAL_DEVICE_TYPE_DISCRETE_GPU\n";
    assert_eq!(vk_info(row, 0x1002, 0x73ff).unwrap().0, "1.3.5");
    assert!(vk_info(row, 0, 0).is_none());
    assert!(vk_info(&row.repeat(2), 0x1002, 0x73ff).is_none());
}

fn probe_gpus() -> Vec<GpuInfo> {
    let summary = system_tool("vulkaninfo.exe", &["--summary"]).unwrap_or_default();
    let mut gpus = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return gpus;
    };

    let mut index = 0;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
        index += 1;
        let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }

        let name = wide_to_string(&description.Description);

        let vendor = classify_vendor(description.VendorId);
        let vram_mb = description.DedicatedVideoMemory as u64 / mebibyte;
        let integrated = vram_mb < 2048
            || (vendor == GpuVendor::Intel && !name.to_ascii_uppercase().contains("ARC"));
        let vk = vk_info(&summary, description.VendorId, description.DeviceId);
        let kind = vk.as_ref().map(|(_, t)| t.as_str()).unwrap_or_default();
        let integrated = match kind {
            "PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU" => true,
            "PHYSICAL_DEVICE_TYPE_DISCRETE_GPU" => false,
            _ => integrated,
        };
        // 0x1414 is Microsoft (Basic Render Driver, Hyper-V and RemoteFX adapters).
        let virtualized =
            kind == "PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU" || description.VendorId == 0x1414;
        let caps = query_device_features(&adapter);
        let direct3d12 = caps
            .feature_level
            .as_deref()
            .is_some_and(|level| level.starts_with("12_"));
        let mesh_shaders = caps.mesh_shader_tier.is_some_and(|tier| tier > 0);
        let ray_tracing = caps
            .raytracing_tier
            .as_deref()
            .is_some_and(|tier| tier != "0");
        let family = classify_family(vendor, &name, integrated);

        gpus.push(GpuInfo {
            dxgi_budget_mb: budget(&adapter),
            vulkan: vk.map(|(v, _)| v),
            segment: segment(vendor, &name, integrated, virtualized),
            upscalers: upscaler_support(vendor, &name, &caps),
            frame_generators: frame_generator_support(family, &caps, integrated),
            caps,
            virtualized,
            family,
            driver_version: read_driver_version(&name),
            shared_memory_mb: description.SharedSystemMemory as u64 / mebibyte,
            counter_instance: format!(
                "luid_0x{:08X}_0x{:08X}",
                description.AdapterLuid.HighPart as u32, description.AdapterLuid.LowPart
            ),
            vendor_id: description.VendorId,
            device_id: description.DeviceId,
            name,
            vendor,
            vram_mb,
            integrated,
            direct3d12,
            mesh_shaders,
            ray_tracing,
        });
    }
    gpus
}

fn probe_cpu() -> CpuInfo {
    let name: String = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|key| key.get_value("ProcessorNameString"))
        .unwrap_or_default();
    CpuInfo {
        name: name.trim().to_string(),
        logical_cores: num_cpus::get() as u32,
        physical_cores: num_cpus::get_physical() as u32,
        avx2: std::arch::is_x86_feature_detected!("avx2"),
        avx512: std::arch::is_x86_feature_detected!("avx512f"),
        x86_64_v3: std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("bmi1")
            && std::arch::is_x86_feature_detected!("bmi2")
            && std::arch::is_x86_feature_detected!("fma")
            && std::arch::is_x86_feature_detected!("f16c")
            && std::arch::is_x86_feature_detected!("lzcnt")
            && std::arch::is_x86_feature_detected!("movbe"),
    }
}

/// Recognises hypervisors and cloud hosts from the SMBIOS strings Windows copies to the registry.
fn classify_machine(manufacturer: &str, product: &str) -> (bool, bool) {
    let text = format!("{manufacturer} {product}").to_ascii_lowercase();
    let cloud = [
        "amazon ec2",
        "google compute engine",
        "alibaba cloud",
        "oraclecloud",
        "digitalocean",
        "openstack",
        "shadow",
    ]
    .iter()
    .any(|marker| text.contains(marker));
    let virtual_machine = cloud
        || [
            "virtual machine",
            "vmware",
            "virtualbox",
            "qemu",
            "kvm",
            "xen",
            "parallels",
            "bochs",
            "standard pc (",
        ]
        .iter()
        .any(|marker| text.contains(marker));
    (virtual_machine, cloud)
}

#[test]
#[ignore = "prints the local hardware profile"]
fn print_profile() {
    println!("{}", serde_json::to_string_pretty(&probe()).unwrap());
}

#[test]
fn classifies_machines() {
    assert_eq!(classify_machine("Amazon EC2", "g5.xlarge"), (true, true));
    assert_eq!(
        classify_machine("Microsoft Corporation", "Virtual Machine"),
        (true, false)
    );
    assert_eq!(
        classify_machine("ASUSTeK COMPUTER INC.", "ROG STRIX B650E-F"),
        (false, false)
    );
}

fn probe_memory() -> MemoryInfo {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return MemoryInfo {
            total_mb: 0,
            available_mb: 0,
            commit_limit_mb: 0,
        };
    }
    MemoryInfo {
        total_mb: status.ullTotalPhys / mebibyte,
        available_mb: status.ullAvailPhys / mebibyte,
        commit_limit_mb: status.ullTotalPageFile / mebibyte,
    }
}

fn probe_display() -> DisplayInfo {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    if !unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool()
    {
        return DisplayInfo {
            width: 1920,
            height: 1080,
            refresh_hz: 60,
        };
    }
    DisplayInfo {
        width: mode.dmPelsWidth,
        height: mode.dmPelsHeight,
        refresh_hz: mode.dmDisplayFrequency.max(60),
    }
}

fn probe_system(gpus: &[GpuInfo]) -> SystemInfo {
    let version_key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let product_name: String = version_key
        .as_ref()
        .ok()
        .and_then(|key| key.get_value("ProductName").ok())
        .unwrap_or_default();
    let display_version: String = version_key
        .as_ref()
        .ok()
        .and_then(|key| key.get_value("DisplayVersion").ok())
        .unwrap_or_default();
    let build_text: String = version_key
        .as_ref()
        .ok()
        .and_then(|key| key.get_value("CurrentBuildNumber").ok())
        .unwrap_or_default();
    let os_build: u32 = build_text.parse().unwrap_or(0);
    let product_name = if os_build >= 22000 {
        product_name.replace("Windows 10", "Windows 11")
    } else {
        product_name
    };

    let mut power = SYSTEM_POWER_STATUS::default();
    let power_known = unsafe { GetSystemPowerStatus(&mut power) }.is_ok();
    let laptop = power_known && power.BatteryFlag & 128 == 0 && power.BatteryFlag != 255;
    let on_battery = power_known && power.ACLineStatus == 0;
    let bios = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS");
    let bios_value = |name: &str| -> String {
        bios.as_ref()
            .ok()
            .and_then(|key| key.get_value::<String, _>(name).ok())
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect::<String>()
            .trim()
            .to_string()
    };
    let manufacturer = bios_value("SystemManufacturer");
    let product = bios_value("SystemProductName");
    let (virtual_machine, cloud_instance) = classify_machine(&manufacturer, &product);

    SystemInfo {
        machine: format!("{manufacturer} {product}").trim().to_string(),
        virtual_machine: virtual_machine || gpus.iter().any(|gpu| gpu.virtualized),
        cloud_instance,
        os_name: format!("{product_name} {display_version}")
            .trim()
            .to_string(),
        os_build,
        laptop,
        on_battery,
        hybrid_graphics: gpus.iter().any(|gpu| gpu.integrated)
            && gpus.iter().any(|gpu| !gpu.integrated),
    }
}

pub fn free_space_mb(path: &Path) -> u64 {
    let mut free_bytes: u64 = 0;
    let wide_path = HSTRING::from(path.as_os_str());
    if unsafe { GetDiskFreeSpaceExW(&wide_path, Some(&mut free_bytes), None, None) }.is_err() {
        return 0;
    }
    free_bytes / mebibyte
}

pub fn probe() -> HardwareProfile {
    let gpus = probe_gpus();
    let primary_gpu = gpus
        .iter()
        .filter(|gpu| !gpu.integrated)
        // First adapter wins ties: DXGI lists the adapter driving the desktop first, and some
        // drivers enumerate the same card twice with a second LUID that has no counters.
        .rev()
        .max_by_key(|gpu| gpu.vram_mb)
        .or_else(|| gpus.iter().rev().max_by_key(|gpu| gpu.vram_mb))
        .cloned();
    let system = probe_system(&gpus);
    HardwareProfile {
        primary_gpu,
        cpu: probe_cpu(),
        memory: probe_memory(),
        display: probe_display(),
        system,
        gpus,
    }
}
