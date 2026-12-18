use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::workspace::{Column, Graph, Tab};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub interval_ms: u64,
    pub confirm_quit: bool,
    pub tree: bool,
    pub tab: Tab,
    pub sort: Column,
    pub descending: bool,
    pub left_open: bool,
    pub left_size: f32,
    pub right_open: bool,
    pub right_size: f32,
    pub bottom_open: bool,
    pub bottom_size: f32,
    pub graphs_open: bool,
    pub graphs_height: f32,
    pub hidden_graphs: Vec<Graph>,
    pub window: Option<[f32; 4]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_ms: 2000,
            confirm_quit: true,
            tree: true,
            tab: Tab::Cpu,
            sort: Column::Cpu,
            descending: true,
            left_open: false,
            left_size: 220.,
            right_open: false,
            right_size: 340.,
            bottom_open: false,
            bottom_size: 220.,
            graphs_open: true,
            graphs_height: 92.,
            hidden_graphs: Vec::new(),
            window: None,
        }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/utop"))
}

pub fn path() -> Option<PathBuf> {
    Some(config_dir()?.join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}
