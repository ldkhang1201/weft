use base64::Engine;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;
use url::Url;

pub const PAGE_LIMIT: usize = 16 << 20;
const PDF_LIMIT: usize = 64 << 20;

pub fn is_pdf(ctype: &str, body: &[u8]) -> bool {
    body.starts_with(b"%PDF-") || ctype.split(';').next().is_some_and(|s| s.trim().eq_ignore_ascii_case("application/pdf"))
}

pub struct Resp {
    pub url: Url,
    pub ctype: String,
    pub body: Vec<u8>,
    pub status: u16,
}

#[derive(Clone)]
pub struct Fetcher {
    agent: ureq::Agent,
    cache: Option<PathBuf>,
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn guess_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "css" => "text/css",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "md" => "text/plain",
        _ => "text/html",
    }
}

impl Fetcher {
    pub fn new(ua: &str) -> Fetcher {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .redirects(10)
            .user_agent(ua)
            .build();
        let cache = std::env::var_os("WEFT_CACHE").map(PathBuf::from);
        if let Some(dir) = &cache {
            let _ = std::fs::create_dir_all(dir);
        }
        Fetcher { agent, cache }
    }

    fn local(&self, url: &Url) -> Option<Result<Resp, String>> {
        match url.scheme() {
            "data" => {
                let rest = url.as_str().strip_prefix("data:")?;
                let (meta, data) = rest.split_once(',')?;
                let body = if meta.to_ascii_lowercase().ends_with(";base64") {
                    let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
                    let clean = clean.replace("%3D", "=").replace("%2B", "+").replace("%2F", "/");
                    match base64::engine::general_purpose::STANDARD.decode(clean.trim_end_matches('=')) {
                        Ok(b) => b,
                        Err(_) => match base64::engine::general_purpose::STANDARD_NO_PAD.decode(clean.trim_end_matches('=')) {
                            Ok(b) => b,
                            Err(e) => return Some(Err(e.to_string())),
                        },
                    }
                } else {
                    url::form_urlencoded::parse(format!("x={}", data.replace('+', "%2B")).as_bytes())
                        .next()
                        .map(|(_, v)| v.into_owned().into_bytes())
                        .unwrap_or_default()
                };
                let ctype = meta.split(';').next().unwrap_or("text/plain").to_string();
                Some(Ok(Resp { url: url.clone(), ctype, body, status: 200 }))
            }
            "file" => {
                let path = match url.to_file_path() {
                    Ok(p) => p,
                    Err(_) => return Some(Err("bad file path".into())),
                };
                Some(match std::fs::read(&path) {
                    Ok(body) => Ok(Resp {
                        url: url.clone(),
                        ctype: guess_type(&path.to_string_lossy()).to_string(),
                        body,
                        status: 200,
                    }),
                    Err(e) => Err(format!("{}: {}", path.display(), e)),
                })
            }
            "http" | "https" => None,
            other => Some(Err(format!("unsupported address type: {}", other))),
        }
    }

    fn finish(resp: Result<ureq::Response, ureq::Error>, limit: usize) -> Result<Resp, String> {
        let resp = match resp {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => {
                let raw = t.to_string();
                let low = raw.to_ascii_lowercase();
                let host = t.url().and_then(|u| u.host_str()).unwrap_or("the site").to_string();
                return Err(if low.contains("dns") {
                    format!("no site found at {}", host)
                } else if low.contains("refused") {
                    format!("{} refused the connection", host)
                } else if low.contains("timed out") || low.contains("timeout") {
                    format!("{} took too long to answer", host)
                } else if low.contains("certificate") || low.contains("tls") {
                    format!("could not make a secure connection to {} ({})", host, raw)
                } else {
                    raw
                });
            }
        };
        let url = Url::parse(resp.get_url()).map_err(|e| e.to_string())?;
        let ctype = resp.header("content-type").unwrap_or("").to_string();
        let status = resp.status();
        let mut body = Vec::new();
        let mut reader = resp.into_reader();
        // Sniff extensionless PDF downloads before applying the smaller HTML limit.
        if limit == PAGE_LIMIT {
            reader.by_ref().take(5).read_to_end(&mut body).map_err(|e| e.to_string())?;
        }
        let pdf = limit == PAGE_LIMIT && is_pdf(&ctype, &body);
        let cap = if pdf { PDF_LIMIT + 1 } else { limit };
        reader.take((cap - body.len()) as u64).read_to_end(&mut body).map_err(|e| e.to_string())?;
        if pdf && body.len() > PDF_LIMIT {
            return Err("PDF exceeds the 64 MiB download limit".into());
        }
        Ok(Resp { url, ctype, body, status })
    }

    pub fn get(&self, url: &Url, limit: usize) -> Result<Resp, String> {
        if let Some(r) = self.local(url) {
            return r;
        }
        let key = format!("{:016x}", fnv(url.as_str()));
        if let Some(dir) = &self.cache {
            let meta = std::fs::read_to_string(dir.join(format!("{}.meta", key)));
            let body = std::fs::read(dir.join(format!("{}.bin", key)));
            if let (Ok(meta), Ok(body)) = (meta, body) {
                let mut lines = meta.lines();
                if let (Some(u), Some(ct), Some(st)) = (lines.next(), lines.next(), lines.next()) {
                    if let Ok(u) = Url::parse(u) {
                        return Ok(Resp { url: u, ctype: ct.to_string(), body, status: st.parse().unwrap_or(200) });
                    }
                }
            }
        }
        let req = self
            .agent
            .get(url.as_str())
            .set("Accept", "text/html,application/xhtml+xml,image/webp,image/png,image/jpeg,*/*;q=0.8")
            .set("Accept-Language", "en-US,en;q=0.9");
        let resp = Self::finish(req.call(), limit)?;
        if let Some(dir) = &self.cache {
            if resp.status < 400 {
                let _ = std::fs::write(dir.join(format!("{}.bin", key)), &resp.body);
                let _ = std::fs::write(
                    dir.join(format!("{}.meta", key)),
                    format!("{}\n{}\n{}\n", resp.url, resp.ctype.replace('\n', " "), resp.status),
                );
            }
        }
        Ok(resp)
    }

    pub fn post(&self, url: &Url, body: &str) -> Result<Resp, String> {
        if let Some(r) = self.local(url) {
            return r;
        }
        let req = self
            .agent
            .post(url.as_str())
            .set("Accept", "text/html,application/xhtml+xml,*/*;q=0.8")
            .set("Accept-Language", "en-US,en;q=0.9")
            .set("Content-Type", "application/x-www-form-urlencoded");
        Self::finish(req.send_string(body), PAGE_LIMIT)
    }
}

pub fn decode_text(body: &[u8], ctype: &str) -> String {
    let lower = ctype.to_ascii_lowercase();
    let label = lower.split(';').find_map(|p| p.trim().strip_prefix("charset=").map(|s| s.trim_matches('"').to_string()));
    let sniff = || -> Option<String> {
        let head = String::from_utf8_lossy(&body[..body.len().min(2048)]).to_ascii_lowercase();
        let p = head.find("charset=")?;
        let rest = head[p + 8..].trim_start_matches(['"', '\'', ' ']);
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    };
    let label = label.or_else(sniff);
    let enc = match label.as_deref().and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes())) {
        Some(e) => e,
        None => {
            if std::str::from_utf8(body).is_ok() {
                encoding_rs::UTF_8
            } else {
                encoding_rs::WINDOWS_1252
            }
        }
    };
    let (text, _, _) = enc.decode(body);
    text.into_owned()
}
