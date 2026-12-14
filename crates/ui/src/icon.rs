//! The launcher's icon, drawn in code: a braille cell showing "b" (dots 1 and 2 raised) on a
//! dark blue rounded square. Used for the window, the tray and the packages.

/// The icon as RGBA pixels, `size` × `size`.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut px = vec![0u8; (size * size * 4) as usize];
    let radius = s * 0.2;
    let bg = [0x0b, 0x3d, 0x91];
    // Dots: two columns, three rows. Raised: 1 (left top) and 2 (left middle).
    let dot_r = s * 0.095;
    let cols = [s * 0.36, s * 0.64];
    let rows = [s * 0.26, s * 0.5, s * 0.74];
    let raised = [(0, 0), (0, 1)];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded-square coverage, with a 1px soft edge.
            let dx = (fx - s / 2.0).abs() - (s / 2.0 - radius);
            let dy = (fy - s / 2.0).abs() - (s / 2.0 - radius);
            let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() - radius;
            let cover = (0.5 - outside).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let mut colour = bg;
            for (ci, cx) in cols.iter().enumerate() {
                for (ri, cy) in rows.iter().enumerate() {
                    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                    let on = raised.contains(&(ci, ri));
                    if on {
                        let a = (dot_r + 0.5 - d).clamp(0.0, 1.0);
                        colour = mix(colour, [0xff, 0xff, 0xff], a);
                    } else {
                        // An unraised dot: a faint ring.
                        let ring = (s * 0.018 + 0.5 - (d - dot_r * 0.8).abs()).clamp(0.0, 1.0);
                        colour = mix(colour, [0x7f, 0xa6, 0xe0], ring * 0.9);
                    }
                }
            }
            let i = ((y * size + x) * 4) as usize;
            px[i..i + 3].copy_from_slice(&colour);
            px[i + 3] = (cover * 255.0) as u8;
        }
    }
    px
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// The window icon.
pub fn window_icon() -> egui::IconData {
    egui::IconData { rgba: rgba(256), width: 256, height: 256 }
}

/// Writes the icon as PNG files (`<size>x<size>.png`) for packaging.
pub fn write_pngs(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for size in [16u32, 24, 32, 48, 64, 128, 256, 512] {
        let img = image::RgbaImage::from_raw(size, size, rgba(size)).ok_or("bad icon size")?;
        img.save(dir.join(format!("{size}x{size}.png"))).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn draws_a_square_with_clear_corners() {
        let px = super::rgba(64);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_eq!(px[3], 0, "the corner is transparent");
        let centre = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(px[centre + 3], 255);
    }
}
