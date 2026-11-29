//! Orbitable, physically scaled relief for a world viewport or an exported height tile.
use eframe::egui::{self, Color32, Rect, Vec2};
use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tethys_engine::mapfile::{self, Header, LayerData};

const MAX_MESH_SIDE: usize = 385;
const MAX_TEXTURE_SIDE: usize = 1025;

/// Both endpoints are included when sampling a smaller grid from a larger one.
fn sample_index(i: usize, count: usize, source_count: usize) -> usize {
    (i * (source_count - 1) + (count - 1) / 2) / (count - 1)
}

/// Natural terrain colours at fixed elevations in metres. Separate land and ocean
/// ramps keep the shoreline visible even when the surrounding relief is low.
fn terrain_colour(height: f32, shade: f32) -> Color32 {
    const OCEAN: &[(f32, [u8; 3])] = &[
        (-6000.0, [14, 41, 73]),
        (-500.0, [37, 97, 125]),
        (0.0, [99, 168, 180]),
    ];
    const LAND: &[(f32, [u8; 3])] = &[
        (0.0, [134, 169, 120]),
        (750.0, [163, 173, 126]),
        (2200.0, [184, 156, 118]),
        (4000.0, [165, 156, 150]),
        (6500.0, [244, 245, 239]),
    ];
    let ramp = if height < 0.0 { OCEAN } else { LAND };
    let upper = ramp
        .partition_point(|(metres, _)| *metres < height)
        .clamp(1, ramp.len() - 1);
    let (lo, a) = ramp[upper - 1];
    let (hi, b) = ramp[upper];
    let t = ((height - lo) / (hi - lo)).clamp(0.0, 1.0);
    let [r, g, b] = std::array::from_fn(|i| {
        let channel = f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t;
        (channel * shade).round() as u8
    });
    Color32::from_rgb(r, g, b)
}

struct ProjectedMesh {
    camera: Camera,
    rect: Rect,
    range: (f32, f32),
    mesh: Arc<egui::Mesh>,
}

pub struct Surface {
    nx: usize,
    nz: usize,
    span: Vec2,
    heights: Vec<f32>,
    image: Arc<egui::ColorImage>,
    texture: OnceLock<egui::TextureHandle>,
    projected: RefCell<Option<ProjectedMesh>>,
    range: (f32, f32),
}

impl Surface {
    pub fn range(&self) -> (f32, f32) {
        self.range
    }

    /// Sample the surface once. A finer shaded texture retains narrow features
    /// between mesh vertices without projecting a million vertices per frame.
    pub fn sample(size: [usize; 2], metres: f64, mut get: impl FnMut(usize, usize) -> f32) -> Self {
        let [w, h] = size;
        let (tw, th) = (w.min(MAX_TEXTURE_SIDE), h.min(MAX_TEXTURE_SIDE));
        let xs: Vec<_> = (0..tw).map(|x| sample_index(x, tw, w)).collect();
        let zs: Vec<_> = (0..th).map(|z| sample_index(z, th, h)).collect();
        let mut samples = Vec::with_capacity(tw * th);
        let mut range = (f32::INFINITY, f32::NEG_INFINITY);
        for &z in &zs {
            for &x in &xs {
                let value = get(x, z);
                range = (range.0.min(value), range.1.max(value));
                samples.push(value);
            }
        }

        let mut colours = Vec::with_capacity(samples.len());
        for z in 0..th {
            let (up, down) = (z.saturating_sub(1), (z + 1).min(th - 1));
            let dz = (zs[down] - zs[up]) as f32 * metres as f32;
            for x in 0..tw {
                let (left, right) = (x.saturating_sub(1), (x + 1).min(tw - 1));
                let dx = (xs[right] - xs[left]) as f32 * metres as f32;
                let sx = (samples[z * tw + right] - samples[z * tw + left]) / dx;
                let sz = (samples[down * tw + x] - samples[up * tw + x]) / dz;
                let light = ((0.75 + 0.45 * sx + 0.48 * sz) / (1.0 + sx * sx + sz * sz).sqrt())
                    .clamp(0.0, 1.0);
                colours.push(terrain_colour(samples[z * tw + x], 0.58 + 0.42 * light));
            }
        }

        let (nx, nz) = (tw.min(MAX_MESH_SIDE), th.min(MAX_MESH_SIDE));
        let mut heights = Vec::with_capacity(nx * nz);
        for z in 0..nz {
            let row = sample_index(z, nz, th) * tw;
            for x in 0..nx {
                heights.push(samples[row + sample_index(x, nx, tw)]);
            }
        }
        Self {
            nx,
            nz,
            heights,
            range,
            span: egui::vec2((w - 1) as f32, (h - 1) as f32) * metres as f32,
            image: Arc::new(egui::ColorImage::new([tw, th], colours)),
            texture: OnceLock::new(),
            projected: RefCell::new(None),
        }
    }

