use gpui_kit::{Hsla, hsla};

/// Pure neutral monochrome (zero blue cast) Arc Floating Canvas palette.
/// Matches shadcn neutral / Vercel / Linear matte-black aesthetics with WCAG AA/AAA legibility.
#[derive(Debug, Clone, Copy)]
pub struct ArcPalette {
    pub is_dark: bool,
    /// Outer ambient frame & sidebar surface (`#121212` dark / `#F4F4F4` light).
    pub shell_bg: Hsla,
    /// Floating rounded terminal canvas (`#090909` pure obsidian dark / `#FFFFFF` light).
    pub canvas_bg: Hsla,
    /// Subtle neutral border around floating canvas & modals (`#2E2E2E` dark / `#D4D4D4` light).
    pub canvas_ring: Hsla,
    /// Internal hairline divider (`#222222` dark / `#E5E5E5` light).
    pub subtle_line: Hsla,
    /// Slide-out SFTP drawer & modal card surface (`#161616` dark / `#FAFAFA` light).
    pub drawer_bg: Hsla,
    /// Neutral hover pill surface (`#202020` dark / `#EBEBEB` light).
    pub pill_hover: Hsla,
    /// Selected tab & active host surface (`#262626` dark / `#FFFFFF` light).
    pub pill_active: Hsla,
    /// Active pill border accent (`#4A4A4A` dark / `#A3A3A3` light).
    pub pill_active_border: Hsla,
    /// Search input & address field background (`#1B1B1B` dark / `#FFFFFF` light).
    pub field_bg: Hsla,
    /// Primary text (`#F5F5F5` dark / `#0A0A0A` light).
    pub ink_primary: Hsla,
    /// Group headers, host names, inactive tabs (`#D4D4D4` dark / `#333333` light).
    pub ink_secondary: Hsla,
    /// Auxiliary IPs, counts, status metadata (`#8C8C8C` dark / `#737373` light).
    pub ink_muted: Hsla,
    /// Monochrome high-contrast highlight (`#E5E5E5` dark / `#171717` light).
    pub accent: Hsla,
    /// Semantic connected / RX / completed green.
    pub emerald: Hsla,
    /// Semantic connecting / warning amber.
    pub amber: Hsla,
    /// Semantic error / delete red.
    pub danger: Hsla,
}

impl ArcPalette {
    pub fn for_theme(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                shell_bg: hsla(0.0, 0.0, 0.071, 1.0),       // #121212
                canvas_bg: hsla(0.0, 0.0, 0.035, 1.0),      // #090909
                canvas_ring: hsla(0.0, 0.0, 0.18, 1.0),     // #2E2E2E
                subtle_line: hsla(0.0, 0.0, 0.135, 1.0),    // #222222
                drawer_bg: hsla(0.0, 0.0, 0.086, 1.0),      // #161616
                pill_hover: hsla(0.0, 0.0, 0.125, 1.0),     // #202020
                pill_active: hsla(0.0, 0.0, 0.155, 1.0),    // #272727
                pill_active_border: hsla(0.0, 0.0, 0.29, 1.0), // #4A4A4A
                field_bg: hsla(0.0, 0.0, 0.105, 1.0),       // #1B1B1B
                ink_primary: hsla(0.0, 0.0, 0.96, 1.0),     // #F5F5F5
                ink_secondary: hsla(0.0, 0.0, 0.83, 1.0),   // #D4D4D4
                ink_muted: hsla(0.0, 0.0, 0.56, 1.0),       // #8F8F8F
                accent: hsla(0.0, 0.0, 0.90, 1.0),          // #E5E5E5
                emerald: hsla(0.42, 0.65, 0.52, 1.0),
                amber: hsla(0.11, 0.90, 0.58, 1.0),
                danger: hsla(0.0, 0.82, 0.64, 1.0),
            }
        } else {
            Self {
                is_dark: false,
                shell_bg: hsla(0.0, 0.0, 0.955, 1.0),       // #F4F4F4
                canvas_bg: hsla(0.0, 0.0, 1.0, 1.0),        // #FFFFFF
                canvas_ring: hsla(0.0, 0.0, 0.83, 1.0),     // #D4D4D4
                subtle_line: hsla(0.0, 0.0, 0.90, 1.0),     // #E5E5E5
                drawer_bg: hsla(0.0, 0.0, 0.98, 1.0),       // #FAFAFA
                pill_hover: hsla(0.0, 0.0, 0.915, 1.0),     // #EAEAEA
                pill_active: hsla(0.0, 0.0, 1.0, 1.0),      // #FFFFFF
                pill_active_border: hsla(0.0, 0.0, 0.68, 1.0), // #ADADAD
                field_bg: hsla(0.0, 0.0, 1.0, 1.0),         // #FFFFFF
                ink_primary: hsla(0.0, 0.0, 0.06, 1.0),     // #0F0F0F
                ink_secondary: hsla(0.0, 0.0, 0.22, 1.0),   // #383838
                ink_muted: hsla(0.0, 0.0, 0.45, 1.0),       // #737373
                accent: hsla(0.0, 0.0, 0.12, 1.0),          // #1F1F1F
                emerald: hsla(0.42, 0.68, 0.36, 1.0),
                amber: hsla(0.09, 0.85, 0.44, 1.0),
                danger: hsla(0.0, 0.76, 0.48, 1.0),
            }
        }
    }
}
