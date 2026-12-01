//! The mouse pointer. Clients may set their own cursor image (WebKit does: hand over links, text beam);
//! otherwise the compositor draws a plain arrow. After a touch the pointer hides until the mouse moves
//! again, like on a tablet.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::utils::Transform;

/// Arrow outline in units of a 12×19 grid, scaled to `HEIGHT` pixels.
const ARROW: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 16.0), (4.0, 12.5), (7.0, 19.0), (9.5, 18.0), (6.5, 11.5), (11.5, 11.5)];
const HEIGHT: usize = 30;

pub fn arrow() -> MemoryRenderBuffer {
    let scale = HEIGHT as f32 / 19.0;
    let width = (12.5 * scale).ceil() as usize + 2;
    let height = HEIGHT + 2;
    let inside = |x: f32, y: f32| {
        // even-odd rule
        let mut hit = false;
        let mut j = ARROW.len() - 1;
        for i in 0..ARROW.len() {
            let (xi, yi) = (ARROW[i].0 * scale + 1.0, ARROW[i].1 * scale + 1.0);
            let (xj, yj) = (ARROW[j].0 * scale + 1.0, ARROW[j].1 * scale + 1.0);
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                hit = !hit;
            }
            j = i;
        }
        hit
    };
    let mut pixels = vec![0u8; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            if !inside(cx, cy) {
                continue;
            }
            // a pixel next to the outside is part of the black outline
            let edge = [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2)].iter().any(|(dx, dy)| !inside(cx + dx, cy + dy));
            let value = if edge { 0 } else { 255 };
            let i = (y * width + x) * 4;
            // Argb8888 is stored as B, G, R, A in memory
            pixels[i..i + 4].copy_from_slice(&[value, value, value, 255]);
        }
    }
    MemoryRenderBuffer::from_slice(&pixels, Fourcc::Argb8888, (width as i32, height as i32), 1, Transform::Normal, None)
}
