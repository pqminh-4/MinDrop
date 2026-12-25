//! Embedded typography for MinDrop (Be Vietnam Pro + Inter + JetBrains Mono).

use iced::font::{Family, Weight};
use iced::Font;

pub const UI_REGULAR: Font = Font {
    family: Family::Name("Inter"),
    weight: Weight::Normal,
    ..Font::DEFAULT
};

pub const UI_MEDIUM: Font = Font {
    family: Family::Name("Inter"),
    weight: Weight::Medium,
    ..Font::DEFAULT
};

pub const UI_SEMIBOLD: Font = Font {
    family: Family::Name("Inter"),
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

pub const DISPLAY_SEMIBOLD: Font = Font {
    family: Family::Name("Be Vietnam Pro"),
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

pub const DISPLAY_BOLD: Font = Font {
    family: Family::Name("Be Vietnam Pro"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub const MONO_MEDIUM: Font = Font {
    family: Family::Name("JetBrains Mono"),
    weight: Weight::Medium,
    ..Font::DEFAULT
};

pub const MONO_BOLD: Font = Font {
    family: Family::Name("JetBrains Mono"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub const ALL_FONT_BYTES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-SemiBold.ttf"),
    include_bytes!("../assets/fonts/BeVietnamPro-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
];
