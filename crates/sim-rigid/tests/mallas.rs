//! Lo que el visor necesita de mallas, relieves y tendones.

use std::{fs, path::PathBuf};

use glam::Vec3;
use sim_core::{Mesh, RigidBackend, Shape, Variation, WorldView};
use sim_rigid::{Model, Mujoco};

const SCENE: &str = r#"<mujoco>
<asset>
  <mesh name="cuna" vertex="0 0 0  .3 0 0  0 .2 0  0 0 .1"/>
  <mesh name="espejo" vertex="0 0 0  .3 0 0  0 .2 0  0 0 .1" scale="-1 1 1"/>
  <hfield name="loma" nrow="3" ncol="4" size="2 1 .5 .1" elevation="0 0 0 0  0 1 0 0  0 0 0 0"/>
</asset>
<worldbody>
  <geom type="hfield" hfield="loma"/>
  <site name="techo" pos="0 0 2"/>
  <site name="techo2" pos=".5 0 2"/>
  <body pos="0 0 1"><joint name="riel" type="slide" axis="0 0 1" limited="true" range="-1 1"/>
    <geom type="mesh" mesh="cuna" rgba="1 0 0 1"/>
    <geom type="mesh" mesh="espejo" group="3"/>
    <geom type="cylinder" name="rueda" size=".05 .1" euler="90 0 0"/>
    <site name="gancho" pos="0 0 .1"/>
    <site name="lado" pos=".2 0 0"/>
    <site name="otro" pos="-.2 0 .02"/>
  </body>
</worldbody>
<tendon>
  <spatial name="recto" width=".01" rgba="0 1 0 1"><site site="techo"/><site site="gancho"/></spatial>
  <spatial name="polea"><site site="techo"/><site site="gancho"/><pulley divisor="2"/>
    <site site="techo2"/><site site="lado"/></spatial>
  <spatial name="oculto" group="4"><site site="techo"/><site site="lado"/></spatial>
  <fixed name="fijo"><joint joint="riel" coef="1"/></fixed>
  <spatial name="vuelta"><site site="otro"/><geom geom="rueda"/><site site="lado"/></spatial>
</tendon>
<actuator>
  <motor name="recto" tendon="recto"/><motor name="vuelta" tendon="vuelta"/>
</actuator>
</mujoco>"#;

fn open(xml: &str, worlds: usize) -> Mujoco {
    let file = tempfile::Builder::new().suffix(".xml").tempfile().unwrap();
    fs::write(&file, xml).unwrap();
    Mujoco::new(Model::from_file(file.path()).unwrap(), worlds, 1, None).unwrap()
}

/// Volumen encerrado. Es negativo si las caras miran hacia dentro.
fn volume(mesh: &Mesh) -> f32 {
    let corner = |i: u32| Vec3::from(mesh.vertices[i as usize]);
    let six = |t: &[u32; 3]| corner(t[0]).dot(corner(t[1]).cross(corner(t[2])));
    mesh.triangles.iter().map(six).sum::<f32>() / 6.0
}

fn check_normals(mesh: &Mesh) {
    assert_eq!(mesh.vertices.len(), mesh.normals.len());
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| Vec3::from(mesh.vertices[i as usize]));
        let normal: Vec3 = t.iter().map(|&i| Vec3::from(mesh.normals[i as usize])).sum();
        assert!((b - a).cross(c - a).dot(normal) > 0.0, "una cara mira al revés que su normal");
    }
}

#[test]
fn surfaces_match_the_model() {
    let backend = open(SCENE, 1);
    let info = backend.info();
    let shapes: Vec<_> = info.geoms.iter().map(|g| (g.shape, g.visible)).collect();
    let expected = [
        (Shape::Terrain(2), true),
        (Shape::Mesh(0), true),
        (Shape::Mesh(1), false),
        (Shape::Cylinder, true),
    ];
    assert_eq!(shapes, expected);
    // Una esquina de caja: un sexto de sus lados. En el espejo también miran hacia fuera.
    for mesh in &info.meshes[..2] {
        assert!((volume(mesh) - 0.3 * 0.2 * 0.1 / 6.0).abs() < 1e-6, "{}", volume(mesh));
        check_normals(mesh);
    }
    let terrain = &info.meshes[2];
    check_normals(terrain);
    assert_eq!((terrain.vertices.len(), terrain.triangles.len()), (12, 12));
    assert_eq!(terrain.vertices[0], [-2.0, -1.0, 0.0]);
    assert_eq!(terrain.vertices[11], [2.0, 1.0, 0.0]);
    let peak = terrain.vertices[5];
    assert!((Vec3::from(peak) - Vec3::new(-2.0 / 3.0, 0.0, 0.5)).length() < 1e-6, "{peak:?}");
    assert_eq!(info.geoms[0].size, [2.0, 1.0, 0.5]);
}

