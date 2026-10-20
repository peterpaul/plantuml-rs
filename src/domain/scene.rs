use crate::{Diagnostic, DiagnosticCode, Limits};
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Debug)]
pub struct TextStyle {
    pub size: f64,
    pub family: String,
    pub color: String,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 14.0,
            family: "Liberation Sans".into(),
            color: "#0f172a".into(),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct TextMetrics {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
}
#[derive(Debug)]
pub enum Primitive {
    Rect {
        bounds: Bounds,
        fill: String,
        role: String,
    },
    RoundedRect {
        bounds: Bounds,
        fill: String,
        role: String,
        radius: f64,
    },
    Ellipse {
        bounds: Bounds,
        fill: String,
    },
    Polyline {
        points: Vec<Point>,
        dashed: bool,
    },
    Polygon {
        points: Vec<Point>,
        fill: String,
    },
    Text {
        position: Point,
        text: String,
        style: TextStyle,
        metrics: TextMetrics,
    },
}
impl Primitive {
    pub fn bounds(&self) -> Bounds {
        match self {
            Self::Rect { bounds, .. }
            | Self::Ellipse { bounds, .. }
            | Self::RoundedRect { bounds, .. } => *bounds,
            Self::Polyline { points, .. } | Self::Polygon { points, .. } => {
                let x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
                let y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
                let right = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
                let bottom = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
                Bounds {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                }
            }
            Self::Text {
                position, metrics, ..
            } => Bounds {
                x: position.x,
                y: position.y - metrics.ascent,
                width: metrics.width,
                height: metrics.ascent + metrics.descent,
            },
        }
    }
}
#[derive(Debug)]
pub struct Scene {
    primitives: Vec<Primitive>,
    bounds: Bounds,
    limits: Limits,
    presentation: crate::Presentation,
}
impl Scene {
    pub fn presentation(&self) -> &crate::Presentation {
        &self.presentation
    }
    pub(crate) fn node(&mut self, bounds: Bounds, role: &str) -> Result<(), Diagnostic> {
        let fill = self.presentation.node_fill.clone();
        self.rect(bounds, &fill, role)
    }
    pub fn primitives(&self) -> &[Primitive] {
        &self.primitives
    }
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }
    pub(crate) fn new(limits: &Limits, presentation: &crate::Presentation) -> Self {
        Self {
            primitives: Vec::new(),
            bounds: Bounds {
                x: 0.0,
                y: 0.0,
                width: 40.0,
                height: 40.0,
            },
            limits: limits.clone(),
            presentation: presentation.clone(),
        }
    }
    pub(crate) fn push(&mut self, p: Primitive) -> Result<(), Diagnostic> {
        let b = p.bounds();
        let right = b.x + b.width + 24.0;
        let bottom = b.y + b.height + 24.0;
        if ![b.x, b.y, b.width, b.height, right, bottom]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
            || right > self.limits.dimension
            || bottom > self.limits.dimension
            || self.primitives.len() >= self.limits.primitives
        {
            return Err(Diagnostic::new(
                DiagnosticCode::ResourceLimit,
                "scene bounds or primitive limit exceeded",
            ));
        }
        self.bounds.width = self.bounds.width.max(right);
        self.bounds.height = self.bounds.height.max(bottom);
        self.primitives.push(p);
        Ok(())
    }
    pub(crate) fn line(&mut self, points: Vec<Point>, dashed: bool) -> Result<(), Diagnostic> {
        self.push(Primitive::Polyline { points, dashed })
    }
    pub(crate) fn rect(
        &mut self,
        bounds: Bounds,
        fill: &str,
        role: &str,
    ) -> Result<(), Diagnostic> {
        self.push(Primitive::Rect {
            bounds,
            fill: fill.into(),
            role: role.into(),
        })
    }
}
pub(crate) fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}
