use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::core::Result;
use windows_numerics::Vector2;

pub struct Vectors {
    pub folder: ID2D1PathGeometry,
    pub puzzle: ID2D1PathGeometry,
}

impl Vectors {
    pub fn new(factory: &ID2D1Factory) -> Result<Self> {
        let p = Vector2::new;
        // Puzzle outline for extensions, centered on a 20 DIP square.
        let puzzle = unsafe {
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let curve = |point1, point2, point3| {
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1,
                    point2,
                    point3,
                })
            };
            sink.BeginFigure(p(2., 4.), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(p(7., 4.));
            curve(p(6., -0.5), p(12., -0.5), p(11., 4.));
            sink.AddLines(&[p(16., 4.), p(16., 9.)]);
            curve(p(20.5, 8.), p(20.5, 14.), p(16., 13.));
            sink.AddLines(&[p(16., 18.), p(11., 18.)]);
            curve(p(12., 13.5), p(6., 13.5), p(7., 18.));
            sink.AddLines(&[p(2., 18.), p(2., 13.)]);
            curve(p(6.5, 14.), p(6.5, 8.), p(2., 9.));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            path
        };
        let folder = unsafe {
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(p(1.5, 4.), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLines(&[p(6., 4.), p(8., 6.), p(14.5, 6.), p(14.5, 13.), p(1.5, 13.)]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            path
        };
        Ok(Self { folder, puzzle })
    }
}
