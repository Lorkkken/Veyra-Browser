//! Only the normalized absolute commands in the compiled-in sprite are accepted.
//! Never pass website SVG or user-controlled paths to this decoder.
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::core::Result;
use windows_numerics::Vector2;

pub(super) fn geometry(factory: &ID2D1Factory, data: &str) -> Result<ID2D1PathGeometry> {
    let mut tokens = data.split_ascii_whitespace();
    let mut open = false;
    // The factory, open sink and resulting geometry remain on the renderer's STA.
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        while let Some(op) = tokens.next() {
            let mut number = || tokens.next().unwrap().parse::<f32>().unwrap();
            let point = |n: &mut dyn FnMut() -> f32| Vector2::new(n(), n());
            match op {
                "M" => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(point(&mut number), D2D1_FIGURE_BEGIN_HOLLOW);
                    open = true;
                }
                "L" => sink.AddLine(point(&mut number)),
                "C" => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: point(&mut number),
                    point2: point(&mut number),
                    point3: point(&mut number),
                }),
                "A" => sink.AddArc(&D2D1_ARC_SEGMENT {
                    size: D2D_SIZE_F {
                        width: number(),
                        height: number(),
                    },
                    rotationAngle: number(),
                    arcSize: if number() == 1. {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                    sweepDirection: if number() == 1. {
                        D2D1_SWEEP_DIRECTION_CLOCKWISE
                    } else {
                        D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                    },
                    point: point(&mut number),
                }),
                "Z" => {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
                _ => panic!("unsupported command {op} in embedded Lucide sprite"),
            }
        }
        if open {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        sink.Close()?;
        Ok(path)
    }
}
