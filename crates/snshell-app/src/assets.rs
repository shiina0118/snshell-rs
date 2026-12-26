use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

include!(concat!(env!("OUT_DIR"), "/bundled_icons.rs"));

/// Lightweight compile-time SVG asset bundle for GPUI Kit components & SnShell-RS icons
/// (avoids `rust-embed` proc-macro stack pressure on `x86_64-pc-windows-gnu`).
#[derive(Clone, Copy, Debug, Default)]
pub struct SnShellAssets;

impl AssetSource for SnShellAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }
        if let Ok(ix) = BUNDLED_ICONS.binary_search_by_key(&path, |(k, _)| *k) {
            return Ok(Some(Cow::Borrowed(BUNDLED_ICONS[ix].1)));
        }
        Ok(None)
    }

    fn list(&self, prefix: &str) -> Result<Vec<SharedString>> {
        Ok(BUNDLED_ICONS
            .iter()
            .filter_map(|(k, _)| k.starts_with(prefix).then(|| SharedString::from(*k)))
            .collect())
    }
}
