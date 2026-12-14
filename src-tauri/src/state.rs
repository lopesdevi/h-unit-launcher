use crate::hardware::{self, HardwareProfile};
use crate::library::GameEntry;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct LauncherState {
    pub games: Vec<GameEntry>,
    #[serde(default)]
    pub tools: crate::packages::Tools,
    #[serde(default)]
    pub studios: std::collections::BTreeMap<String, crate::studio::Studio>,
    #[serde(default)]
    pub runtimes: crate::components::RuntimeState,
    /// Graphics settings per game and launch profile for the bound compatibility runtime.
    #[serde(default)]
    pub graphics: std::collections::BTreeMap<String, crate::presets::GameGraphics>,
}

#[derive(Serialize, Clone, Debug)]
pub struct RunningGame {
    pub entry_id: String,
    pub process_id: u32,
    pub started_at: u64,
}

pub struct StateManager {
    base_directory: PathBuf,
    pub operations: Mutex<()>,
    damaged: bool,
    state: Mutex<LauncherState>,
    hardware: Mutex<HardwareProfile>,
    running: Mutex<Option<RunningGame>>,
    stop_requested: Mutex<bool>,
}

impl StateManager {
    pub fn new(base_directory: PathBuf) -> Self {
        let file = base_directory.join("launcher.json");
        let parsed = fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        let damaged = parsed.is_none() && file.try_exists().unwrap_or(true);
        let state = parsed.unwrap_or_default();
        Self {
            base_directory,
            operations: Mutex::new(()),
            damaged,
            state: Mutex::new(state),
            hardware: Mutex::new(hardware::probe()),
            running: Mutex::new(None),
            stop_requested: Mutex::new(false),
        }
    }

    pub fn snapshot(&self) -> LauncherState {
        self.state
            .lock()
            .map(|state| state.clone())
            .unwrap_or_default()
    }

    pub fn update<T>(
        &self,
        change: impl FnOnce(&mut LauncherState) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.damaged {
            return Err("Biblioteca ilegível. Arquivo original preservado. Recupere launcher.json antes de editar.".into());
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Estado do launcher indisponível.".to_string())?;
        let mut next = state.clone();
        let result = change(&mut next)?;
        let text = serde_json::to_string_pretty(&next).map_err(|error| error.to_string())?;
        let temporary = self.base_directory.join("launcher.json.tmp");
        fs::write(&temporary, text).map_err(|error| error.to_string())?;
        fs::rename(&temporary, self.base_directory.join("launcher.json"))
            .map_err(|error| error.to_string())?;
        *state = next;
        Ok(result)
    }

    pub fn game(&self, entry_id: &str) -> Result<GameEntry, String> {
        self.snapshot()
            .games
            .into_iter()
            .find(|game| game.id == entry_id)
            .ok_or_else(|| "Jogo não encontrado na biblioteca.".to_string())
    }

    pub fn hardware(&self) -> HardwareProfile {
        self.hardware
            .lock()
            .map(|hardware| hardware.clone())
            .unwrap_or_else(|_| hardware::probe())
    }

    pub fn refresh_hardware(&self) -> HardwareProfile {
        let fresh = hardware::probe();
        if let Ok(mut hardware) = self.hardware.lock() {
            *hardware = fresh.clone();
        }
        fresh
    }

    pub fn running(&self) -> Option<RunningGame> {
        self.running.lock().ok().and_then(|running| running.clone())
    }

    pub fn set_running(&self, value: Option<RunningGame>) {
        if let Ok(mut running) = self.running.lock() {
            *running = value;
        }
    }

    pub fn request_stop(&self) {
        if let Ok(mut stop_requested) = self.stop_requested.lock() {
            *stop_requested = true;
        }
    }

    pub fn take_stop_request(&self) -> bool {
        self.stop_requested
            .lock()
            .map(|mut stop_requested| std::mem::take(&mut *stop_requested))
            .unwrap_or(false)
    }

    pub fn base_directory(&self) -> &Path {
        &self.base_directory
    }

    pub fn executables(&self) -> Vec<PathBuf> {
        self.snapshot()
            .games
            .iter()
            .map(|game| PathBuf::from(&game.executable))
            .collect()
    }
}
