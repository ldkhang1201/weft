pub struct Img {
    pub w: u32,
    pub h: u32,
    pw: u32,
    ph: u32,
    px: Vec<u8>,
}

pub fn decode(bytes: &[u8]) -> Option<Img> {
    let im = image::load_from_memory(bytes).ok()?;
    let (w, h) = (im.width(), im.height());
    if w == 0 || h == 0 {
        return None;
    }
    let im = if w > 1000 || h > 2400 { im.thumbnail(1000, 2400) } else { im };
    let rgba = im.to_rgba8();
    Some(Img { w, h, pw: rgba.width(), ph: rgba.height(), px: rgba.into_raw() })
}

impl Img {
    pub fn from_rgba(w: u32, h: u32, pw: u32, ph: u32, px: Vec<u8>) -> Img {
        Img { w, h, pw, ph, px }
    }

    pub fn png(&self, max_w: u32, max_h: u32) -> Option<Vec<u8>> {
        use image::ImageEncoder;
        let mut buf = Vec::new();
        let enc = image::codecs::png::PngEncoder::new_with_quality(
            &mut buf,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Adaptive,
        );
        if self.pw > max_w || self.ph > max_h {
            let full = image::RgbaImage::from_raw(self.pw, self.ph, self.px.clone())?;
            let k = (max_w as f32 / self.pw as f32).min(max_h as f32 / self.ph as f32);
            let nw = ((self.pw as f32 * k) as u32).max(1);
            let nh = ((self.ph as f32 * k) as u32).max(1);
            let small = image::imageops::resize(&full, nw, nh, image::imageops::FilterType::Triangle);
            enc.write_image(small.as_raw(), nw, nh, image::ExtendedColorType::Rgba8).ok()?;
        } else {
            enc.write_image(&self.px, self.pw, self.ph, image::ExtendedColorType::Rgba8).ok()?;
        }
        Some(buf)
    }
}
