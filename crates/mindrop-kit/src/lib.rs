//! Self-contained UI kit for MinDrop — macOS Sequoia / Arc Tactile Craft
//! Palette: Aegean Teal (#1E9E99 / #168480) + Sky Slate (#5B89C2)
//! Modes: SequoiaDark (#101518), WarmPorcelain (#F5F7F8), SolidLite (0-Blur).

pub mod chrome;
pub mod fonts;
pub mod shaders;
pub mod theme;
pub mod widgets;

pub use theme::{AppId, PaletteInfo, StudioTheme, ThemeMode};
