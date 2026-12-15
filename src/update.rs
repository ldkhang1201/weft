use flate2::read::GzDecoder;
use semver::Version;
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;

const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const CURRENT: &str = env!("CARGO_PKG_VERSION");
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// Read the stable tag from GitHub's redirect. Keep update requests separate
// from browsing cookies, custom user agents and the page cache.
fn latest() -> Result<Version> {
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(8))
        .build()
        .head(&format!("{RELEASES}/latest"))
        .call()?;
    let tag = response
        .header("Location")
        .and_then(|s| s.strip_prefix(&format!("{RELEASES}/tag/v")))
        .ok_or("GitHub did not return a release tag")?;
    let version = Version::parse(tag)?;
    if !version.pre.is_empty() {
        return Err("expected a stable release".into());
    }
    Ok(version)
}

fn newer(version: &Version) -> bool {
    version
        .cmp_precedence(&Version::parse(CURRENT).unwrap())
        .is_gt()
}

fn cache_path() -> Option<PathBuf> {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|p| p.join(".cache")))
        .map(|p| p.join("weft/latest-version"))
}

fn cached_version(path: &Path) -> Option<Version> {
    let age = path.metadata().ok()?.modified().ok()?.elapsed().ok()?;
    if age >= Duration::from_secs(24 * 60 * 60) {
        return None;
    }
    Version::parse(fs::read_to_string(path).ok()?.trim()).ok()
}

fn cache_version(path: &Path, version: &Version) -> io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    write!(file, "{version}")?;
    file.persist(path)?;
    Ok(())
}

fn check(use_cache: bool) -> Result<Version> {
    let path = cache_path();
    if use_cache {
        if let Some(version) = path.as_deref().and_then(cached_version) {
            return Ok(version);
        }
    }
    let version = latest()?;
    if let Some(path) = path {
        let _ = cache_version(&path, &version);
    }
    Ok(version)
}

fn cargo_install(exe: &Path) -> bool {
    let Some(root) = exe.parent().and_then(Path::parent) else {
        return false;
    };
    root.ends_with(".cargo")
        || root.join(".crates.toml").is_file()
        || env::var_os("CARGO_HOME").is_some_and(|home| root == Path::new(&home))
}

fn hint() -> &'static str {
    if env::current_exe().is_ok_and(|exe| cargo_install(&exe)) {
        "cargo install --git https://github.com/ldkhang1201/weft"
    } else {
        "weft --update"
    }
}

pub fn notification() -> Option<String> {
    let version = check(true).ok()?;
    newer(&version).then(|| format!("v{version} available  {}", hint()))
}

fn asset_name() -> Result<String> {
    let os = match env::consts::OS {
        "macos" => "apple-darwin",
        "linux" => "unknown-linux-musl",
        _ => return Err("no prebuilt Weft release for this OS".into()),
    };
    let arch = env::consts::ARCH;
    if !matches!(arch, "x86_64" | "aarch64") {
        return Err("no prebuilt Weft release for this architecture".into());
    }
    Ok(format!("weft-{arch}-{os}.tar.gz"))
}

fn download(version: &Version, name: &str, limit: u64) -> Result<Vec<u8>> {
    let response = ureq::AgentBuilder::new()
        .https_only(true)
        .timeout(Duration::from_secs(60))
        .build()
        .get(&format!("{RELEASES}/download/v{version}/{name}"))
        .call()?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(format!("{name} exceeds the download limit").into());
    }
    Ok(bytes)
}

fn install(exe: &Path, asset: &str, sums: &str, bytes: &[u8]) -> Result<()> {
    let expected = sums
        .lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            let hash = fields.next()?;
            (fields.next()? == asset && fields.next().is_none()).then_some(hash)
        })
        .ok_or("release is missing the SHA256 checksum for this platform")?;
    if !format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected) {
        return Err("SHA256 checksum mismatch, update cancelled".into());
    }

    // Copy only the binary. Staging beside the executable makes the final
    // rename atomic even when the system temp directory is on another disk.
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.path()? != Path::new("weft") || !entry.header().entry_type().is_file() {
            continue;
        }
        let size = entry.size();
        if size == 0 || size > 128 << 20 {
            return Err("invalid Weft executable size".into());
        }
        let mut staged = NamedTempFile::new_in(exe.parent().ok_or("missing install directory")?)?;
        if io::copy(&mut entry, &mut staged)? != size {
            return Err("incomplete Weft executable".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(exe)?.permissions().mode() & 0o755;
            staged
                .as_file()
                .set_permissions(fs::Permissions::from_mode(mode))?;
        }
        staged.as_file().sync_all()?;
        staged.persist(exe)?;
        return Ok(());
    }
    Err("release archive does not contain the weft executable".into())
}

pub fn print_version() {
    println!("weft {CURRENT}");
    match check(false) {
        Ok(version) if newer(&version) => println!("Weft {version} is available. Run {}", hint()),
        Ok(version) => println!("Up to date (latest release: {version})."),
        Err(e) => eprintln!("weft: could not check for updates: {e}"),
    }
}

pub fn run() -> Result<()> {
    let version = check(false).map_err(|e| format!("could not check for updates: {e}"))?;
    if !newer(&version) {
        println!("Weft {CURRENT} is up to date (latest release: {version}).");
    } else {
        let exe = env::current_exe()?.canonicalize()?;
        if cargo_install(&exe) {
            return Err(format!("Weft is managed by Cargo. Run {}", hint()).into());
        }
        let asset = asset_name()?;
        println!("Downloading Weft {version}...");
        let sums = download(&version, "SHA256SUMS", 64 << 10)?;
        let bytes = download(&version, &asset, 32 << 20)?;
        install(&exe, &asset, std::str::from_utf8(&sums)?, &bytes)?;
        println!(
            "Updated Weft from {CURRENT} to {version} at {}",
            exe.display()
        );
    }
    Ok(())
}