    fn paint(&self, camera: &Camera, painter: &egui::Painter, rect: Rect, range: (f32, f32)) {
        let mut cached = self.projected.borrow_mut();
        if let Some(projection) = cached.as_ref()
            && projection.camera == *camera
            && projection.rect == rect
            && projection.range == range
        {
            painter.add(Arc::clone(&projection.mesh));
            return;
        }
        let texture = self.texture.get_or_init(|| {
            painter.ctx().load_texture(
                "shaded elevation",
                Arc::clone(&self.image),
                egui::TextureOptions::LINEAR,
            )
        });
        let mut mesh = camera.mesh(rect, self, range);
        mesh.texture_id = texture.id();
        let mesh = Arc::new(mesh);
        painter.add(Arc::clone(&mesh));
        *cached = Some(ProjectedMesh {
            camera: *camera,
            rect,
            range,
            mesh,
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    exaggeration: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -0.55,
            pitch: 0.72,
            zoom: 1.0,
            exaggeration: 5.0,
        }
    }
}

impl Camera {
    pub fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::Slider::new(&mut self.exaggeration, 1.0..=25.0)
                    .logarithmic(true)
                    .suffix("×")
                    .text("Vertical scale"),
            );
            if ui.button("Fit terrain").clicked() {
                *self = Self {
                    exaggeration: self.exaggeration,
                    ..Self::default()
                };
            }
            ui.weak("Drag to orbit · scroll to zoom");
        });
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        surface: &Surface,
        other: Option<&Surface>,
        range: (f32, f32),
    ) {
        let (lo, hi) = if other.is_some() {
            range
        } else {
            surface.range
        };
        ui.label(format!(
            "{:.1} × {:.1} km    ·    Sampled elevation {:.0} to {:.0} m",
            surface.span.x / 1000.0,
            surface.span.y / 1000.0,
            lo,
            hi
        ));
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::drag());
        let rect = response.rect;
        if response.dragged() {
            let delta = response.drag_delta();
            self.yaw += delta.x * 0.009;
            self.pitch = (self.pitch + delta.y * 0.008).clamp(0.10, std::f32::consts::FRAC_PI_2);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            self.zoom = (self.zoom * (scroll * 0.003).exp()).clamp(0.25, 12.0);
        }
        painter.rect_filled(rect, 4.0, Color32::from_rgb(24, 33, 39));
        if let Some(other) = other {
            let mut left = rect;
            let mut right = rect;
            left.max.x = rect.center().x - 1.0;
            right.min.x = rect.center().x + 1.0;
            for (panel, tile, label) in [
                (left, surface, "A · Baseline"),
                (right, other, "B · Candidate"),
            ] {
                let pane = painter.with_clip_rect(panel);
                tile.paint(self, &pane, panel, range);
                pane.text(
                    panel.left_top() + Vec2::splat(12.0),
                    egui::Align2::LEFT_TOP,
                    label,
                    egui::FontId::proportional(16.0),
                    Color32::WHITE,
                );
            }
        } else {
            surface.paint(self, &painter, rect, range);
        }
    }

    fn mesh(&self, rect: Rect, s: &Surface, (lo, hi): (f32, f32)) -> egui::Mesh {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let extent = s.span.length();
        let scale = self.zoom
            * 0.92
            * (rect.width() / extent)
                .min(rect.height() / (extent * sp + (hi - lo) * self.exaggeration * cp).max(1.0));
        let datum = (lo + hi) * 0.5;
        let mut mesh = egui::Mesh::default();
        mesh.reserve_vertices(s.heights.len());
        mesh.reserve_triangles((s.nx - 1) * (s.nz - 1) * 2);
        let [tw, th] = s.image.size;
        for z in 0..s.nz {
            let tz = sample_index(z, s.nz, th) as f32;
            let ground_z = (tz / (th - 1) as f32 - 0.5) * s.span.y;
            for x in 0..s.nx {
                let tx = sample_index(x, s.nx, tw) as f32;
                let ground_x = (tx / (tw - 1) as f32 - 0.5) * s.span.x;
                let height = s.heights[z * s.nx + x];
                let right = ground_x * cy - ground_z * sy;
                let down = (ground_x * sy + ground_z * cy) * sp
                    - (height - datum) * self.exaggeration * cp;
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: rect.center() + egui::vec2(right, down) * scale,
                    uv: egui::pos2((tx + 0.5) / tw as f32, (tz + 0.5) / th as f32),
                    color: Color32::WHITE,
                });
            }
        }
        // Draw far to near in both ground axes for this orthographic height field.
        for row in 0..s.nz - 1 {
            let z = if cy >= 0.0 { row } else { s.nz - 2 - row };
            for col in 0..s.nx - 1 {
                let x = if sy >= 0.0 { col } else { s.nx - 2 - col };
                let a = (z * s.nx + x) as u32;
                let c = a + s.nx as u32;
                mesh.add_triangle(a, c, a + 1);
                mesh.add_triangle(a + 1, c, c + 1);
            }
        }
        mesh
    }
}

