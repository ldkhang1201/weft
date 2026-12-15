//! One local reading position. No page bodies, cookies or form state.
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use tempfile::NamedTempFile;
use url::Url;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Position {
    pub url: Url,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub images: bool,
    pub pinned: bool,
    pub pdf: Option<PdfPosition>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct PdfPosition {
    pub page: usize,
    pub zoom: i32,
    pub pixels: bool,
    pub original_colors: bool,
}

pub fn remember(url: &Url) -> bool {
    // Some authorization redirects carry their token in the fragment.
    let fragment = url::form_urlencoded::parse(url.fragment().unwrap_or_default().as_bytes());
    matches!(url.scheme(), "http" | "https" | "file")
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= 8192
        && !url.query_pairs().chain(fragment).any(|(key, _)| {
            matches!(
                key.to_ascii_lowercase().as_str(),
                "password"
                    | "token"
                    | "access_token"
                    | "id_token"
                    | "refresh_token"
                    | "code"
                    | "api_key"
                    | "signature"
                    | "x-amz-signature"
            )
        })
}

impl Position {
    pub fn label(&self) -> String {
        let name = self
            .url
            .host_str()
            .or_else(|| self.url.path_segments()?.next_back())
            .unwrap_or("file");
        match &self.pdf {
            Some(pdf) => format!("PDF page {}  {}", pdf.page, name),
            None => name.to_string(),
        }
    }

    fn valid(&self) -> bool {
        remember(&self.url)
            && (1..=65535).contains(&self.width)
            && (1..=40000).contains(&self.height)
            && (0..self.width).contains(&self.x)
            && (-40000..=40000).contains(&self.y)
            && self.pdf.as_ref().is_none_or(|pdf| {
                pdf.page != 0 && (25..=300).contains(&pdf.zoom) && pdf.zoom % 25 == 0
            })
    }
}

fn path() -> Option<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|p| p.join(".local/state")))
        .map(|dir| dir.join("weft/session.json"))
}

pub fn clear() -> io::Result<()> {
    let Some(path) = path() else { return Ok(()) };
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub fn read() -> Option<Position> {
    let file = fs::File::open(path()?).ok()?;
    let position: Position = serde_json::from_reader(file.take(32 << 10)).ok()?;
    position.valid().then_some(position)
}

pub fn write(position: &Position) -> io::Result<()> {
    if !position.valid() {
        return Ok(());
    }
    let path = path().ok_or_else(|| io::Error::other("no state directory"))?;
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    // A private file in the same directory makes replacement atomic.
    let mut tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, position)?;
    tmp.persist(path)?;
    Ok(())
}
