//! PNG screenshots (F12, port menu): file name, encoding and storage under `<save dir>/screenshots/`.

// `th08_YYYY-MM-DD_HHMMSS.png` from local date and time parts.
pub fn file_name([y, mo, d, h, mi, s]: [u32; 6]) -> String {
    format!("th08_{y:04}-{mo:02}-{d:02}_{h:02}{mi:02}{s:02}.png")
}

fn now() -> [u32; 6] {
    use chrono::{Datelike, Timelike};
    let t = chrono::Local::now();
    [
        t.year().cast_unsigned(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
    ]
}

// Opaque PNG of the frame (the render target's alpha is not part of the picture).
pub fn encode(img: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    rgb.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

// Saves `img` under `<save dir>/screenshots/`; Ok = path shown in the toast.
pub fn save(img: &image::RgbaImage, save_dir: Option<&std::path::Path>) -> Result<String, String> {
    let png = encode(img)?;
    let name = file_name(now());
    let dir = save_dir.ok_or("no save folder")?.join("screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(&name);
    std::fs::write(&path, png).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_png() {
        assert_eq!(
            file_name([2026, 11, 6, 9, 5, 7]),
            "th08_2026-11-06_090507.png"
        );
        let img = image::RgbaImage::from_pixel(640, 480, image::Rgba([10, 20, 30, 0]));
        let png = encode(&img).unwrap();
        let back = image::load_from_memory(&png).unwrap();
        assert_eq!((back.width(), back.height()), (640, 480));
        assert_eq!(back.to_rgba8().get_pixel(3, 3).0, [10, 20, 30, 255]);
    }

    #[test]
    fn saved_under_screenshots() {
        let dir = std::env::temp_dir().join(format!("th08_shot_test_{}", std::process::id()));
        let img = image::RgbaImage::new(4, 4);
        let p = save(&img, Some(&dir)).unwrap();
        assert!(p.starts_with(&dir.join("screenshots").display().to_string()));
        assert!(std::path::Path::new(&p).is_file());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(save(&img, None).is_err());
    }
}
