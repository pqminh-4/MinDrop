use crate::fonts::{MONO_MEDIUM, UI_MEDIUM, UI_SEMIBOLD};
use crate::theme::{badge_pill_style, glass_card_style, to_iced, StudioTheme};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::{container, text, Canvas, Space};
use iced::{Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};

pub fn h_divider<'a, Message: 'a>(t: StudioTheme) -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(t.border_hairline)),
            ..Default::default()
        })
        .into()
}

pub fn v_divider<'a, Message: 'a>(t: StudioTheme, height: f32) -> Element<'a, Message> {
    container(Space::new().width(1).height(height))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(t.border_hairline)),
            ..Default::default()
        })
        .into()
}

pub fn keycap<'a, Message: 'a>(t: StudioTheme, label: &'a str) -> Element<'a, Message> {
    container(text(label).font(MONO_MEDIUM).size(10.5).color(t.text_secondary))
        .padding(Padding::from([2, 7]))
        .style(badge_pill_style(t.surface_inset, t.border_hairline, t.text_secondary))
        .into()
}

pub fn glass_card<'a, Message: 'a>(
    t: StudioTheme,
    padding: u16,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(content)
        .padding(padding)
        .style(glass_card_style(t))
        .into()
}

pub fn metric_tile<'a, Message: 'a>(
    t: StudioTheme,
    value: impl text::IntoFragment<'a>,
    label: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    container(
        iced::widget::column![
            text(value).font(MONO_MEDIUM).size(18.0).color(t.accent_text),
            text(label).font(UI_MEDIUM).size(11.0).color(t.text_secondary),
        ]
        .spacing(2),
    )
    .padding(Padding::from([10, 14]))
    .style(glass_card_style(t))
    .into()
}

/// 120 FPS Iced Canvas widget rendering a 32-segment byte ribbon (MinDownloader / MinPack AEAD strip).
#[derive(Debug, Clone)]
pub struct SegmentRibbonProgram {
    pub theme: StudioTheme,
    pub segments: Vec<f32>,
}

impl<Message> canvas::Program<Message> for SegmentRibbonProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = self.segments.len().max(1);
        let gap = 3.0;
        let seg_w = ((bounds.width - gap * (count as f32 - 1.0)) / count as f32).max(2.0);
        let h = bounds.height.max(10.0);

        for (idx, fill) in self.segments.iter().enumerate() {
            let x = idx as f32 * (seg_w + gap);
            let track = Path::rounded_rectangle(
                Point::new(x, 0.0),
                Size::new(seg_w, h),
                3.0.into(),
            );
            frame.fill(&track, self.theme.surface_inset);

            let clamped = fill.clamp(0.0, 1.0);
            if clamped > 0.01 {
                let fill_h = (h * clamped).max(3.0);
                let bar = Path::rounded_rectangle(
                    Point::new(x, h - fill_h),
                    Size::new(seg_w, fill_h),
                    3.0.into(),
                );
                let col = if idx % 3 == 0 {
                    self.theme.accent_to
                } else {
                    self.theme.accent_from
                };
                frame.fill(&bar, col);
            }
        }
        vec![frame.into_geometry()]
    }
}

pub fn segment_ribbon<'a, Message: 'a>(
    theme: StudioTheme,
    segments: Vec<f32>,
    height: f32,
) -> Element<'a, Message> {
    Canvas::new(SegmentRibbonProgram { theme, segments })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

/// GPU Canvas widget rendering a Radial Sunburst / Tick Dial (MinClean / MinPack / Min2FA ring).
#[derive(Debug, Clone)]
pub struct RadialSunburstProgram {
    pub theme: StudioTheme,
    pub slices: Vec<(f32, Color)>,
    pub ticks: usize,
}

impl<Message> canvas::Program<Message> for RadialSunburstProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = bounds.width.min(bounds.height) * 0.42;

        // Outer subtle tick marks
        for i in 0..self.ticks {
            let angle = (i as f32 / self.ticks as f32) * std::f32::consts::TAU;
            let inner = radius + 6.0;
            let outer = radius + if i % 5 == 0 { 11.0 } else { 8.0 };
            let p1 = Point::new(center.x + angle.cos() * inner, center.y + angle.sin() * inner);
            let p2 = Point::new(center.x + angle.cos() * outer, center.y + angle.sin() * outer);
            let tick = Path::line(p1, p2);
            frame.stroke(
                &tick,
                Stroke::default()
                    .with_color(Color {
                        a: if i % 5 == 0 { 0.45 } else { 0.18 },
                        ..self.theme.text_secondary
                    })
                    .with_width(1.2),
            );
        }

        // Arc segments
        let mut start = -std::f32::consts::FRAC_PI_2;
        for (fraction, color) in &self.slices {
            let sweep = fraction.clamp(0.0, 1.0) * std::f32::consts::TAU;
            if sweep <= 0.02 {
                continue;
            }
            let arc = Path::new(|b| {
                b.arc(canvas::path::Arc {
                    center,
                    radius: radius * 0.78,
                    start_angle: iced::Radians(start),
                    end_angle: iced::Radians(start + sweep - 0.04),
                });
            });
            frame.stroke(
                &arc,
                Stroke::default()
                    .with_color(*color)
                    .with_width(14.0)
                    .with_line_cap(canvas::LineCap::Round),
            );
            start += sweep;
        }

        // Center hub ring
        let hub = Path::circle(center, radius * 0.42);
        frame.fill(&hub, self.theme.surface_inset);
        frame.stroke(
            &hub,
            Stroke::default()
                .with_color(self.theme.border_hairline)
                .with_width(1.2),
        );

        vec![frame.into_geometry()]
    }
}

pub fn radial_sunburst<'a, Message: 'a>(
    theme: StudioTheme,
    slices: Vec<(f32, Color)>,
    size: f32,
) -> Element<'a, Message> {
    Canvas::new(RadialSunburstProgram {
        theme,
        slices,
        ticks: 60,
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

/// Audio / Throughput Sparkline & Spectrum Canvas widget.
#[derive(Debug, Clone)]
pub struct SparklineProgram {
    pub theme: StudioTheme,
    pub values: Vec<f32>,
}

impl<Message> canvas::Program<Message> for SparklineProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        if self.values.len() < 2 {
            return vec![frame.into_geometry()];
        }
        let step_x = bounds.width / (self.values.len() - 1) as f32;
        let line = Path::new(|b| {
            for (i, v) in self.values.iter().enumerate() {
                let x = i as f32 * step_x;
                let y = bounds.height - (v.clamp(0.05, 0.98) * bounds.height);
                if i == 0 {
                    b.move_to(Point::new(x, y));
                } else {
                    b.line_to(Point::new(x, y));
                }
            }
        });
        frame.stroke(
            &line,
            Stroke::default()
                .with_color(self.theme.accent_from)
                .with_width(2.2)
                .with_line_cap(canvas::LineCap::Round)
                .with_line_join(canvas::LineJoin::Round),
        );
        let _ = to_iced(self.theme.palette.accent_to);
        vec![frame.into_geometry()]
    }
}

pub fn sparkline<'a, Message: 'a>(
    theme: StudioTheme,
    values: Vec<f32>,
    height: f32,
) -> Element<'a, Message> {
    Canvas::new(SparklineProgram { theme, values })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

pub fn section_heading<'a, Message: 'a>(
    t: StudioTheme,
    title: &'a str,
) -> Element<'a, Message> {
    text(title).font(UI_SEMIBOLD).size(12.5).color(t.text_secondary).into()
}
