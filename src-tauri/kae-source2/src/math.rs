//! Transforms of bones. Matrices are column by column, quaternions x, y, z, w.
use crate::skeleton::BoneTransform;
use std::f32::consts::FRAC_1_SQRT_2;

pub type Mat4 = [f32; 16];
pub type Quat = [f32; 4];
pub type Vec3 = [f32; 3];

pub const IDENTITY: Mat4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

// The game has Z up, glTF has Y up: the world is turned by -90 degrees around X.

pub fn point_to_gltf([x, y, z]: Vec3) -> Vec3 {
    [x, z, -y]
}

/// In exact numbers this is x, z, -y, w. Computed as the turn it is, the last digits come out as the viewer always had them.
pub fn rotation_to_gltf(q: Quat) -> Quat {
    normalized(quat_mul(quat_mul(TURN, normalized(q)), conjugate(TURN)))
}

const TURN: Quat = [-FRAC_1_SQRT_2, 0., 0., FRAC_1_SQRT_2];

/// Rotations of clips. They are computed with fused steps: poses are full of turns by exactly 90 or 180 degrees,
/// where the last digit decides the sign of a quaternion, and the viewer must keep getting the same ones.
pub mod fused {
    use super::{Quat, TURN, conjugate};

    fn dot(a: Quat, b: Quat) -> f32 {
        a[0].mul_add(b[0], a[1].mul_add(b[1], a[2].mul_add(b[2], a[3] * b[3])))
    }

    pub fn normalized(q: Quat) -> Quat {
        let len = dot(q, q).sqrt();
        if len.is_finite() && len > 1e-12 { q.map(|c| c / len) } else { [0., 0., 0., 1.] }
    }

    pub fn quat_mul(a: Quat, b: Quat) -> Quat {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
        [
            aw.mul_add(bx, ax.mul_add(bw, ay * bz - az * by)),
            aw.mul_add(by, (-ax).mul_add(bz, ay * bw + az * bx)),
            aw.mul_add(bz, ax.mul_add(by, az * bw - ay * bx)),
            aw.mul_add(bw, (-ax).mul_add(bx, -ay * by - az * bz)),
        ]
    }

    /// Between two rotations the short way.
    pub fn blend(a: Quat, b: Quat, t: f32) -> Quat {
        let sign = if dot(a, b) < 0.0 { -1.0 } else { 1.0 };
        normalized(std::array::from_fn(|i| (b[i] * sign - a[i]).mul_add(t, a[i])))
    }

    pub fn rotation_to_gltf(q: Quat) -> Quat {
        normalized(quat_mul(quat_mul(TURN, normalized(q)), conjugate(TURN)))
    }
}

pub fn scale_to_gltf([x, y, z]: Vec3) -> Vec3 {
    [x, z, y]
}

pub fn dot<const N: usize>(a: [f32; N], b: [f32; N]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

pub fn length(v: Vec3) -> f32 {
    dot(v, v).sqrt()
}

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}

