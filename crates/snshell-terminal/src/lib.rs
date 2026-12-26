pub mod vte_engine;

pub use vte_engine::{
    GridSelectionPoint, RenderedRow, SharedTerminalState, StyledSpan, TerminalRenderSnapshot,
    VteTerminalEngine,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vte_engine_parses_ansi_colors_and_cursor() {
        let mut engine = VteTerminalEngine::new(80, 24, 1_000);
        let (_replies, exited) =
            engine.feed_bytes(b"\x1b[1;32mREADY\x1b[0m \x1b]2;root@node:/etc/nginx\x07");
        assert!(!exited);

        let snap = engine.snapshot(true);
        assert_eq!(snap.detected_cwd.as_deref(), Some("/etc/nginx"));
        assert!(!snap.rows[0].spans.is_empty());
        assert!(snap.rows[0].spans[0].text.starts_with("READY"));
        assert!(snap.rows[0].spans[0].bold);
    }

    #[test]
    fn vte_engine_supports_drag_word_and_wrapped_line_selection() {
        let mut engine = VteTerminalEngine::new(24, 8, 500);
        let _ = engine.feed_bytes(b"ssh root@192.168.1.50:22\r\n");
        let _ = engine.feed_bytes(b"/etc/nginx/nginx.conf\r\n");
        // Feed a line longer than 24 columns so it soft-wraps across row 2 & row 3
        let _ = engine.feed_bytes(b"TOKEN_ABCDEFGHIJKLMNOPQRSTUVWXYZ_012345");

        // Double-click word selection on `root@192.168.1.50:22`
        assert!(engine.select_word_at(0, 10));
        assert!(engine.has_selection());
        assert_eq!(
            engine.selected_text().as_deref(),
            Some("root@192.168.1.50:22")
        );

        // Drag selection across row 0 and row 1
        engine.begin_selection(0, 0);
        assert!(!engine.has_selection());
        engine.extend_selection(1, 9, false);
        assert!(engine.has_selection());
        assert_eq!(
            engine.selected_text().as_deref(),
            Some("ssh root@192.168.1.50:22\n/etc/nginx")
        );

        // Triple-click on soft-wrapped line selects full unwrapped token without spurious newline
        assert!(engine.select_line_at(2));
        assert_eq!(
            engine.selected_text().as_deref(),
            Some("TOKEN_ABCDEFGHIJKLMNOPQRSTUVWXYZ_012345")
        );

        // Resizing clears stale grid selection and updates viewport dimensions
        engine.resize(100, 32);
        assert_eq!(engine.dimensions(), (100, 32));
        assert!(!engine.has_selection());
    }
}