struct Saved {
    name: String,
    header: Header,
    surface: Surface,
}

impl Saved {
    fn read(path: &Path) -> io::Result<Self> {
        let invalid = |why: &str| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {why}", path.display()),
            )
        };
        let map = mapfile::read(path).map_err(|e| invalid(&e.to_string()))?;
        let h = map.header;
        let (w, z) = (h.width as usize, h.height as usize);
        if w < 2 || z < 2 || !h.metres_per_cell.is_finite() || h.metres_per_cell <= 0.0 {
            return Err(invalid("expected a 2D surface at positive metre spacing"));
        }
        let values = map
            .layers
            .iter()
            .find(|l| l.name == "height")
            .and_then(|l| match &l.data {
                LayerData::F32(v) => Some(v),
                _ => None,
            })
            .ok_or_else(|| invalid("expected a float32 height layer in metres"))?;
        if !values.iter().all(|y| y.is_finite()) {
            return Err(invalid("height contains non-finite samples"));
        }
        let surface = Surface::sample([w, z], h.metres_per_cell, |x, z| values[z * w + x]);
        Ok(Self {
            name: path.display().to_string(),
            header: h,
            surface,
        })
    }
}

fn aligned(a: &Header, b: &Header) -> bool {
    (
        a.seed, a.k, a.origin_x, a.origin_z, a.width, a.height, a.world,
    ) == (
        b.seed, b.k, b.origin_x, b.origin_z, b.width, b.height, b.world,
    ) && a.metres_per_cell == b.metres_per_cell
}

pub struct SavedApp {
    tiles: Vec<Saved>,
    selected: Option<usize>,
    range: (f32, f32),
    camera: Camera,
}