pub fn scaled(v: Vec3, k: f32) -> Vec3 {
    v.map(|c| c * k)
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The same direction with length 1; nothing for a vector without a direction.
pub fn direction(v: Vec3) -> Option<Vec3> {
    let len = length(v);
    (len.is_finite() && len > 1e-6).then(|| scaled(v, 1.0 / len))
}

pub fn normalized(q: Quat) -> Quat {
    let len = dot(q, q).sqrt();
    if len.is_finite() && len > 1e-12 { q.map(|c| c / len) } else { [0., 0., 0., 1.] }
}

pub fn quat_mul(a: Quat, b: Quat) -> Quat {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

pub fn conjugate([x, y, z, w]: Quat) -> Quat {
    [-x, -y, -z, w]
}

pub fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let u = [q[0], q[1], q[2]];
    let t = scaled(cross(u, v), 2.0);
    add(add(v, scaled(t, q[3])), cross(u, t))
}

/// The shortest turn that brings one direction to another.
pub fn turn_between(from: Vec3, to: Vec3) -> Quat {
    let (Some(a), Some(b)) = (direction(from), direction(to)) else { return [0., 0., 0., 1.] };
    let d = dot(a, b);
    if d < -0.999_999 {
        // opposite: any axis across will do
        let side = if a[0].abs() < 0.9 { [1., 0., 0.] } else { [0., 1., 0.] };
        let axis = direction(cross(a, side)).unwrap_or([0., 0., 1.]);
        return [axis[0], axis[1], axis[2], 0.];
    }
    let c = cross(a, b);
    normalized([c[0], c[1], c[2], 1.0 + d])
}

pub fn mat_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

pub fn compose(t: Vec3, [x, y, z, w]: Quat, s: Vec3) -> Mat4 {
    [
        (1. - 2. * (y * y + z * z)) * s[0],
        (2. * (x * y + z * w)) * s[0],
        (2. * (x * z - y * w)) * s[0],
        0.,
        (2. * (x * y - z * w)) * s[1],
        (1. - 2. * (x * x + z * z)) * s[1],
        (2. * (y * z + x * w)) * s[1],
        0.,
        (2. * (x * z + y * w)) * s[2],
        (2. * (y * z - x * w)) * s[2],
        (1. - 2. * (x * x + y * y)) * s[2],
        0.,
        t[0],
        t[1],
        t[2],
        1.,
    ]
}

pub fn matrix_of(t: &BoneTransform) -> Mat4 {
    compose(t.translation, t.rotation, t.scale)
}

/// Inverse of a transform without perspective; identity when it squeezes space (almost) flat: hidden bones are scaled to nothing.
pub fn inverse(m: &Mat4) -> Mat4 {
    let col = |i: usize| [m[i * 4], m[i * 4 + 1], m[i * 4 + 2]];
    let (a, b, c, t) = (col(0), col(1), col(2), col(3));
    let rows = [cross(b, c), cross(c, a), cross(a, b)];
    let det = a[0] * rows[0][0] + b[0] * rows[1][0] + c[0] * rows[2][0];
    if !det.is_finite() || det.abs() <= f32::EPSILON {
        return IDENTITY;
    }
    let mut out = IDENTITY;
    for (r, row) in rows.iter().enumerate() {
        let row = scaled(*row, 1.0 / det);
        for c in 0..3 {
            out[c * 4 + r] = row[c];
        }
        out[12 + r] = -dot(row, t);
    }
    out
}

/// Moves, turns and scales that make up the matrix.
pub fn decompose(m: &Mat4) -> BoneTransform {
    let col = |i: usize| [m[i * 4], m[i * 4 + 1], m[i * 4 + 2]];
    let mut axes = [col(0), col(1), col(2)];
    let mut scale = axes.map(length);
    if dot(axes[0], cross(axes[1], axes[2])) < 0.0 {
        scale[0] = -scale[0];
    }
    for (a, s) in axes.iter_mut().zip(scale) {
        *a = if s.abs() > 1e-12 { a.map(|c| c / s) } else { [0.; 3] };
    }
    BoneTransform { translation: col(3), rotation: quat_of(&axes), scale }
}

/// The rotation whose axes these are.
pub fn quat_of([x, y, z]: &[Vec3; 3]) -> Quat {
    let trace = x[0] + y[1] + z[2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(y[2] - z[1]) / s, (z[0] - x[2]) / s, (x[1] - y[0]) / s, s / 4.0]
    } else if x[0] > y[1] && x[0] > z[2] {
        let s = (1.0 + x[0] - y[1] - z[2]).sqrt() * 2.0;
        [s / 4.0, (y[0] + x[1]) / s, (z[0] + x[2]) / s, (y[2] - z[1]) / s]
    } else if y[1] > z[2] {
        let s = (1.0 + y[1] - x[0] - z[2]).sqrt() * 2.0;
        [(y[0] + x[1]) / s, s / 4.0, (z[1] + y[2]) / s, (z[0] - x[2]) / s]
    } else {
        let s = (1.0 + z[2] - x[0] - y[1]).sqrt() * 2.0;
        [(z[0] + x[2]) / s, (z[1] + y[2]) / s, s / 4.0, (x[1] - y[0]) / s]
    };
    normalized(q)
}

pub fn position(m: &Mat4) -> Vec3 {
    [m[12], m[13], m[14]]
}
