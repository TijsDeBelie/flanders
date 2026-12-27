//! The shapes that people, their things and much of the scenery are put together from.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::rgb;

/// A small mesh with vertex colours and texture coordinates in metres, built from boxes and
/// lathed shapes as the browser builds its parts (the colour of a part multiplies the person's
/// colour).
#[derive(Default, Clone)]
pub(crate) struct Geo {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn linear(hex: u32) -> [f32; 4] {
    rgb(hex).to_linear().to_f32_array()
}

impl Geo {
    /// A box of this size centred at `at`.
    pub(crate) fn boxed(size: Vec3, hex: u32, at: Vec3) -> Self {
        let mut g = Geo::default();
        let h = size * 0.5;
        let c = linear(hex);
        for (normal, u, v) in [
            (Vec3::X, Vec3::Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::X, Vec3::Z),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::X, Vec3::Y),
        ] {
            let base = g.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = (normal + u * a + v * b) * h + at;
                g.positions.push(p.to_array());
                g.normals.push(normal.to_array());
                g.uvs.push([p.dot(u), -p.dot(v)]);
                g.colours.push(c);
            }
            g.quad(base, base + 1, base + 2, base + 3, normal);
        }
        g
    }

    /// Turns a profile of (radius, height) polylines round the y axis. Each polyline gets its own
    /// smooth normals, so a cylinder's caps keep a sharp edge. The texture wraps round at the
    /// profile's mean radius and runs up with the height (out from the axis on a flat cap).
    pub(crate) fn lathe(profiles: &[&[(f32, f32)]], segments: u32, hex: u32) -> Self {
        let mut g = Geo::default();
        let c = linear(hex);
        let all: Vec<f32> = profiles
            .iter()
            .flat_map(|p| p.iter().map(|q| q.0))
            .collect();
        let around = (all.iter().sum::<f32>() / all.len().max(1) as f32).max(0.02);
        for profile in profiles {
            let base = g.positions.len() as u32;
            let n = profile.len();
            let flat = profile.iter().all(|q| (q.1 - profile[0].1).abs() < 1e-5);
            for s in 0..=segments {
                let a = s as f32 / segments as f32 * std::f32::consts::TAU;
                let (sin, cos) = a.sin_cos();
                for i in 0..n {
                    let (r, y) = profile[i];
                    let prev = profile[i.saturating_sub(1)];
                    let next = profile[(i + 1).min(n - 1)];
                    let (dr, dy) = (next.0 - prev.0, next.1 - prev.1);
                    let along = Vec2::new(dy, -dr).normalize_or(Vec2::Y);
                    g.positions.push([r * sin, y, r * cos]);
                    g.normals
                        .push(Vec3::new(along.x * sin, along.y, along.x * cos).to_array());
                    g.uvs.push([a * around, if flat { r } else { -y }]);
                    g.colours.push(c);
                }
            }
            for s in 0..segments {
                for i in 0..n as u32 - 1 {
                    let a = base + s * n as u32 + i;
                    let b = a + n as u32;
                    let outward =
                        Vec3::from(g.normals[a as usize]) + Vec3::from(g.normals[b as usize + 1]);
                    g.quad(a, b, b + 1, a + 1, outward);
                }
            }
        }
        g
    }

    /// A tapered cylinder (radius on top, at the bottom), centred, with caps.
    pub(crate) fn cylinder(top: f32, bottom: f32, height: f32, segments: u32, hex: u32) -> Self {
        let h = height * 0.5;
        Self::lathe(
            &[
                &[(0.0, -h), (bottom, -h)],
                &[(bottom, -h), (top, h)],
                &[(top, h), (0.0, h)],
            ],
            segments,
            hex,
        )
    }

    pub(crate) fn cone(radius: f32, height: f32, segments: u32, hex: u32) -> Self {
        let h = height * 0.5;
        Self::lathe(
            &[&[(0.0, -h), (radius, -h)], &[(radius, -h), (0.0, h)]],
            segments,
            hex,
        )
    }

    /// A sphere, or with `upto` < π only its cap down to that angle from the top.
    pub(crate) fn dome(radius: f32, segments: u32, rings: u32, upto: f32, hex: u32) -> Self {
        let profile: Vec<(f32, f32)> = (0..=rings)
            .rev()
            .map(|k| {
                let a = k as f32 / rings as f32 * upto;
                (radius * a.sin(), radius * a.cos())
            })
            .collect();
        Self::lathe(&[&profile], segments, hex)
    }

    pub(crate) fn sphere(radius: f32, segments: u32, rings: u32, hex: u32) -> Self {
        Self::dome(radius, segments, rings, std::f32::consts::PI, hex)
    }

    /// Two triangles over this quad, wound to face `outward`.
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32, outward: Vec3) {
        let p = |i: u32| Vec3::from(self.positions[i as usize]);
        let face = (p(b) - p(a)).cross(p(c) - p(a)) + (p(c) - p(a)).cross(p(d) - p(a));
        if face.dot(outward) >= 0.0 {
            self.indices.extend([a, b, c, a, c, d]);
        } else {
            self.indices.extend([a, c, b, a, d, c]);
        }
    }

    pub(crate) fn with(mut self, other: Geo) -> Self {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.uvs.extend(other.uvs);
        self.colours.extend(other.colours);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + base));
        self
    }

    pub(crate) fn moved(mut self, by: Vec3) -> Self {
        for p in &mut self.positions {
            *p = (Vec3::from(*p) + by).to_array();
        }
        self
    }

    pub(crate) fn scaled(mut self, by: Vec3) -> Self {
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            *p = (Vec3::from(*p) * by).to_array();
            *n = (Vec3::from(*n) / by).normalize_or_zero().to_array();
        }
        self
    }

    pub(crate) fn turned(mut self, by: Quat) -> Self {
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            *p = (by * Vec3::from(*p)).to_array();
            *n = (by * Vec3::from(*n)).to_array();
        }
        self
    }

    /// An ellipsoid of these half-sizes, pitched about x, centred at `at` (the browser's
    /// icosahedron `detail` 0, 1 or 2 as a coarser or finer sphere).
    pub(crate) fn ellipsoid(size: Vec3, hex: u32, at: Vec3, pitch: f32, detail: u32) -> Self {
        let (segments, rings) = match detail {
            0 => (6, 4),
            1 => (10, 6),
            _ => (14, 9),
        };
        Self::sphere(1.0, segments, rings, hex)
            .scaled(size)
            .turned(Quat::from_rotation_x(pitch))
            .moved(at)
    }

    /// A five-sided tapering limb from `from` (radius `foot`) to `to` (radius `tip`).
    pub(crate) fn taper(from: Vec3, to: Vec3, foot: f32, tip: f32, hex: u32) -> Self {
        let axis = to - from;
        Self::cylinder(tip, foot, axis.length(), 5, hex)
            .turned(Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y)))
            .moved(from.lerp(to, 0.5))
    }

    /// Recolours the vertices between `base` and `mark` by `amount(position)`, with faint
    /// flecks (the browser's animal `coat`).
    pub(crate) fn coat(mut self, base: u32, mark: u32, amount: impl Fn(Vec3) -> f32) -> Self {
        let (light, dark) = (Vec4::from(linear(base)), Vec4::from(linear(mark)));
        for (p, c) in self.positions.iter().zip(&mut self.colours) {
            let p = Vec3::from(*p);
            let flecks =
                0.94 + 0.06 * (39.0 * p.x + 57.0 * p.y).cos() * (38.0 * p.z - 17.0 * p.y).sin();
            let mixed = light.lerp(dark, amount(p).clamp(0.0, 1.0)) * flecks;
            *c = [mixed.x, mixed.y, mixed.z, 1.0];
        }
        self
    }

    /// Darkens (or lightens) the vertex colours by `f(position)`, as the browser's shadeVertices.
    pub(crate) fn shaded(mut self, f: impl Fn(Vec3) -> f32) -> Self {
        for (p, c) in self.positions.iter().zip(&mut self.colours) {
            let k = f(Vec3::from(*p));
            c[0] *= k;
            c[1] *= k;
            c[2] *= k;
        }
        self
    }

    /// Flat faces: every triangle gets its own corners and one normal.
    pub(crate) fn faceted(self) -> Self {
        let mut g = Geo::default();
        for corners in self.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(self.positions[corners[k] as usize]));
            let normal = (b - a).cross(c - a).normalize_or(Vec3::Y).to_array();
            for &corner in corners {
                g.indices.push(g.positions.len() as u32);
                g.positions.push(self.positions[corner as usize]);
                g.normals.push(normal);
                g.uvs.push(self.uvs[corner as usize]);
                g.colours.push(self.colours[corner as usize]);
            }
        }
        g
    }

    /// Loose triangles in one colour, three corners each.
    pub(crate) fn triangles(corners: &[[Vec3; 3]], hex: u32) -> Self {
        let mut g = Geo::default();
        for triangle in corners {
            let [a, b, c] = *triangle;
            let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
            for corner in triangle {
                g.indices.push(g.positions.len() as u32);
                g.positions.push(corner.to_array());
                g.normals.push(normal.to_array());
                g.uvs.push([corner.x, -corner.y]);
                g.colours.push(linear(hex));
            }
        }
        g
    }

    /// A round bar along these points, this thick at each.
    pub(crate) fn rod(points: &[Vec3], thick: &[f32], segments: u32, hex: u32) -> Self {
        let mut g = Geo::default();
        let c = linear(hex);
        let last = points.len() - 1;
        let way = |i: usize| (points[(i + 1).min(last)] - points[i.saturating_sub(1)]).normalize_or(Vec3::Y);
        let mut side = way(0).any_orthonormal_vector();
        let mut along = 0.0;
        for (i, &at) in points.iter().enumerate() {
            let ahead = way(i);
            side = (side - ahead * side.dot(ahead)).normalize_or(ahead.any_orthonormal_vector());
            let other = ahead.cross(side);
            let r = thick[i.min(thick.len() - 1)];
            if i > 0 {
                along += at.distance(points[i - 1]);
            }
            for s in 0..=segments {
                let (sin, cos) = (s as f32 / segments as f32 * std::f32::consts::TAU).sin_cos();
                let out = side * cos + other * sin;
                g.positions.push((at + out * r).to_array());
                g.normals.push(out.to_array());
                g.uvs.push([s as f32 / segments as f32 * r * std::f32::consts::TAU, along]);
                g.colours.push(c);
            }
        }
        let row = segments + 1;
        for i in 0..last as u32 {
            for s in 0..segments {
                let a = i * row + s;
                let outward = Vec3::from(g.normals[a as usize]) + Vec3::from(g.normals[a as usize + 1]);
                g.quad(a, a + 1, a + row + 1, a + row, outward);
            }
        }
        for (i, end) in [(0, -way(0)), (last, way(last))] {
            let base = g.positions.len() as u32;
            for s in 0..segments {
                let corner = g.positions[i * row as usize + s as usize];
                g.positions.push(corner);
                g.normals.push(end.to_array());
                g.uvs.push([corner[0], corner[2]]);
                g.colours.push(c);
            }
            for s in 1..segments - 1 {
                let p = |k: u32| Vec3::from(g.positions[(base + k) as usize]);
                let turns = (p(s) - p(0)).cross(p(s + 1) - p(0)).dot(end) >= 0.0;
                g.indices.extend(if turns { [base, base + s, base + s + 1] } else { [base, base + s + 1, base + s] });
            }
        }
        g
    }

    /// A blade that goes up: at each height half its width (along x) and half its thickness in the middle (along z).
    pub(crate) fn blade(stations: &[(f32, f32, f32)], hex: u32) -> Self {
        let mut faces = Vec::new();
        let ring = |&(y, wide, thick): &(f32, f32, f32)| {
            [Vec3::new(wide, y, 0.0), Vec3::new(0.0, y, thick), Vec3::new(-wide, y, 0.0), Vec3::new(0.0, y, -thick)]
        };
        for pair in stations.windows(2) {
            let (low, high) = (ring(&pair[0]), ring(&pair[1]));
            for k in 0..4 {
                let next = (k + 1) % 4;
                faces.push([low[k], high[next], high[k]]);
                faces.push([low[k], low[next], high[next]]);
            }
        }
        let foot = ring(&stations[0]);
        faces.push([foot[0], foot[2], foot[1]]);
        faces.push([foot[0], foot[3], foot[2]]);
        Self::triangles(&outwards(faces, stations), hex)
    }

    /// A flat thing in the plane of x and y whose outline goes round these corners, each with half its thickness there.
    pub(crate) fn slab(outline: &[(f32, f32, f32)], hex: u32) -> Self {
        let count = outline.len() as f32;
        let middle = outline.iter().fold(Vec3::ZERO, |sum, &(x, y, t)| sum + Vec3::new(x, y, t)) / count;
        let mut faces = Vec::new();
        for (i, &(x, y, t)) in outline.iter().enumerate() {
            let (nx, ny, nt) = outline[(i + 1) % outline.len()];
            let (a, b) = (Vec3::new(x, y, t), Vec3::new(nx, ny, nt));
            let back = Vec3::new(1.0, 1.0, -1.0);
            faces.push([middle, a, b]);
            faces.push([middle * back, b * back, a * back]);
            if t.max(nt) > 0.002 {
                faces.push([a, a * back, b]);
                faces.push([b, a * back, b * back]);
            }
        }
        // (the front looks along z whichever way round the outline goes)
        let turned = (faces[0][1] - faces[0][0]).cross(faces[0][2] - faces[0][0]).z < 0.0;
        if turned {
            faces.iter_mut().for_each(|face| face.swap(1, 2));
        }
        Self::triangles(&faces, hex)
    }

    /// The same with every corner this much higher.
    pub(crate) fn bent_up(mut self, much: impl Fn(Vec3) -> f32) -> Self {
        for p in &mut self.positions {
            p[1] += much(Vec3::from(*p));
        }
        self
    }

    /// The same in one colour.
    pub(crate) fn recoloured(mut self, hex: u32) -> Self {
        self.colours.fill(linear(hex));
        self
    }

    /// The same, showing only the white part of a picture with somebody's arms.
    pub(crate) fn in_white(mut self) -> Self {
        self.uvs.fill(super::gear::WHITE);
        self
    }

    /// A shape of these corners and triangles.
    pub(crate) fn from_parts(
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        uvs: Vec<[f32; 2]>,
        colours: Vec<[f32; 4]>,
        indices: Vec<u32>,
    ) -> Self {
        Self { positions, normals, uvs, colours, indices }
    }

    /// The same in this colour, as light or dark as it was.
    pub(crate) fn tinted(mut self, hex: u32) -> Self {
        let tint = linear(hex);
        for colour in &mut self.colours {
            *colour = std::array::from_fn(|k| colour[k] * tint[k]);
        }
        self
    }

    /// The same, its texture repeating this many times a metre.
    pub(crate) fn textured(mut self, repeat: f32) -> Self {
        for uv in &mut self.uvs {
            *uv = uv.map(|k| k * repeat);
        }
        self
    }

    /// Texture coordinates in metres.
    pub(crate) fn uvs(&self) -> &[[f32; 2]] {
        &self.uvs
    }

    /// The raw vertices, normals and triangles (for meshes rebuilt every frame from many
    /// copies of one part, as travellers.rs does).
    pub(crate) fn raw(&self) -> (&[[f32; 3]], &[[f32; 3]], &[[f32; 4]], &[u32]) {
        (&self.positions, &self.normals, &self.colours, &self.indices)
    }

    /// The mesh for something that is put together while the game runs: its directions for the normal map are worked
    /// out the quick way.
    pub(crate) fn quick_mesh(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_indices(Indices::U32(self.indices));
        crate::mesh_memory::add_tangents(&mut mesh);
        mesh
    }

    /// The mesh, with tangents for the normal maps.
    pub(crate) fn mesh(self) -> Mesh {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
        .with_inserted_indices(Indices::U32(self.indices));
        match mesh.clone().with_generated_tangents() {
            Ok(mesh) => mesh,
            Err(error) => {
                warn!("Could not work out a figure part's tangents: {error}");
                mesh
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn bounds(&self) -> (Vec3, Vec3) {
        self.positions.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))),
        )
    }
}

/// Turns the faces of a blade so that all look away from its middle line.
fn outwards(mut faces: Vec<[Vec3; 3]>, stations: &[(f32, f32, f32)]) -> Vec<[Vec3; 3]> {
    let low = stations.first().map_or(0.0, |at| at.0);
    for face in &mut faces {
        let [a, b, c] = *face;
        let middle = (a + b + c) / 3.0;
        let flat = Vec3::new(middle.x, 0.0, middle.z);
        let out = if (middle.y - low).abs() < 1e-5 { Vec3::NEG_Y } else { flat };
        if (b - a).cross(c - a).dot(out) < 0.0 {
            face.swap(1, 2);
        }
    }
    faces
}
