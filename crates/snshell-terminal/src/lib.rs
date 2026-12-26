pub mod buffer;
pub mod pty;
pub mod vte_engine;

pub use buffer::{
    CommandExecutionEffect, TerminalLine, TerminalLineTone, TerminalSessionBuffer,
};
pub use pty::{LiveLocalPtySession, LocalShellFlavor, TerminalViewportGeometry};
pub use vte_engine::{
    RenderedRow, SharedTerminalState, StyledSpan, TerminalRenderSnapshot, VteTerminalEngine,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vte_engine_parses_ansi_colors_and_cursor() {
        let mut engine = VteTerminalEngine::new(80, 24, 1_000);
        let (_replies, exited) = engine.feed_bytes(b"\x1b[1;32mREADY\x1b[0m \x1b]2;root@node:/etc/nginx\x07");
        assert!(!exited);

        let snap = engine.snapshot(true);
        assert_eq!(snap.detected_cwd.as_deref(), Some("/etc/nginx"));
        assert!(!snap.rows[0].spans.is_empty());
        assert!(snap.rows[0].spans[0].text.starts_with("READY"));
        assert!(snap.rows[0].spans[0].bold);
    }

    #[test]
    fn builds_alacritty_and_pty_geometry() {
        let geom = TerminalViewportGeometry::default();
        let pty_size = geom.to_pty_size();
        assert_eq!(pty_size.cols, 118);
        assert_eq!(pty_size.rows, 32);
        let _term_cfg = geom.build_alacritty_config();
    }
}
