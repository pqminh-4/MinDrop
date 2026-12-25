//! Calm 2-tone diagonal ambient wash backdrop for MinDrop (Aegean Teal + Sky Slate).
//! Strictly NO neon aurora orbs, NO glowing blobs, NO heavy blur artifacts.

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, gradient};
use iced::{Element, Length, Point, Rectangle, Renderer, Theme};

use crate::theme::{hex, rgba, StudioTheme};

struct AmbientBackdrop {
    theme: StudioTheme,
}

impl<M> canvas::Program<M> for AmbientBackdrop {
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
        let rect = Path::rectangle(Point::ORIGIN, bounds.size());

        if self.theme.palette.mode.is_lite() {
            frame.fill(&rect, self.theme.canvas_base);
            return vec![frame.into_geometry()];
        }

        if self.theme.palette.mode.is_light() {
            // Warm Porcelain + Aegean Mist -> Sky Slate diagonal wash
            let base = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w, h))
                .add_stop(0.0, hex(0xEEF5F7))
                .add_stop(0.48, hex(0xF5F7FA))
                .add_stop(1.0, hex(0xEDF2F8));
            frame.fill(&rect, base);

            let top_tint = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.72, h * 0.55))
                .add_stop(0.0, rgba(0x148299, 0.075))
                .add_stop(1.0, rgba(0x148299, 0.0));
            frame.fill(&rect, top_tint);

            let corner_tint =
                gradient::Linear::new(Point::new(w, h), Point::new(w * 0.35, h * 0.45))
                    .add_stop(0.0, rgba(0x2D6CC7, 0.055))
                    .add_stop(1.0, rgba(0x2D6CC7, 0.0));
            frame.fill(&rect, corner_tint);
        } else {
            // Sequoia Aegean Dark: deep charcoal-slate + gentle 2-tone Aegean Teal & Sky Slate wash
            let base = gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w, h))
                .add_stop(0.0, hex(0x111A20))
                .add_stop(0.50, hex(0x101418))
                .add_stop(1.0, hex(0x111620));
            frame.fill(&rect, base);

            let aegean_wash =
                gradient::Linear::new(Point::new(0.0, 0.0), Point::new(w * 0.68, h * 0.62))
                    .add_stop(0.0, rgba(0x2DB6C8, 0.085))
                    .add_stop(1.0, rgba(0x2DB6C8, 0.0));
            frame.fill(&rect, aegean_wash);

            let sky_wash = gradient::Linear::new(Point::new(w, h), Point::new(w * 0.32, h * 0.38))
                .add_stop(0.0, rgba(0x5C9BE8, 0.070))
                .add_stop(1.0, rgba(0x5C9BE8, 0.0));
            frame.fill(&rect, sky_wash);
        }

        vec![frame.into_geometry()]
    }
}

pub fn aurora_backdrop<'a, M: 'a>(theme: StudioTheme) -> Element<'a, M> {
    Canvas::new(AmbientBackdrop { theme })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