impl SavedApp {
    pub fn open(first: &Path, second: Option<&Path>) -> io::Result<Self> {
        let mut tiles = vec![Saved::read(first)?];
        let mut range = tiles[0].surface.range;
        if let Some(path) = second {
            let other = Saved::read(path)?;
            if !aligned(&tiles[0].header, &other.header) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "comparison needs the same seed, origin, tile, dimensions and cell spacing",
                ));
            }
            range = (
                range.0.min(other.surface.range.0),
                range.1.max(other.surface.range.1),
            );
            tiles.push(other);
        }
        let selected = (tiles.len() == 1).then_some(0);
        Ok(Self {
            tiles,
            selected,
            range,
            camera: Camera::default(),
        })
    }
}

impl eframe::App for SavedApp {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(if self.tiles.len() == 2 {
                    "Terrain comparison"
                } else {
                    "Terrain relief"
                });
                if self.tiles.len() == 2 {
                    ui.selectable_value(&mut self.selected, Some(0), "A");
                    ui.selectable_value(&mut self.selected, Some(1), "B");
                    ui.selectable_value(&mut self.selected, None, "Side by side");
                }
            });
            let tile = &self.tiles[self.selected.unwrap_or(0)];
            ui.label(format!(
                "Seed {} · {} · {:.0} m/cell",
                tile.header.seed, tile.header.stage, tile.header.metres_per_cell
            ))
            .on_hover_text(&tile.name);
            if self.selected.is_none() {
                ui.weak(format!("A · {}\nB · {}", tile.name, self.tiles[1].name));
            } else {
                ui.weak(&tile.name);
            }
            self.camera.toolbar(ui);
            let other = self.selected.is_none().then(|| &self.tiles[1].surface);
            self.camera.draw(ui, &tile.surface, other, self.range);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling_preserves_the_extent_and_bounds_the_mesh_cost() {
        let s = Surface::sample([2048, 64], 25.0, |x, z| (x + z) as f32);
        assert_eq!((s.nx, s.nz), (MAX_MESH_SIDE, 64));
        assert_eq!(s.image.size, [MAX_TEXTURE_SIDE, 64]);
        assert_eq!(s.span, egui::vec2(2047.0 * 25.0, 63.0 * 25.0));
        assert_eq!(s.range(), (0.0, 2110.0));
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(400.0));
        let mesh = Camera::default().mesh(rect, &s, s.range());
        assert!(mesh.is_valid());
        assert_eq!(mesh.indices.len(), (s.nx - 1) * (s.nz - 1) * 6);
        assert!(mesh.vertices.iter().all(|v| rect.contains(v.pos)));
    }

    #[test]
    fn narrow_features_survive_between_geometry_samples_in_the_shaded_texture() {
        let s = Surface::sample([1025, 4], 25.0, |x, _| if x == 1 { 6000.0 } else { 0.0 });
        assert!(s.heights.iter().all(|y| *y == 0.0));
        assert_eq!(s.range(), (0.0, 6000.0));
        // Both samples have a flat lighting normal. The crest keeps its pale
        // alpine colour even though the geometry samples only the green plain.
        assert_eq!(s.image.pixels[1], Color32::from_rgb(204, 203, 198));
        assert_eq!(s.image.pixels[4], Color32::from_rgb(120, 151, 107));
    }

    #[test]
    fn comparison_holds_the_datum_fixed_when_an_entire_plateau_rises() {
        let low = Surface::sample([3, 3], 400.0, |_, _| 0.0);
        let high = Surface::sample([3, 3], 400.0, |_, _| 200.0);
        let camera = Camera::default();
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(400.0));
        let a = camera.mesh(rect, &low, (0.0, 200.0));
        let b = camera.mesh(rect, &high, (0.0, 200.0));
        for (a, b) in a.vertices.iter().zip(&b.vertices) {
            assert_eq!(a.pos.x, b.pos.x);
            assert!(b.pos.y < a.pos.y);
        }
    }
}
