//! Boards, beams and blocks of stone joined into one shape with a texture on it: the bridges, the
//! rafts and what besiegers build. A hundred boxes of their own would cost a hundred times the
//! work to draw, and show no grain.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::figure::Geo;

/// The painted wood and stone repeat every two metres.
const REPEAT: f32 = 0.5;

/// Sawn timber, and the older and darker wood of frames, as tints of the painted wood.
pub(crate) const SAWN: [f32; 3] = [0.94, 0.75, 0.55];
pub(crate) const FRAME: [f32; 3] = [0.62, 0.47, 0.34];
pub(crate) const STONE: [f32; 3] = [0.92, 0.90, 0.88];

#[derive(Default)]
pub(crate) struct Joinery {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
    boards: u32,
}

impl Joinery {
    pub(crate) fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// A board or beam: the grain runs along it, and no two are quite alike.
    pub(crate) fn board(&mut self, place: Transform, size: Vec3, tint: [f32; 3]) {
        self.boards += 1;
        let own = (self.boards as f32 * 0.618_034).fract();
        let long = if size.x >= size.y && size.x >= size.z {
            0
        } else {
            usize::from(size.z > size.y) + 1
        };
        let shade = 0.84 + 0.26 * (own * 7.0).fract();
        self.solid(place, size, tint.map(|c| c * shade), |point, across| {
            let (mut u, mut v) = ((across + 1) % 3, (across + 2) % 3);
            if u == long || (v != long && size[u] > size[v]) {
                (u, v) = (v, u);
            }
            [(point[u] + own * 9.0) * REPEAT, (point[v] + own * 23.0) * REPEAT]
        });
    }

    /// The same between two points.
    pub(crate) fn beam(&mut self, from: Vec3, to: Vec3, thick: f32, tint: [f32; 3]) {
        let way = to - from;
        let place = Transform::from_translation(from.midpoint(to))
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y)));
        self.board(place, Vec3::new(thick, way.length(), thick), tint);
    }

    /// A block of masonry; the courses run on from one block into the next.
    pub(crate) fn block(&mut self, place: Transform, size: Vec3, tint: [f32; 3]) {
        let start = place.rotation.inverse() * place.translation;
        self.solid(place, size, tint, |point, across| {
            let at = start + point;
            match across {
                0 => [at.z * REPEAT, -at.y * REPEAT],
                1 => [at.x * REPEAT, at.z * REPEAT],
                _ => [at.x * REPEAT, -at.y * REPEAT],
            }
        });
    }

    /// A turned or round piece, in metres.
    pub(crate) fn round(&mut self, piece: &Geo, place: Transform, tint: [f32; 3]) {
        let (positions, normals, _, indices) = piece.raw();
        let first = self.positions.len() as u32;
        self.positions.extend(positions.iter().map(|&at| place.transform_point(at.into()).to_array()));
        self.normals.extend(normals.iter().map(|&n| (place.rotation * Vec3::from(n)).to_array()));
        self.uvs.extend(piece.uvs().iter().map(|uv| uv.map(|k| k * REPEAT)));
        self.colours.extend(std::iter::repeat_n([tint[0], tint[1], tint[2], 1.0], positions.len()));
        self.indices.extend(indices.iter().map(|i| i + first));
    }

    /// Adds all of another piece of work here.
    pub(crate) fn join(&mut self, other: Self, place: Transform) {
        let first = self.positions.len() as u32;
        self.positions.extend(other.positions.iter().map(|&at| place.transform_point(at.into()).to_array()));
        self.normals.extend(other.normals.iter().map(|&n| (place.rotation * Vec3::from(n)).to_array()));
        self.uvs.extend(other.uvs);
        self.colours.extend(other.colours);
        self.indices.extend(other.indices.iter().map(|i| i + first));
        self.boards += other.boards;
    }

    /// A box; `uv` gives the place on the texture of a point of it, on the face across this axis.
    fn solid(
        &mut self,
        place: Transform,
        size: Vec3,
        tint: [f32; 3],
        uv: impl Fn(Vec3, usize) -> [f32; 2],
    ) {
        for across in 0..3 {
            for side in [-1.0, 1.0] {
                let first = self.positions.len() as u32;
                let normal = Vec3::AXES[across] * side;
                let (a, b) = (Vec3::AXES[(across + 1) % 3], Vec3::AXES[(across + 2) % 3] * side);
                for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let point = (normal + a * s + b * t) * size * 0.5;
                    self.positions.push(place.transform_point(point).to_array());
                    self.normals.push((place.rotation * normal).to_array());
                    self.uvs.push(uv(point, across));
                    self.colours.push([tint[0], tint[1], tint[2], 1.0]);
                }
                self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            }
        }
    }

    pub(crate) fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_indices(Indices::U32(self.indices));
        crate::mesh_memory::add_tangents(&mut mesh);
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directions_along_the_grain_are_those_of_the_engine() {
        let mut wood = Joinery::default();
        for (turn, size) in [(0.7, Vec3::new(3.0, 0.1, 0.4)), (2.0, Vec3::new(0.3, 4.0, 0.2)), (4.0, Vec3::new(0.2, 0.1, 2.0))] {
            wood.board(Transform::from_xyz(5.0, turn, -2.0).with_rotation(Quat::from_rotation_y(turn)), size, SAWN);
        }
        let mesh = wood.mesh();
        let of = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(tangents)) => tangents.iter().map(|part| Vec4::from(*part)).collect::<Vec<_>>(),
            _ => panic!("no directions"),
        };
        let mut other = mesh.clone();
        other.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        other.generate_tangents().unwrap();
        for (ours, theirs) in of(&mesh).into_iter().zip(of(&other)) {
            assert!(ours.distance(theirs) < 0.01, "{ours} for {theirs}");
        }
    }

    #[test]
    fn boards_face_outward_and_their_grain_runs_along_them() {
        for size in [Vec3::new(3.0, 0.1, 0.4), Vec3::new(0.3, 4.0, 0.2), Vec3::new(0.2, 0.1, 2.0)] {
            let mut wood = Joinery::default();
            let turned = Transform::from_xyz(5.0, 1.0, -2.0).with_rotation(Quat::from_rotation_y(0.7));
            wood.board(turned, size, SAWN);
            assert_eq!((wood.positions.len(), wood.indices.len()), (24, 36));
            for corner in wood.indices.chunks_exact(3) {
                let at = |i: usize| Vec3::from(wood.positions[corner[i] as usize]);
                let face = (at(1) - at(0)).cross(at(2) - at(0));
                assert!(face.dot(at(0) - turned.translation) > 0.0);
                assert!(face.dot(Vec3::from(wood.normals[corner[0] as usize])) > 0.0);
            }
            // up the texture goes the length of the board: as far as it is long
            let (low, high) = wood.uvs.iter().fold((f32::MAX, f32::MIN), |(low, high), uv| {
                (low.min(uv[1]), high.max(uv[1]))
            });
            assert!((high - low - size.max_element() * REPEAT).abs() < 1e-4, "{size}: {low} {high}");
        }
    }
}
