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
/// Font weight requested for a text run.
///
/// Added before 1.0; exhaustive matches must handle every variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontWeight {
    #[default]
    Regular,
    Bold,
}
/// Font slant requested for a text run.
///
/// Added before 1.0; exhaustive matches must handle every variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
}
/// Effective style used both to measure and to draw a text run.
///
/// `weight` and `style` were added before 1.0. Code that builds a `TextStyle` with a struct
/// literal must set them or use `..TextStyle::default()`. Custom [`crate::TextMeasurer`]s receive
/// them and decide how to measure; [`crate::BundledFont`] picks the matching bundled face.
#[derive(Clone, Debug)]
pub struct TextStyle {
    pub size: f64,
    pub family: String,
    pub color: String,
    pub weight: FontWeight,
    pub style: FontStyle,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 14.0,
            family: "Liberation Sans".into(),
            color: "#0f172a".into(),
            weight: FontWeight::Regular,
            style: FontStyle::Normal,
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
    /// A package frame: `bounds` is the whole frame and `tab` is its name header. The outline
    /// runs round the frame with the top edge open except over the tab, as PlantUML draws it.
    Package {
        bounds: Bounds,
        tab: Bounds,
    },
    Polyline {
        points: Vec<Point>,
        dashed: bool,
    },
    /// A cubic Bézier route. `start` is the first point; each entry in `segments` is one `C`
    /// command's three control points.
    ///
    /// Added before 1.0; exhaustive matches need a new arm.
    Bezier {
        start: Point,
        segments: Vec<[Point; 3]>,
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
            | Self::Package { bounds, .. }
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
            Self::Bezier {
                start, segments, ..
            } => {
                let hull = std::iter::once(*start)
                    .chain(segments.iter().flat_map(|segment| segment.iter().copied()));
                let x = hull.clone().map(|p| p.x).fold(f64::INFINITY, f64::min);
                let y = hull.clone().map(|p| p.y).fold(f64::INFINITY, f64::min);
                let right = hull.clone().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
                let bottom = hull.map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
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
/// Which end of an edge a label or cardinality text belongs to.
///
/// Exhaustive: adding a variant later is a breaking change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EdgeEnd {
    Source,
    Target,
}

/// What a scene primitive belongs to. Analysis metadata only: owners are never written to SVG.
///
/// Indexes are positions in the family's semantic model list for that kind (source order), stable
/// for identical input and options. Added after 1.0 as a `#[non_exhaustive]` enum: downstream
/// matches need a `_` arm. [`Scene::owners`] is the only reader; [`Primitive`] is unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Owner {
    /// Diagram title text.
    Title,
    /// C4 legend.
    Legend,
    /// A node box, its texts, separators, glyphs and lifelines.
    Node(usize),
    /// A package, boundary, composite state, swimlane, or sequence fragment.
    Group(usize),
    /// A note box, its text and its connector.
    Note(usize),
    /// An edge route polyline and its arrowhead, diamond or chevron.
    Edge(usize),
    /// The main label of an edge.
    EdgeLabel(usize),
    /// A sequence `box` frame and its title, by group index.
    ParticipantGroup(usize),
    /// Cardinality or role text at one end of an edge. `node` is the node attached to that end,
    /// or `None` when the end attaches to a group or border.
    EndpointLabel {
        edge: usize,
        end: EdgeEnd,
        node: Option<usize>,
    },
}

#[derive(Debug)]
pub struct Scene {
    primitives: Vec<Primitive>,
    owners: Vec<Option<Owner>>,
    /// Parallel to `primitives`: whether the primitive's x was already centred
    /// by the layout (e.g. the C4 dot-engine title, centred on the jar's layout
    /// frame rather than the final canvas width). `centre_titles` skips these.
    precentred: Vec<bool>,
    current: Option<Owner>,
    /// Whether primitives pushed under `current` are pre-centred.
    current_precentred: bool,
    bounds: Bounds,
    limits: Limits,
    presentation: crate::Presentation,
}
impl Scene {
    pub fn presentation(&self) -> &crate::Presentation {
        &self.presentation
    }

    /// Owner of each primitive, parallel to [`Scene::primitives`] (same length, same index).
    pub fn owners(&self) -> &[Option<Owner>] {
        &self.owners
    }

    /// Owner of the primitive at `index`, or `None` when it is unowned or out of range.
    pub fn owner(&self, index: usize) -> Option<Owner> {
        self.owners.get(index).copied().flatten()
    }

    /// Runs `f` with `owner` as the owner of every primitive it pushes.
    ///
    /// Nesting is allowed and the innermost owner wins. The previous owner is restored whether `f`
    /// succeeds or fails.
    pub(crate) fn with_owner<T>(
        &mut self,
        owner: Owner,
        f: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        let previous = self.current.replace(owner);
        let previous_precentred = std::mem::replace(&mut self.current_precentred, false);
        let result = f(self);
        self.current = previous;
        self.current_precentred = previous_precentred;
        result
    }

