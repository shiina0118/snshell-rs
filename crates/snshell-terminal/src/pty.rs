use std::{
    io::{Read, Write},
    sync::{Arc, Mutex},
    thread,
};

use alacritty_terminal::term::Config as AlacrittyTermConfig;
use anyhow::Result;
use portable_pty::{Child, CommandBuilder, MasterPty, NativePtySystem, PtySize, PtySystem};
use serde::{Deserialize, Serialize};

use crate::vte_engine::SharedTerminalState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocalShellFlavor {
    PowerShell,
    Cmd,
    Wsl,
}

impl LocalShellFlavor {
    pub fn program(self) -> &'static str {
        match self {
            Self::PowerShell => "powershell.exe",
            Self::Cmd => "cmd.exe",
            Self::Wsl => "wsl.exe",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PowerShell => "PowerShell",
            Self::Cmd => "CMD",
            Self::Wsl => "WSL",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TerminalViewportGeometry {
    pub cols: u16,
    pub rows: u16,
    pub cell_width_px: u16,
    pub cell_height_px: u16,
    pub scrollback_lines: usize,
}

impl Default for TerminalViewportGeometry {
    fn default() -> Self {
        Self {
            cols: 118,
            rows: 32,
            cell_width_px: 8,
            cell_height_px: 20,
            scrollback_lines: 10_000,
        }
    }
}

impl TerminalViewportGeometry {
    pub fn to_pty_size(self) -> PtySize {
        PtySize {
            rows: self.rows,
            cols: self.cols,
            pixel_width: self.cols.saturating_mul(self.cell_width_px),
            pixel_height: self.rows.saturating_mul(self.cell_height_px),
        }
    }

    pub fn build_alacritty_config(self) -> AlacrittyTermConfig {
        AlacrittyTermConfig {
            scrolling_history: self.scrollback_lines,
            ..AlacrittyTermConfig::default()
        }
    }
}

/// Real Windows ConPTY / Unix PTY process handle streaming directly into `SharedTerminalState`.
pub struct LiveLocalPtySession {
    pub shared: Arc<SharedTerminalState>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

impl LiveLocalPtySession {
    pub fn spawn(flavor: LocalShellFlavor, cols: u16, rows: u16) -> Result<Self> {
        let pty_system = NativePtySystem::default();
        let geom = TerminalViewportGeometry {
            cols,
            rows,
            ..Default::default()
        };
        let pair = pty_system.openpty(geom.to_pty_size())?;

        let mut cmd = CommandBuilder::new(flavor.program());
        if flavor == LocalShellFlavor::PowerShell {
            cmd.arg("-NoLogo");
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if let Ok(cwd) = std::env::current_dir() {
            cmd.cwd(cwd);
        }

        let child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader()?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer()?));
        let shared = SharedTerminalState::new(cols, rows);

        let thread_shared = shared.clone();
        let thread_writer = writer.clone();
        thread::Builder::new()
            .name("snshell-local-pty-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => {
                            thread_shared
                                .exited
                                .store(true, std::sync::atomic::Ordering::Release);
                            thread_shared.bump_revision();
                            break;
                        }
                        Ok(n) => {
                            let replies = thread_shared.ingest(&buf[..n]);
                            if !replies.is_empty()
                                && let Ok(mut w) = thread_writer.lock()
                            {
                                for rep in replies {
                                    let _ = w.write_all(rep.as_bytes());
                                }
                                let _ = w.flush();
                            }
                        }
                        Err(_) => {
                            thread_shared
                                .exited
                                .store(true, std::sync::atomic::Ordering::Release);
                            thread_shared.bump_revision();
                            break;
                        }
                    }
                }
            })?;

        Ok(Self {
            shared,
            master: Mutex::new(pair.master),
            writer,
            child: Mutex::new(child),
        })
    }

    pub fn write_input(&self, bytes: &[u8]) {
        if let Ok(mut eng) = self.shared.engine.lock() {
            eng.scroll_to_bottom();
        }
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let cols = cols.max(20);
        let rows = rows.max(5);
        if let Ok(mut eng) = self.shared.engine.lock() {
            if eng.dimensions() == (cols, rows) {
                return;
            }
            eng.resize(cols, rows);
        }
        let geom = TerminalViewportGeometry {
            cols,
            rows,
            ..Default::default()
        };
        if let Ok(master) = self.master.lock() {
            let _ = master.resize(geom.to_pty_size());
        }
        self.shared.bump_revision();
    }
}

impl Drop for LiveLocalPtySession {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}
