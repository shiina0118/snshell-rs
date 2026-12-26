use std::{fs, path::{Path, PathBuf}};

use serde::{Deserialize, Serialize};

use crate::{error::CoreResult, host::HostInventory};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkbenchLayoutConfig {
    pub show_host_sidebar: bool,
    pub show_sftp_panel: bool,
    pub show_quick_commands: bool,
    pub show_bottom_metrics: bool,
    pub monitor_interval_ms: u64,
    pub terminal_font_size: f32,
    #[serde(default = "default_sftp_panel_width")]
    pub sftp_panel_width: f32,
}

fn default_sftp_panel_width() -> f32 {
    320.0
}

impl Default for WorkbenchLayoutConfig {
    fn default() -> Self {
        Self {
            show_host_sidebar: true,
            show_sftp_panel: false,
            show_quick_commands: false,
            show_bottom_metrics: true,
            monitor_interval_ms: 3_000,
            terminal_font_size: 14.0,
            sftp_panel_width: default_sftp_panel_width(),
        }
    }
}

/// Root persisted application configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemePreference,
    pub layout: WorkbenchLayoutConfig,
    pub inventory: HostInventory,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            layout: WorkbenchLayoutConfig::default(),
            inventory: HostInventory::new_clean(),
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        PathBuf::from(".snshell").join("config.json")
    }

    pub fn load_or_default() -> Self {
        let path = Self::default_config_path();
        let mut cfg = Self::load_from_path(&path).unwrap_or_default();
        if cfg.inventory.strip_legacy_demo_entries() {
            let _ = cfg.save_to_path(&path);
        }
        cfg
    }

    pub fn load_from_path(path: &Path) -> CoreResult<Self> {
        let raw = fs::read_to_string(path)?;
        Self::from_json_str(&raw)
    }

    pub fn save_default(&self) -> CoreResult<()> {
        let path = Self::default_config_path();
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> CoreResult<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let json = self.to_pretty_json()?;
        fs::write(path, json)?;
        Ok(())
    }

    pub fn to_pretty_json(&self) -> CoreResult<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json_str(raw: &str) -> CoreResult<Self> {
        Ok(serde_json::from_str(raw)?)
    }
}
