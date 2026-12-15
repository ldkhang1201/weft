//! Poppler reads a private copy of the response. The reader rasterizes a small
//! window of pages. Extracted text uses Weft's normal find, layout and dump paths.
use crate::net::Fetcher;
use crate::page::{self, Page};
use crate::theme::Theme;
use image::ImageEncoder;
use std::fs::File;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::NamedTempFile;
use url::Url;

pub struct Pdf {
    file: NamedTempFile,
    pub pages: usize,
    pub number: usize,
    pub pixels: bool,
    pub zoom: i32,
    pub original_colors: bool,
}

pub struct Raster {
    pub png: Vec<u8>,
    pub aspect: f32,
}

fn poppler(tool: &str, args: &[&str], file: File, limit: u64) -> Result<Vec<u8>, String> {
    let mut child = Command::new(tool)
        .args(args)
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                format!("PDFs need {tool}. Install Poppler (brew install poppler or apt install poppler-utils).")
            }
            _ => format!("Cannot start {tool}: {e}"),
        })?;
    let stdout = child.stdout.take().unwrap();
    // Drain the pipe while polling so a stuck converter cannot block navigation.
    std::thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let mut bytes = Vec::new();
            stdout.take(limit + 1).read_to_end(&mut bytes)?;
            Ok::<_, std::io::Error>(bytes)
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if start.elapsed() < Duration::from_secs(20) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("{tool} timed out reading the PDF"));
                }
            }
        };
        let bytes = reader
            .join()
            .map_err(|_| "PDF converter stopped")?
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > limit {
            return Err(format!("PDF output from {tool} is too large"));
        }
        if !status.success() || bytes.is_empty() {
            return Err("Cannot read PDF. It may be damaged or password-protected.".into());
        }
        Ok(bytes)
    })
}

pub fn open(f: &Fetcher, url: Url, status: u16, data: &[u8]) -> Result<Page, String> {
    let mut file = NamedTempFile::new().map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    let text = poppler(
        "pdftotext",
        &["-enc", "UTF-8", "-", "-"],
        file.reopen().map_err(|e| e.to_string())?,
        8 << 20,
    )?;
    let text = String::from_utf8_lossy(&text);
    // Poppler terminates each page, including empty scanned pages, with FF.
    let pages = text.split_terminator('\x0c').count();
    let mut html = String::from("<!doctype html><title>PDF</title><style>pre{white-space:pre-wrap;overflow-wrap:anywhere}</style><body>");
    for (i, content) in text.split_terminator('\x0c').enumerate() {
        let n = i + 1;
        html.push_str(&format!("<h3 id=\"page={n}\">Page {n} of {pages}</h3>"));
        if content.trim().is_empty() {
            html.push_str("<p>No extractable text. Use pixel view to see this page.</p>");
        } else {
            html.push_str("<pre>");
            html.push_str(&page::escape(content.trim()));
            html.push_str("</pre>");
        }
    }
    let number = url
        .fragment()
        .and_then(page_number)
        .unwrap_or(1)
        .clamp(1, pages);
    let mut page = page::build(f, url, &html, status);
    page.pdf = Some(Pdf {
        file,
        pages,
        number,
        pixels: false,
        zoom: 100,
        original_colors: false,
    });
    Ok(page)
}

pub fn page_number(fragment: &str) -> Option<usize> {
    fragment
        .split('&')
        .find_map(|s| s.strip_prefix("page=")?.parse().ok())
}

impl Pdf {
    pub fn input(&self) -> Result<File, String> {
        self.file.reopen().map_err(|e| e.to_string())
    }
}

// Split each color into black, white and chromatic components. Map only
// the achromatic parts, keeping the hues of diagrams and annotations.
fn tint(image: &mut image::RgbImage, theme: Theme) {
    let fg = theme.fg;
    let bg = theme.bg;
    let ink = [fg.r, fg.g, fg.b];
    let paper = [bg.r, bg.g, bg.b];
    let gray: [[u8; 3]; 256] = std::array::from_fn(|i| {
        std::array::from_fn(|c| {
            ((ink[c] as usize * (255 - i) + paper[c] as usize * i + 127) / 255) as u8
        })
    });
    for pixel in image.pixels_mut() {
        let [r, g, b] = pixel.0;
        let lo = r.min(g).min(b);
        let hi = r.max(g).max(b);
        if hi == lo {
            pixel.0 = gray[lo as usize];
        } else {
            for (c, v) in pixel.0.iter_mut().enumerate() {
                let neutral = ink[c] as u16 * (255 - hi as u16) + paper[c] as u16 * lo as u16;
                *v = (*v - lo) + ((neutral + 127) / 255) as u8;
            }
        }
    }
}

pub fn rasterize(file: File, number: usize, theme: Option<Theme>) -> Result<Raster, String> {
    let n = number.to_string();
    // Ask for raw RGB so that applying a palette only requires one PNG encode.
    let ppm = poppler(
        "pdftoppm",
        &["-f", &n, "-l", &n, "-singlefile", "-scale-to", "2000", "-"],
        file,
        16 << 20,
    )?;
    let mut image = image::load_from_memory_with_format(&ppm, image::ImageFormat::Pnm)
        .map_err(|_| "Invalid PDF page image")?
        .into_rgb8();
    drop(ppm);
    if let Some(theme) = theme {
        tint(&mut image, theme);
    }
    let (w, h) = image.dimensions();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut png,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(image.as_raw(), w, h, image::ExtendedColorType::Rgb8)
    .map_err(|e| e.to_string())?;
    Ok(Raster {
        png,
        aspect: h as f32 / w as f32,
    })
}
