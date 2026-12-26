use gpui_kit::{Hsla, hsla};

/// High-contrast WCAG AA/AAA Arc Floating Canvas color palette.
/// Engineered specifically for sharp CJK (`Microsoft YaHei UI`) & monospace (`Consolas`) legibility.
#[derive(Debug, Clone, Copy)]
pub struct ArcPalette {
    pub is_dark: bool,
    /// Outer ambient frame & sidebar surface (`#181D27` dark / `#ECF0F6` light).
    pub shell_bg: Hsla,
    /// Floating rounded terminal canvas (`#0C0F16` dark / `#FFFFFF` light).
    pub canvas_bg: Hsla,
    /// Clearly visible rounded canvas frame ring (`#384459` dark / `#C0CAD8` light).
    pub canvas_ring: Hsla,
    /// Crisp internal hairline (`#283244` dark / `#D6DEE8` light).
    pub subtle_line: Hsla,
    /// Slide-out SFTP drawer & modal card surface (`#141923` dark / `#F8FAFC` light).
    pub drawer_bg: Hsla,
    /// Distinct hover pill surface.
    pub pill_hover: Hsla,
    /// High-visibility selected tab & active host pill (`#263854` dark / `#FFFFFF` light).
    pub pill_active: Hsla,
    /// Active pill border accent so selected state is unmistakable.
    pub pill_active_border: Hsla,
    /// Search input & form field background.
    pub field_bg: Hsla,
    /// Primary text (`#F6F8FC` dark / `#0F172A` light — >15.5:1 contrast).
    pub ink_primary: Hsla,
    /// Group headers, host names, inactive tabs (`#DCE3F0` dark / `#263245` light — >11:1 contrast).
    pub ink_secondary: Hsla,
    /// Auxiliary IPs, status metrics (`#A4B1C6` dark / `#526075` light — >6.5:1 WCAG AA/AAA contrast).
    pub ink_muted: Hsla,
    pub accent: Hsla,
    pub emerald: Hsla,
    pub amber: Hsla,
    pub danger: Hsla,
}

impl ArcPalette {
    pub fn for_theme(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                shell_bg: hsla(0.61, 0.22, 0.125, 1.0),
                canvas_bg: hsla(0.61, 0.28, 0.065, 1.0),
                canvas_ring: hsla(0.60, 0.22, 0.30, 1.0),
                subtle_line: hsla(0.60, 0.20, 0.22, 1.0),
                drawer_bg: hsla(0.61, 0.24, 0.10, 1.0),
                pill_hover: hsla(0.60, 0.20, 0.20, 1.0),
                pill_active: hsla(0.59, 0.38, 0.25, 1.0),
                pill_active_border: hsla(0.58, 0.82, 0.56, 0.65),
                field_bg: hsla(0.61, 0.22, 0.175, 1.0),
                ink_primary: hsla(0.60, 0.35, 0.97, 1.0),
                ink_secondary: hsla(0.60, 0.28, 0.89, 1.0),
                ink_muted: hsla(0.60, 0.20, 0.72, 1.0),
                accent: hsla(0.58, 0.94, 0.68, 1.0),
                emerald: hsla(0.42, 0.80, 0.56, 1.0),
                amber: hsla(0.11, 0.95, 0.64, 1.0),
                danger: hsla(0.99, 0.86, 0.66, 1.0),
            }
        } else {
            Self {
                is_dark: false,
                shell_bg: hsla(0.60, 0.22, 0.935, 1.0),
                canvas_bg: hsla(0.0, 0.0, 1.0, 1.0),
                canvas_ring: hsla(0.60, 0.18, 0.76, 1.0),
                subtle_line: hsla(0.60, 0.18, 0.85, 1.0),
                drawer_bg: hsla(0.60, 0.25, 0.975, 1.0),
                pill_hover: hsla(0.60, 0.20, 0.88, 1.0),
                pill_active: hsla(0.0, 0.0, 1.0, 1.0),
                pill_active_border: hsla(0.59, 0.75, 0.52, 0.55),
                field_bg: hsla(0.0, 0.0, 1.0, 0.96),
                ink_primary: hsla(0.61, 0.42, 0.10, 1.0),
                ink_secondary: hsla(0.61, 0.26, 0.22, 1.0),
                ink_muted: hsla(0.60, 0.16, 0.40, 1.0),
                accent: hsla(0.59, 0.86, 0.46, 1.0),
                emerald: hsla(0.43, 0.78, 0.35, 1.0),
                amber: hsla(0.09, 0.88, 0.44, 1.0),
                danger: hsla(0.99, 0.80, 0.48, 1.0),
            }
        }
    }
}
