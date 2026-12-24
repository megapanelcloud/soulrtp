//! Where a random place may lie: a square or circle ring around a centre, or a rectangle, cut to
//! the world border.

use super::random::Random;

/// The furthest block Minecraft allows.
pub const LIMIT: i64 = 29_999_984;
const CIRCLE_DRAWS: u32 = 128;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Square,
    Circle,
    Rectangle,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Square => "square",
            Shape::Circle => "circle",
            Shape::Rectangle => "rectangle",
        }
    }
}

/// A box of block columns, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rect {
    pub min_x: i64,
    pub max_x: i64,
    pub min_z: i64,
    pub max_z: i64,
}

impl Rect {
    #[cfg(test)]
    pub const WORLD: Rect = Rect {
        min_x: -LIMIT,
        max_x: LIMIT,
        min_z: -LIMIT,
        max_z: LIMIT,
    };

    /// The columns inside a border of `size` blocks around a centre, one block away from its
    /// edge.
    #[expect(clippy::cast_possible_truncation, reason = "clamped to the world")]
    pub fn inside_border(center_x: f64, center_z: f64, size: f64) -> Rect {
        let half = (size / 2.0 - 1.0).max(0.0);
        let block = |v: f64| v.clamp(-3.0e7, 3.0e7) as i64;
        Rect {
            min_x: block((center_x - half).ceil()).max(-LIMIT),
            max_x: block((center_x + half - 1.0).floor()).min(LIMIT),
            min_z: block((center_z - half).ceil()).max(-LIMIT),
            max_z: block((center_z + half - 1.0).floor()).min(LIMIT),
        }
    }

    pub fn is_empty(self) -> bool {
        self.min_x > self.max_x || self.min_z > self.max_z
    }

    pub fn overlap(self, other: Rect) -> Rect {
        Rect {
            min_x: self.min_x.max(other.min_x),
            max_x: self.max_x.min(other.max_x),
            min_z: self.min_z.max(other.min_z),
            max_z: self.max_z.min(other.max_z),
        }
    }

    pub fn contains(self, x: i64, z: i64) -> bool {
        (self.min_x..=self.max_x).contains(&x) && (self.min_z..=self.max_z).contains(&z)
    }

    fn area(self) -> u64 {
        if self.is_empty() {
            return 0;
        }
        let width = u64::try_from(self.max_x - self.min_x).unwrap_or(0) + 1;
        let height = u64::try_from(self.max_z - self.min_z).unwrap_or(0) + 1;
        width.saturating_mul(height)
    }