    /// Runs `f` with `Owner::Title` as the owner of every primitive it pushes,
    /// marking them pre-centred so [`Scene::centre_titles`] leaves their x
    /// alone. For titles the layout already centred on its own frame (the C4
    /// dot-engine title), whose owner must still be `Owner::Title`.
    #[cfg_attr(
        not(feature = "dot-engine"),
        allow(
            dead_code,
            reason = "only the dot-engine C4 layout uses pre-centred titles"
        )
    )]
    pub(crate) fn with_precentred_title<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        let previous = self.current.replace(Owner::Title);
        let previous_precentred = std::mem::replace(&mut self.current_precentred, true);
        let result = f(self);
        self.current = previous;
        self.current_precentred = previous_precentred;
        result
    }
    /// Moves every title text so that it is centred on the canvas width.
    ///
    /// Titles are drawn before the canvas width is final, so layouts place them at a provisional
    /// x. Only positions change here: the canvas and every other primitive stay as laid out.
    pub(crate) fn centre_titles(&mut self) {
        let width = self.bounds.width;
        for ((primitive, owner), &precentred) in self
            .primitives
            .iter_mut()
            .zip(&self.owners)
            .zip(&self.precentred)
        {
            if precentred {
                continue;
            }
            if let (
                Primitive::Text {
                    position, metrics, ..
                },
                Some(Owner::Title),
            ) = (primitive, owner)
            {
                position.x = (width - metrics.width) / 2.0;
            }
        }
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
            owners: Vec::new(),
            precentred: Vec::new(),
            current: None,
            current_precentred: false,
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
        self.owners.push(self.current);
        self.precentred.push(self.current_precentred);
        Ok(())
    }
    pub(crate) fn line(&mut self, points: Vec<Point>, dashed: bool) -> Result<(), Diagnostic> {
        self.push(Primitive::Polyline { points, dashed })
    }
    pub(crate) fn package(&mut self, bounds: Bounds, tab: Bounds) -> Result<(), Diagnostic> {
        self.push(Primitive::Package { bounds, tab })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Limits, Presentation};

    fn line() -> Primitive {
        Primitive::Polyline {
            points: vec![pt(0.0, 0.0), pt(10.0, 0.0)],
            dashed: false,
        }
    }

    fn fail() -> Diagnostic {
        Diagnostic::new(DiagnosticCode::Syntax, "boom")
    }

    #[test]
    fn owners_parallel_primitives() {
        let mut scene = Scene::new(&Limits::default(), &Presentation::default());
        scene.push(line()).unwrap();
        scene
            .with_owner(Owner::Edge(2), |s| s.push(line()))
            .unwrap();
        scene.push(line()).unwrap();
        assert_eq!(scene.owners(), &[None, Some(Owner::Edge(2)), None][..]);
        assert_eq!(scene.owners().len(), scene.primitives().len());
        assert_eq!(scene.owner(0), None);
        assert_eq!(scene.owner(1), Some(Owner::Edge(2)));
        assert_eq!(scene.owner(9), None);
    }

    #[test]
    fn with_owner_restores_on_error() {
        let mut scene = Scene::new(&Limits::default(), &Presentation::default());
        let failed: Result<(), Diagnostic> = scene.with_owner(Owner::Node(1), |s| {
            s.push(line())?;
            Err(fail())
        });
        assert!(failed.is_err());
        scene.push(line()).unwrap();

        scene
            .with_owner(Owner::Edge(0), |s| {
                let inner: Result<(), Diagnostic> =
                    s.with_owner(Owner::EdgeLabel(1), |_| Err(fail()));
                assert!(inner.is_err());
                s.push(line())?;
                s.with_owner(Owner::Group(3), |s| s.push(line()))?;
                s.push(line())
            })
            .unwrap();

        assert_eq!(
            scene.owners(),
            &[
                Some(Owner::Node(1)),
                None,
                Some(Owner::Edge(0)),
                Some(Owner::Group(3)),
                Some(Owner::Edge(0)),
            ][..]
        );
    }

    #[test]
    fn rejected_push_records_no_owner() {
        let limits = Limits {
            primitives: 1,
            ..Limits::default()
        };
        let mut scene = Scene::new(&limits, &Presentation::default());
        scene.push(line()).unwrap();
        let rejected = scene.with_owner(Owner::Edge(0), |s| s.push(line()));
        assert!(rejected.is_err());
        assert_eq!(scene.primitives().len(), 1);
        assert_eq!(scene.owners(), &[None][..]);
    }

    #[test]
    fn bezier_bounds_cover_control_hull() {
        let bezier = Primitive::Bezier {
            start: pt(2.0, 3.0),
            segments: vec![
                [pt(1.0, 5.0), pt(4.0, -1.0), pt(6.0, 2.0)],
                [pt(8.0, 7.0), pt(3.0, 9.0), pt(5.0, 4.0)],
            ],
            dashed: false,
        };
        // Control hull: x spans [1, 8] and y spans [-1, 9] over start plus every segment point.
        assert_eq!(
            bezier.bounds(),
            Bounds {
                x: 1.0,
                y: -1.0,
                width: 7.0,
                height: 10.0,
            }
        );
    }

    #[test]
    fn bezier_beyond_primitive_limit_is_rejected() {
        let limits = Limits {
            primitives: 1,
            ..Limits::default()
        };
        let mut scene = Scene::new(&limits, &Presentation::default());
        scene.push(line()).unwrap();
        let rejected = scene.push(Primitive::Bezier {
            start: pt(0.0, 0.0),
            segments: vec![[pt(1.0, 1.0), pt(2.0, 2.0), pt(3.0, 3.0)]],
            dashed: false,
        });
        assert!(rejected.is_err());
        assert_eq!(scene.primitives().len(), 1);
    }
}
