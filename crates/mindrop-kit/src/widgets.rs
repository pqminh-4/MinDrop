//! Reusable editorial widgets for MinDrop (section headings, metric tiles, sparklines, dividers).

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, gradient};
use iced::widget::{column, container, text, Space};
use iced::{Background, Color, Element, Length, Padding, Point, Rectangle, Renderer, Theme};

use crate::fonts::{MONO_BOLD, UI_MEDIUM};
use crate::theme::{inset_box_style, StudioTheme};

pub fn h_divider<'a, M: 'a>(t: StudioTheme) -> Element<'a, M> {
    container(Space::new().height(1))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.border_hairline)),
            ..Default::default()
        })
        .into()
}

pub fn section_heading<'a, M: 'a>(t: StudioTheme, title: impl Into<String>) -> Element<'a, M> {
    text(title.into())
        .font(MONO_BOLD)
        .size(10.5)
        .color(t.text_muted)
        .into()
}

pub fn metric_tile<'a, M: 'a>(
    t: StudioTheme,
    value: impl Into<String>,
    label: impl Into<String>,
) -> Element<'a, M> {
    container(
        column![
            text(value.into())
                .font(MONO_BOLD)
                .size(15.5)
                .color(t.text_primary),
            text(label.into())
                .font(UI_MEDIUM)
                .size(10.5)
                .color(t.text_muted),
        ]
        .spacing(3),
    )
    .width(Length::Fill)
    .padding(Padding::from([10, 12]))
    .style(inset_box_style(t))
    .into()
}

struct SparklineCanvas {
    theme: StudioTheme,
    values: Vec<f32>,
}

impl<M> canvas::Program<M> for SparklineCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 2.0 || self.values.is_empty() {
            return vec![frame.into_geometry()];
        }

        // Subtle baseline & midpoint guides
        let guide = Color {
            a: 0.45,
            ..self.theme.border_hairline
        };
        let mid_y = h * 0.5;
        frame.stroke(
            &Path::line(Point::new(0.0, mid_y), Point::new(w, mid_y)),
            Stroke::default().with_color(guide).with_width(1.0),
        );

        let max_v = self
            .values
            .iter()
            .copied()
            .fold(0.1_f32, f32::max);
        let count = self.values.len();
        let step = if count > 1 {
            w / (count - 1) as f32
        } else {
            w
        };

        let pts: Vec<Point> = self
            .values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let norm = (v / max_v).clamp(0.0, 1.0);
                let x = i as f32 * step;
                let y = h - 4.0 - norm * (h - 8.0);
                Point::new(x, y)
            })
            .collect();

        if pts.len() >= 2 {
            let area = Path::new(|b| {
                b.move_to(Point::new(pts[0].x, h));
                for p in &pts {
                    b.line_to(*p);
                }
                b.line_to(Point::new(pts[pts.len() - 1].x, h));
                b.close();
            });
            let area_grad = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, h))
                .add_stop(0.0, Color { a: 0.22, ..self.theme.accent_from })
                .add_stop(1.0, Color { a: 0.01, ..self.theme.accent_to });
            frame.fill(&area, area_grad);

            let line = Path::new(|b| {
                b.move_to(pts[0]);
                for p in &pts[1..] {
                    b.line_to(*p);
                }
            });
            frame.stroke(
                &line,
                Stroke::default()
                    .with_color(self.theme.accent_from)
                    .with_width(1.8),
            );
        }

        vec![frame.into_geometry()]
    }
}

pub fn sparkline<'a, M: 'a>(
    theme: StudioTheme,
    values: Vec<f32>,
    height: f32,
) -> Element<'a, M> {
    Canvas::new(SparklineCanvas { theme, values })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}
