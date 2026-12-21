pub mod backdrop;
pub mod chrome;
pub mod dock;
pub mod fonts;
pub mod presets;
pub mod shaders;
pub mod theme;
pub mod widgets;

pub use backdrop::{
    BackdropBlurMode, BackdropStatus, apply_window_backdrop, apply_window_backdrop_with_blur,
    window_clear_color,
};
pub use dock::{
    DockItem, FloatingDockState, SpatialShellProps, bottom_action_dock, left_floating_dock,
    spatial_shell,
};
pub use minstudio_tokens::{
    AppId, DOCK_METRICS, DockMetrics, MinPalette, MoodId, RgbaColor, ThemeMode, VISION_GLASS_SPEC,
    VisionGlassSpec,
};
pub use presets::{
    LayoutPreset, bento_tile, focus_column_stage, focus_dynamic_island, focus_stage_frame,
    tactile_slab, tactile_white_cta, workstation_split_frame,
};
pub use theme::{GlassSettings, StudioTheme};
