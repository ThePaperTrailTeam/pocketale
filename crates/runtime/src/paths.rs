//! Paths: the shape of each path, and the motion of an instance on it.

use pocketale_gmdata::path::Path;

/// A path as a list of straight parts, with the length up to each point.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape {
    /// (x, y, speed in percent).
    pub points: Vec<[f64; 3]>,
    /// The length from the start to each point.
    pub dist: Vec<f64>,
    pub closed: bool,
}

impl Shape {
    /// Builds the shape. A smooth path becomes curves between the middles
    /// of its parts, with each point of the path as the control point.
    pub fn of(path: &Path) -> Shape {
        let raw: Vec<[f64; 3]> = path.points.iter().map(|p| [p.x, p.y, p.speed]).collect();
        let mut pts = raw.clone();
        if path.closed && !raw.is_empty() {
            pts.push(raw[0]);
        }
        if path.smooth && raw.len() >= 3 {
            pts = smooth(&raw, path.closed, path.precision.clamp(1, 8));
        }
        let mut dist = Vec::with_capacity(pts.len());
        let mut d = 0.0;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                let q = pts[i - 1];
                d += (p[0] - q[0]).hypot(p[1] - q[1]);
            }
            dist.push(d);
        }
        Shape {
            points: pts,
            dist,
            closed: path.closed,
        }
    }

    pub fn length(&self) -> f64 {
        self.dist.last().copied().unwrap_or(0.0)
    }

    /// The point at a position from 0 (start) to 1 (end).
    pub fn at(&self, pos: f64) -> [f64; 3] {
        let n = self.points.len();
        if n == 0 {
            return [0.0, 0.0, 100.0];
        }
        let len = self.length();
        if n == 1 || len <= 0.0 {
            return self.points[0];
        }
        let target = pos.clamp(0.0, 1.0) * len;
        let i = self.dist.partition_point(|&d| d < target).clamp(1, n - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let seg = self.dist[i] - self.dist[i - 1];
        let t = if seg > 0.0 {
            (target - self.dist[i - 1]) / seg
        } else {
            0.0
        };
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    }
}

fn mid(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ]
}

fn smooth(raw: &[[f64; 3]], closed: bool, precision: u32) -> Vec<[f64; 3]> {
    let n = raw.len();
    let steps = 1usize << precision;
    let mut out = Vec::new();
    let curve = |out: &mut Vec<[f64; 3]>, p0: [f64; 3], c: [f64; 3], p1: [f64; 3]| {
        for k in 0..steps {
            let t = k as f64 / steps as f64;
            let u = 1.0 - t;
            let q = |j: usize| u * u * p0[j] + 2.0 * u * t * c[j] + t * t * p1[j];
            out.push([q(0), q(1), q(2)]);
        }
    };
    if closed {
        for i in 0..n {
            let (prev, cur, next) = (raw[(i + n - 1) % n], raw[i], raw[(i + 1) % n]);
            curve(&mut out, mid(prev, cur), cur, mid(cur, next));
        }
        if let Some(&first) = out.first() {
            out.push(first);
        }
    } else {
        out.push(raw[0]);
        for i in 1..n - 1 {
            let start = if i == 1 {
                raw[0]
            } else {
                mid(raw[i - 1], raw[i])
            };
            let end = if i == n - 2 {
                raw[n - 1]
            } else {
                mid(raw[i], raw[i + 1])
            };
            curve(&mut out, start, raw[i], end);
        }
        out.push(raw[n - 1]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_gmdata::path::PathPoint;

    fn path(points: &[(f64, f64)], smooth: bool, closed: bool) -> Path {
        Path {
            name: "p".into(),
            smooth,
            closed,
            precision: 4,
            points: points
                .iter()
                .map(|&(x, y)| PathPoint { x, y, speed: 100.0 })
                .collect(),
        }
    }

    #[test]
    fn a_straight_path_has_its_length_and_its_middle() {
        let s = Shape::of(&path(
            &[(0.0, 0.0), (30.0, 0.0), (30.0, 10.0)],
            false,
            false,
        ));
        assert_eq!(s.length(), 40.0);
        assert_eq!(s.at(0.5)[..2], [20.0, 0.0]);
        assert_eq!(s.at(1.0)[..2], [30.0, 10.0]);
    }

    #[test]
    fn a_closed_path_comes_back_to_its_start() {
        let s = Shape::of(&path(&[(0.0, 0.0), (10.0, 0.0)], false, true));
        assert_eq!(s.length(), 20.0);
        assert_eq!(s.at(1.0)[..2], [0.0, 0.0]);
    }

    #[test]
    fn a_smooth_path_keeps_its_ends_and_cuts_the_corner() {
        let s = Shape::of(&path(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], true, false));
        assert_eq!(s.at(0.0)[..2], [0.0, 0.0]);
        assert_eq!(s.at(1.0)[..2], [10.0, 10.0]);
        // The curve is shorter than the two straight parts.
        assert!(s.length() < 20.0 && s.length() > 14.0);
    }
}
