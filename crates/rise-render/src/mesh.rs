use std::fmt;
use std::ops::Sub;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn normalized(self) -> Self {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if len <= 1e-6 {
            Self::new(0.0, 1.0, 0.0)
        } else {
            Self::new(self.x / len, self.y / len, self.z / len)
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_linear_factor(rgba: [f32; 4]) -> Self {
        let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self::new(to_u8(rgba[0]), to_u8(rgba[1]), to_u8(rgba[2]))
    }

    pub fn shaded(self, normal: Vec3, sun: Vec3) -> Self {
        let diffuse = normal.normalized().dot(sun.normalized()).max(0.0);
        let intensity = 0.42 + 0.58 * diffuse;
        let scale = |c: u8| ((f32::from(c) * intensity).clamp(0.0, 255.0)).round() as u8;
        Self::new(scale(self.r), scale(self.g), scale(self.b))
    }

    pub fn to_css(self) -> String {
        format!("rgb({},{},{})", self.r, self.g, self.b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfacePaint {
    Fixed(Rgb),
    TeamColor,
}

impl SurfacePaint {
    pub fn resolve(self, team_tint: Option<Rgb>) -> Rgb {
        match self {
            Self::Fixed(color) => color,
            Self::TeamColor => team_tint.unwrap_or(Rgb::new(200, 200, 200)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    pub verts: [Vec3; 3],
    pub normal: Vec3,
    pub paint: SurfacePaint,
}

impl Triangle {
    pub fn new(a: Vec3, b: Vec3, c: Vec3, paint: SurfacePaint) -> Self {
        let normal = (b - a).cross(c - a).normalized();
        Self {
            verts: [a, b, c],
            normal,
            paint,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub triangles: Vec<Triangle>,
}

pub(crate) fn horizontal_corners(
    [left, right]: [f32; 2],
    y: f32,
    [back, front]: [f32; 2],
) -> [Vec3; 4] {
    [
        Vec3::new(left, y, back),
        Vec3::new(right, y, back),
        Vec3::new(right, y, front),
        Vec3::new(left, y, front),
    ]
}

impl Mesh {
    pub fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, paint: SurfacePaint) {
        self.triangles.push(Triangle::new(a, b, c, paint));
    }

    pub fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, paint: SurfacePaint) {
        self.push_tri(a, b, c, paint);
        self.push_tri(a, c, d, paint);
    }

    pub fn add_box(&mut self, min: Vec3, max: Vec3, paint: SurfacePaint) {
        let base = horizontal_corners([min.x, max.x], min.y, [min.z, max.z]);
        let [p000, p100, p101, p001] = base;
        let [p010, p110, p111, p011] = base.map(|p| Vec3 { y: max.y, ..p });

        self.push_quad(p010, p011, p111, p110, paint);
        self.push_quad(p001, p101, p111, p011, paint);
        self.push_quad(p100, p110, p111, p101, paint);
        self.push_quad(p000, p001, p011, p010, paint);
        self.push_quad(p000, p010, p110, p100, paint);
    }

    pub fn add_pyramid(&mut self, base: Vec3, half_w: f32, height: f32, paint: SurfacePaint) {
        let apex = Vec3::new(base.x, base.y + height, base.z);
        let [p0, p1, p2, p3] = horizontal_corners(
            [base.x - half_w, base.x + half_w],
            base.y,
            [base.z - half_w, base.z + half_w],
        );

        self.push_tri(p0, apex, p1, paint);
        self.push_tri(p1, apex, p2, paint);
        self.push_tri(p2, apex, p3, paint);
        self.push_tri(p3, apex, p0, paint);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshError {
    Parse(String),
    Empty,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(e) => write!(f, "invalid glb mesh: {e}"),
            Self::Empty => f.write_str("glb contained no drawable triangles"),
        }
    }
}

pub fn load_glb(bytes: &[u8]) -> Result<Mesh, MeshError> {
    let glb = gltf::Glb::from_slice(bytes).map_err(|e| MeshError::Parse(e.to_string()))?;
    let doc = gltf::Gltf::from_slice(bytes).map_err(|e| MeshError::Parse(e.to_string()))?;
    let bin = glb.bin.as_deref().unwrap_or(&[]);

    let mut mesh = Mesh::default();
    for g_mesh in doc.meshes() {
        for prim in g_mesh.primitives() {
            append_primitive(&mut mesh, &prim, bin);
        }
    }
    if mesh.triangles.is_empty() {
        return Err(MeshError::Empty);
    }
    Ok(mesh)
}

fn append_primitive(out: &mut Mesh, prim: &gltf::Primitive<'_>, bin: &[u8]) {
    let reader = prim.reader(|_| Some(bin));
    let Some(positions_iter) = reader.read_positions() else {
        return;
    };
    let positions: Vec<Vec3> = positions_iter
        .map(|p| Vec3::new(p[0], p[1], p[2]))
        .collect();
    let paint = SurfacePaint::Fixed(Rgb::from_linear_factor(
        prim.material().pbr_metallic_roughness().base_color_factor(),
    ));

    if let Some(indices) = reader.read_indices() {
        let idx: Vec<usize> = indices.into_u32().map(|i| i as usize).collect();
        for &[i0, i1, i2] in idx.as_chunks::<3>().0 {
            if let (Some(&a), Some(&b), Some(&c)) =
                (positions.get(i0), positions.get(i1), positions.get(i2))
            {
                out.push_tri(a, b, c, paint);
            }
        }
    } else {
        for &[a, b, c] in positions.as_chunks::<3>().0 {
            out.push_tri(a, b, c, paint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exterior_walls_and_roofs_receive_light_from_outside() {
        let paint = SurfacePaint::TeamColor;
        let inside = Vec3::new(0.0, 0.25, 0.0);
        let mut walls = Mesh::default();
        walls.add_box(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 1.0, 1.0), paint);
        let mut roof = Mesh::default();
        roof.add_pyramid(Vec3::default(), 1.0, 1.0, paint);
        for mesh in [walls, roof] {
            for face in mesh.triangles {
                assert!(face.normal.dot(face.verts[0] - inside) > 0.0);
            }
        }
    }

    #[test]
    fn load_glb_rejects_corrupt_bytes() {
        let err = load_glb(b"not a glb").unwrap_err();
        assert!(matches!(err, MeshError::Parse(_)));
    }

    #[test]
    fn load_glb_parses_single_triangle_glb() {
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mut bin = Vec::new();
        for v in verts {
            for f in v {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}]}}"#,
            bin.len(),
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let mesh = load_glb(&glb).expect("valid minimal glb should parse");
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.triangles[0].verts[1], Vec3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn shading_darkens_faces_pointing_away_from_sun() {
        let sun = Vec3::new(0.4, 1.0, 0.3);
        let lit = Rgb::new(200, 100, 100).shaded(Vec3::new(0.0, 1.0, 0.0), sun);
        let dark = Rgb::new(200, 100, 100).shaded(Vec3::new(0.0, -1.0, 0.0), sun);
        assert!(lit.r > dark.r);
    }
}