    fn pick(self, random: &mut Random) -> (i64, i64) {
        (
            random.between(self.min_x, self.max_x),
            random.between(self.min_z, self.max_z),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Region {
    pub shape: Shape,
    pub center_x: i64,
    pub center_z: i64,
    /// Nearest distance to the centre (square and circle).
    pub min_radius: i64,
    /// Furthest distance to the centre (square and circle).
    pub max_radius: i64,
    /// The columns allowed at all: the rectangle itself, or the world border.
    pub bounds: Rect,
}

impl Region {
    /// The columns the region can reach.
    fn reach(&self) -> Rect {
        if self.shape == Shape::Rectangle {
            return self.bounds;
        }
        let ring = Rect {
            min_x: self.center_x - self.max_radius,
            max_x: self.center_x + self.max_radius,
            min_z: self.center_z - self.max_radius,
            max_z: self.center_z + self.max_radius,
        };
        ring.overlap(self.bounds)
    }

    pub fn contains(&self, x: i64, z: i64) -> bool {
        if !self.bounds.contains(x, z) {
            return false;
        }
        let (dx, dz) = (
            i128::from(x) - i128::from(self.center_x),
            i128::from(z) - i128::from(self.center_z),
        );
        let (min, max) = (i128::from(self.min_radius), i128::from(self.max_radius));
        match self.shape {
            Shape::Rectangle => true,
            Shape::Square => (min..=max).contains(&dx.abs().max(dz.abs())),
            Shape::Circle => (min * min..=max * max).contains(&(dx * dx + dz * dz)),
        }
    }

    /// A random column of the region, or `None` when it has none.
    pub fn pick(&self, random: &mut Random) -> Option<(i64, i64)> {
        let reach = self.reach();
        if reach.is_empty() {
            return None;
        }
        match self.shape {
            Shape::Rectangle => Some(reach.pick(random)),
            Shape::Square => self.pick_square(reach, random),
            Shape::Circle => self.pick_circle(reach, random),
        }
    }

    /// Picks evenly from the four strips around the inner square.
    fn pick_square(&self, reach: Rect, random: &mut Random) -> Option<(i64, i64)> {
        if self.min_radius <= 0 {
            return Some(reach.pick(random));
        }
        let inner = self.min_radius - 1;
        let (low_x, high_x) = (self.center_x - inner, self.center_x + inner);
        let (low_z, high_z) = (self.center_z - inner, self.center_z + inner);
        let strips = [
            Rect {
                max_x: low_x - 1,
                ..reach
            },
            Rect {
                min_x: high_x + 1,
                ..reach
            },
            Rect {
                min_x: low_x,
                max_x: high_x,
                min_z: reach.min_z,
                max_z: low_z - 1,
            },
            Rect {
                min_x: low_x,
                max_x: high_x,
                min_z: high_z + 1,
                max_z: reach.max_z,
            },
        ]
        .map(|strip| strip.overlap(reach));
        let mut index = random.below(strips.iter().map(|s| s.area()).sum());
        for strip in strips {
            let area = strip.area();
            if index < area {
                return Some(strip.pick(random));
            }
            index -= area;
        }
        None
    }

    /// Draws from the ring; when the border leaves only a corner of it, from that corner.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "distances within the world"
    )]
    fn pick_circle(&self, reach: Rect, random: &mut Random) -> Option<(i64, i64)> {
        let inner = self.min_radius.max(0) as f64;
        let outer = self.max_radius as f64;
        let ring = std::f64::consts::PI * (outer * outer - inner * inner).max(1.0);
        let from_box = (reach.area() as f64) <= ring;
        for _ in 0..CIRCLE_DRAWS {
            let (x, z) = if from_box {
                reach.pick(random)
            } else {
                let radius = (inner * inner + random.unit() * (outer * outer - inner * inner))
                    .max(0.0)
                    .sqrt();
                let angle = random.unit() * std::f64::consts::TAU;
                (
                    self.center_x + (radius * angle.cos()).round() as i64,
                    self.center_z + (radius * angle.sin()).round() as i64,
                )
            };
            if self.contains(x, z) {
                return Some((x, z));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(shape: Shape, min: i64, max: i64) -> Region {
        Region {
            shape,
            center_x: 100,
            center_z: -50,
            min_radius: min,
            max_radius: max,
            bounds: Rect::WORLD,
        }
    }

    fn picks(region: Region) -> Vec<(i64, i64)> {
        let mut random = Random::new(42);
        (0..4000)
            .map(|_| region.pick(&mut random).expect("a column"))
            .collect()
    }

    #[test]
    fn a_square_ring_keeps_out_of_its_middle() {
        for (x, z) in picks(region(Shape::Square, 10, 30)) {
            let distance = (x - 100).abs().max((z + 50).abs());
            assert!((10..=30).contains(&distance), "{x} {z}");
        }
    }

    #[test]
    fn a_square_ring_covers_all_four_sides() {
        let found = picks(region(Shape::Square, 10, 30));
        assert!(found.iter().any(|&(x, _)| x < 90));
        assert!(found.iter().any(|&(x, _)| x > 110));
        assert!(
            found
                .iter()
                .any(|&(x, z)| z < -60 && (90..=110).contains(&x))
        );
        assert!(
            found
                .iter()
                .any(|&(x, z)| z > -40 && (90..=110).contains(&x))
        );
    }

    #[test]
    fn a_circle_ring_keeps_its_distances() {
        for (x, z) in picks(region(Shape::Circle, 20, 40)) {
            let squared = (x - 100).pow(2) + (z + 50).pow(2);
            assert!((400..=1600).contains(&squared), "{x} {z}");
        }
    }

    #[test]
    fn the_border_cuts_the_region() {
        for shape in [Shape::Square, Shape::Circle] {
            let mut cut = region(shape, 10, 1000);
            cut.bounds = Rect::inside_border(0.0, 0.0, 200.0);
            for (x, z) in picks(cut) {
                assert!(x.abs() <= 99 && z.abs() <= 99, "{x} {z}");
            }
        }
    }

    #[test]
    fn a_rectangle_is_used_as_it_is() {
        let mut rect = region(Shape::Rectangle, 0, 0);
        rect.bounds = Rect {
            min_x: 5,
            max_x: 7,
            min_z: 9,
            max_z: 9,
        };
        for (x, z) in picks(rect) {
            assert!((5..=7).contains(&x) && z == 9);
        }
    }

    #[test]
    fn a_region_outside_the_border_has_no_place() {
        let mut outside = region(Shape::Square, 0, 10);
        outside.center_x = 10_000;
        outside.bounds = Rect::inside_border(0.0, 0.0, 200.0);
        assert_eq!(outside.pick(&mut Random::new(1)), None);
        let mut hollow = region(Shape::Circle, 500, 600);
        hollow.center_x = 0;
        hollow.center_z = 0;
        hollow.bounds = Rect::inside_border(0.0, 0.0, 200.0);
        assert_eq!(hollow.pick(&mut Random::new(1)), None);
    }

    #[test]
    fn a_border_keeps_a_block_from_its_edge() {
        let rect = Rect::inside_border(0.5, 0.5, 10.0);
        assert_eq!((rect.min_x, rect.max_x), (-3, 3));
        assert!(Rect::inside_border(0.0, 0.0, 1.0).is_empty());
    }
}