/// Un hueso y su reflejo, como los de un cuerpo que repite el lado derecho a la izquierda.
#[test]
fn mirrored_bones_look_outwards() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../modelos/huesos");
    let xml = format!(
        r#"<mujoco><compiler meshdir="{}"/><asset><mesh name="a" file="humero.obj"/>
        <mesh name="b" file="humero.obj" scale="1 -1 1"/></asset>
        <worldbody><geom type="mesh" mesh="a"/><geom type="mesh" mesh="b"/></worldbody></mujoco>"#,
        folder.display()
    );
    let backend = open(&xml, 1);
    let [a, b] = &backend.info().meshes[..] else { panic!() };
    assert!((volume(a) / volume(b) - 1.0).abs() < 1e-3, "{} y {}", volume(a), volume(b));
    for mesh in [a, b] {
        check_normals(mesh);
        // Superficie suave: los vértices comparten su normal entre caras vecinas.
        assert!(mesh.vertices.len() * 3 < mesh.triangles.len() * 2, "{}", mesh.vertices.len());
    }
}

/// El relieve que se dibuja tiene que ser el mismo en el que se apoyan los cuerpos.
#[test]
fn bodies_rest_on_the_drawn_terrain() {
    let xml = r#"<mujoco><asset>
      <hfield name="rampa" nrow="2" ncol="2" size="1 1 1 .1" elevation="0 .5 .5 1"/></asset>
      <worldbody><geom type="hfield" hfield="rampa"/>
      <body pos=".3 .2 1.5"><joint type="slide" axis="0 0 1"/><geom size=".05" mass="1"/></body>
      </worldbody></mujoco>"#;
    let mut backend = open(xml, 1);
    let mut view = WorldView::default();
    backend.step(3000).unwrap();
    backend.view(0, &mut view);
    // La altura del triángulo que queda justo debajo.
    let mesh = &backend.info().meshes[0];
    let [x, y, z] = view.positions[1];
    let below = mesh.triangles.iter().find_map(|t| {
        let [a, b, c] = t.map(|i| Vec3::from(mesh.vertices[i as usize]));
        let normal = (b - a).cross(c - a).normalize();
        let point = Vec3::new(x, y, a.z - ((x - a.x) * normal.x + (y - a.y) * normal.y) / normal.z);
        let inside = |p: Vec3, q: Vec3| (q - p).cross(point - p).dot(normal) >= 0.0;
        (inside(a, b) && inside(b, c) && inside(c, a)).then_some(point.z + 0.05 / normal.z)
    });
    let height = below.expect("está sobre el relieve");
    assert!((z - height).abs() < 0.005, "{z} y {height}");
}

#[test]
fn tendons_follow_the_body() {
    let mut backend = open(SCENE, 3);
    backend.reset(5, &Variation { position: 0.2, ..Default::default() }).unwrap();
    let info = backend.info().clone();
    assert_eq!(
        info.tendons.iter().map(|t| t.visible).collect::<Vec<_>>(),
        [true, true, false, true, true]
    );
    assert_eq!((info.tendons[0].radius, info.tendons[0].color), (0.01, [0.0, 1.0, 0.0, 1.0]));

    let lengths = ["recto", "vuelta"].map(|n| info.channel(&format!("musculo/{n}/largo")).unwrap());
    let mut expected = vec![0.0; 6];
    backend.read(&lengths, &mut expected).unwrap();
    let mut view = WorldView::default();
    for world in 0..3 {
        backend.view(world, &mut view);
        let of = |tendon| view.tendons.iter().filter(move |s| s.tendon == tendon);
        let length = |tendon| -> f32 {
            of(tendon).map(|s| Vec3::from(s.ends[0]).distance(s.ends[1].into())).sum()
        };
        assert_eq!([0, 1, 2, 3].map(|t| of(t).count()), [1, 2, 0, 0]);
        // La polea corta el recorrido: no hay un tramo entre sus dos mitades.
        assert!(of(1).all(|s| s.ends[0][2] == 2.0));
        assert!((length(0) - expected[world * 2]).abs() < 1e-5);
        // Al rodear un cilindro, el tramo dibujado es la cuerda del arco.
        let (drawn, real) = (length(4), expected[world * 2 + 1]);
        assert!(of(4).count() == 3 && drawn < real && drawn > real * 0.95, "{drawn} y {real}");
    }
}

#[test]
fn looking_changes_nothing() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../modelos/musculos.xml");
    let run = |look: bool| {
        let mut backend = Mujoco::new(Model::from_file(&path).unwrap(), 2, 1, None).unwrap();
        backend.set_controls(&[0.4; 12]);
        let mut view = WorldView::default();
        for _ in 0..50 {
            backend.step(10).unwrap();
            if look {
                backend.view(1, &mut view);
                assert!(view.tendons.len() >= 6);
            }
        }
        backend.save()
    };
    assert!(run(true) == run(false));
}
