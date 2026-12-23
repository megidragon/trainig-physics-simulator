//! Superficies del modelo, para dibujarlas.

use std::{collections::HashMap, ffi::c_int, mem::MaybeUninit, slice, sync::Arc};

use glam::Vec3;
use sim_core::Mesh;

use crate::ffi;

/// Las mallas del modelo y, a continuación, sus relieves.
pub fn read(model: *const ffi::Model, sizes: &ffi::Sizes) -> Arc<[Mesh]> {
    let meshes = (0..sizes.nmesh).map(|i| mesh(model, i));
    meshes.chain((0..sizes.nhfield).map(|i| relief(&terrain(model, i)))).collect()
}

fn mesh(model: *const ffi::Model, i: c_int) -> Mesh {
    let mut raw = MaybeUninit::uninit();
    // SAFETY: índice dentro de rango, y el puente rellena todos los campos. Los punteros
    // apuntan al modelo, que vive más que esta función.
    let (vertices, normals, faces, face_normals) = unsafe {
        ffi::sb_mesh(model, i, raw.as_mut_ptr());
        let raw = raw.assume_init();
        (
            triples(raw.vertex, raw.vertices),
            triples(raw.normal, raw.normals),
            triples(raw.face, raw.faces),
            triples(raw.face_normal, raw.faces),
        )
    };
    // MuJoCo numera vértices y normales por separado, y la tarjeta gráfica los quiere juntos.
    let mut mesh = Mesh::default();
    let mut known = HashMap::new();
    for (face, (corners, normals_of)) in faces.iter().zip(face_normals).enumerate() {
        // Un estado ajeno podría traer índices inventados.
        let get = |all: &[[f32; 3]], i: c_int| all.get(i as usize).copied().map(Vec3::from);
        let [Some(a), Some(b), Some(c)] = corners.map(|i| get(vertices, i)) else { continue };
        let [Some(na), Some(nb), Some(nc)] = normals_of.map(|i| get(normals, i)) else { continue };
        let flat = (b - a).cross(c - a).normalize_or(Vec3::Z);
        let corner = |k: usize| {
            let (position, normal) = ([a, b, c][k], [na, nb, nc][k]);
            // Con mallas de pocos puntos, MuJoCo a veces da una normal que mira hacia dentro.
            let sound = normal.dot(flat) > 0.0;
            let key = (corners[k], if sound { normals_of[k] } else { -1 - face as c_int });
            *known.entry(key).or_insert_with(|| {
                mesh.vertices.push(position.into());
                mesh.normals.push(if sound { normal } else { flat }.into());
                mesh.vertices.len() as u32 - 1
            })
        };
        mesh.triangles.push([0, 1, 2].map(corner));
    }
    mesh
}

/// Datos de MuJoCo de a tres.
///
/// # Safety
/// `data` apunta a `3 × count` valores que viven tanto como el modelo.
unsafe fn triples<'a, T>(data: *const T, count: c_int) -> &'a [[T; 3]] {
    if count <= 0 || data.is_null() {
        return &[];
    }
    // SAFETY: lo garantiza quien llama.
    unsafe { slice::from_raw_parts(data, count as usize * 3) }.as_chunks::<3>().0
}

fn terrain(model: *const ffi::Model, i: c_int) -> ffi::Terrain {
    let mut raw = MaybeUninit::uninit();
    // SAFETY: índice dentro de rango, y el puente rellena todos los campos.
    unsafe {
        ffi::sb_terrain(model, i, raw.as_mut_ptr());
        raw.assume_init()
    }
}

/// Semilados y altura máxima de un relieve.
pub fn terrain_size(model: *const ffi::Model, i: c_int) -> [f32; 3] {
    terrain(model, i).size.map(|s| s as f32)
}

fn relief(terrain: &ffi::Terrain) -> Mesh {
    let (rows, columns) = (terrain.rows as usize, terrain.columns as usize);
    // SAFETY: MuJoCo guarda una altura por punto de la cuadrícula.
    let data = unsafe { slice::from_raw_parts(terrain.data, rows * columns) };
    grid(rows, columns, terrain.size.map(|s| s as f32), data)
}

/// Una altura por punto, de 0 a 1. Las columnas siguen el eje x y las filas el y.
fn grid(rows: usize, columns: usize, [x, y, top]: [f32; 3], heights: &[f32]) -> Mesh {
    let mut mesh = Mesh::default();
    if rows < 2 || columns < 2 {
        return mesh;
    }
    let point = |row: usize, column: usize| {
        let along = |i: usize, count: usize| 2.0 * i as f32 / (count - 1) as f32 - 1.0;
        let height = heights[row * columns + column] * top;
        Vec3::new(along(column, columns) * x, along(row, rows) * y, height)
    };
    for row in 0..rows {
        for column in 0..columns {
            let across =
                point(row, (column + 1).min(columns - 1)) - point(row, column.saturating_sub(1));
            let ahead =
                point((row + 1).min(rows - 1), column) - point(row.saturating_sub(1), column);
            mesh.vertices.push(point(row, column).into());
            mesh.normals.push(across.cross(ahead).normalize_or(Vec3::Z).into());
            if row + 1 < rows && column + 1 < columns {
                let a = (row * columns + column) as u32;
                let (b, c) = (a + 1, a + columns as u32);
                mesh.triangles.extend([[a, b, c], [b, c + 1, c]]);
            }
        }
    }
    mesh
}
