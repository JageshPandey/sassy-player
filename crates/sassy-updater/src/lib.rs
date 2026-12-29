use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use reqwest::{StatusCode, Url, blocking::Client, redirect::Policy};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const RELEASE_PATH: &str = "repos/JageshPandey/sassy-player/releases";
const DOWNLOAD_PATH: &str = "JageshPandey/sassy-player/releases/download";
const TAG_PATH: &str = "JageshPandey/sassy-player/releases/tag";
/// Only the holder of the matching private key can publish an update.
/// `tools/release/release.ps1` signs each checksum file with it.
#[cfg(not(test))]
const PUBLIC_KEY: &str = include_str!("update-key.pub");
/// ECDSA P-256 signature, stored as the plain `r` and `s` values.
const SIGNATURE_SIZE: u64 = 64;
const PAGE_SIZE: usize = 100;
const RELEASE_LIST_LIMIT: usize = 16 * 1024 * 1024;
const CHECKSUM_LIMIT: u64 = 1024;
const PACKAGE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug)]
pub enum Target {
    #[cfg(any(windows, test))]
    WindowsNsis,
    #[cfg(any(target_os = "macos", test))]
    MacDmg,
    #[cfg(any(target_os = "linux", test))]
    LinuxDeb,
    #[cfg(any(target_os = "linux", test))]
    LinuxAppImage,
}

impl Target {
    fn asset_name(self, version: &str, arch: &str) -> Option<String> {
        let suffix = match (self, arch) {
            #[cfg(any(windows, test))]
            (Self::WindowsNsis, "x86_64") => "x64-setup.exe",
            #[cfg(any(target_os = "macos", test))]
            (Self::MacDmg, "aarch64") => "arm64.dmg",
            #[cfg(any(target_os = "macos", test))]
            (Self::MacDmg, "x86_64") => "x64.dmg",
            #[cfg(any(target_os = "linux", test))]
            (Self::LinuxDeb, "x86_64") => "amd64.deb",
            #[cfg(any(target_os = "linux", test))]
            (Self::LinuxAppImage, "x86_64") => "amd64.AppImage",
            _ => return None,
        };
        Some(format!("SassyPlayer_{version}_{suffix}"))
    }
}

/// The page that tells people what changed.
pub fn notes_url(version: &str) -> String {
    format!("https://github.com/{TAG_PATH}/v{version}")
}

#[derive(Clone, Debug)]
pub struct Update {
    pub version: String,
    tag: String,
    name: String,
    size: u64,
    checksum_size: u64,
    news: Vec<String>,
    #[cfg(any(windows, test))]
    fallback: Option<Box<Update>>,
    source: Source,
}

/// The first few changes from the notes of a release, as plain short lines.
pub fn highlights(notes: &str) -> Vec<String> {
    const LINES: usize = 4;
    const LENGTH: usize = 110;
    let mut found: Vec<String> = Vec::new();
    let mut open = false;
    for line in notes.lines() {
        if let Some(text) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            found.push(text.trim().to_owned());
            open = true;
        } else if open && line.starts_with("  ") && !line.trim().is_empty() {
            // The same change goes on in the next line.
            if let Some(last) = found.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
            }
        } else {
            open = false;
            if line.starts_with('#') && !found.is_empty() {
                break;
            }
        }
    }
    found
        .into_iter()
        .map(|line| {
            let text = line.replace("**", "").replace('`', "");
            if text.chars().count() <= LENGTH {
                return text;
            }
            let short: String = text.chars().take(LENGTH - 1).collect();
            let end = short.rfind(' ').unwrap_or(short.len());
            format!("{}…", &short[..end])
        })
        .filter(|line| !line.is_empty())
        .take(LINES)
        .collect()
}

impl Update {
    #[cfg(any(windows, test))]
    pub fn full_package(&self) -> Option<Self> {
        self.fallback.as_deref().cloned()
    }

    #[cfg(any(windows, test))]
    fn prefer_lite(mut self, release: &Release, digest: &str) -> Self {
        let name = format!("SassyPlayer_{}_x64-update-{digest}.exe", self.version);
        if let Some(size) = release.asset_size(&name, self.size.saturating_sub(1))
            && let Some(checksum_size) = release.signed_checksum(&name)
        {
            self.fallback = Some(Box::new(self.clone()));
            self.name = name;
            self.size = size;
            self.checksum_size = checksum_size;
        }
        self
    }

    /// What is new, for the card in the player.
    pub fn news(&self) -> &[String] {
        &self.news
    }

    pub fn is_lightweight(&self) -> bool {
        #[cfg(any(windows, test))]
        {
            self.fallback.is_some()
        }
        #[cfg(not(any(windows, test)))]
        {
            false
        }
    }

    pub fn notes_url(&self) -> String {
        notes_url(&self.version)
    }

    pub fn size_bytes(&self) -> u64 {
        self.size
    }
}

#[derive(Debug)]
pub struct DownloadedUpdate {
    lease: File,
    path: PathBuf,
    size: u64,
    sha256: [u8; 32],
    #[cfg(windows)]
    pub full_package: Option<Update>,
}

impl DownloadedUpdate {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn verify(&self, path: &Path) -> Result<()> {
        let mut file = File::open(path).context("open staged update package")?;
        let metadata = file.metadata()?;
        ensure!(
            metadata.is_file() && metadata.len() == self.size,
            "update package size does not match the release"
        );
        verify_body(&mut file, &mut io::sink(), self.size, self.sha256, |_| {})
    }

    pub fn remove(self) -> Result<()> {
        fs::remove_file(&self.path).context("remove staged update package")?;
        if let Some(directory) = self.path.parent() {
            drop(self.lease);
            fs::remove_file(directory.join(".owner"))?;
            fs::remove_dir(directory).context("remove update staging directory")?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
}

impl Release {
    fn asset_size(&self, name: &str, limit: u64) -> Option<u64> {
        self.assets
            .iter()
            .find(|asset| asset.name == name && asset.state == "uploaded")
            .map(|asset| asset.size)
            .filter(|size| (1..=limit).contains(size))
    }

    /// Size of the checksum file, if the release also has its signature.
    fn signed_checksum(&self, name: &str) -> Option<u64> {
        self.asset_size(&format!("{name}.sha256.sig"), SIGNATURE_SIZE)
            .filter(|size| *size == SIGNATURE_SIZE)?;
        self.asset_size(&format!("{name}.sha256"), CHECKSUM_LIMIT)
    }
}

type Version = [u32; 3];

pub fn check(target: Target) -> Result<Option<Update>> {
    let current = stable_version(env!("CARGO_PKG_VERSION")).context("unsupported app version")?;
    check_from(
        current,
        target,
        std::env::consts::ARCH,
        Source::configured()?,
    )
}

pub fn test_updates_enabled() -> bool {
    matches!(Source::configured(), Ok(Source::Local(_)))
}

fn check_from(
    current: Version,
    target: Target,
    arch: &str,
    source: Source,
) -> Result<Option<Update>> {
    if target.asset_name("", arch).is_none() {
        return Ok(None);
    }
    let client = source.client()?;
    let deadline = Instant::now() + CHECK_TIMEOUT;
    let mut newest: Option<(Version, Update)> = None;
    for page in 1.. {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(!remaining.is_zero(), "update check timed out");
        let mut url = source.url("api.github.com", RELEASE_PATH)?;
        url.query_pairs_mut()
            .append_pair("per_page", &PAGE_SIZE.to_string())
            .append_pair("page", &page.to_string());
        let response = client
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .timeout(remaining)
            .send()
            .context("fetch update release list")?;
        let body = small_body(response, RELEASE_LIST_LIMIT)?;
        let releases: Vec<Release> =
            serde_json::from_slice(&body).context("invalid update release list")?;
        let last_page = releases.len() < PAGE_SIZE;
        if let Some(item) = latest_update(&releases, current, target, arch, &source)
            && newest.as_ref().is_none_or(|old| old.0 < item.0)
        {
            newest = Some(item);
        }
        if last_page {
            break;
        }
    }
    Ok(newest.map(|(_, update)| update))
}

#[cfg(any(windows, test))]
fn runtime_digest(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || !(1..=PACKAGE_LIMIT).contains(&metadata.len()) {
        return None;
    }
    let mut hasher = Sha256::new();
    let mut block = vec![0; 256 * 1024];
    loop {
        let n = file.read(&mut block).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&block[..n]);
    }
    Some(hex::encode(hasher.finalize()))
}

fn latest_update(
    releases: &[Release],
    current: Version,
    target: Target,
    arch: &str,
    source: &Source,
) -> Option<(Version, Update)> {
    #[cfg(any(windows, test))]
    let digest = std::sync::OnceLock::new();
    releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = stable_version(release.tag_name.strip_prefix('v')?)?;
            if version <= current {
                return None;
            }
            let [major, minor, patch] = version;
            let version_text = format!("{major}.{minor}.{patch}");
            let name = target.asset_name(&version_text, arch)?;
            let size = release.asset_size(&name, PACKAGE_LIMIT)?;
            let checksum_size = release.signed_checksum(&name)?;
            let full = Update {
                version: version_text,
                tag: release.tag_name.clone(),
                name,
                size,
                checksum_size,
                news: highlights(release.body.as_deref().unwrap_or_default()),
                #[cfg(any(windows, test))]
                fallback: None,
                source: source.clone(),
            };
            #[cfg(any(windows, test))]
            if matches!(target, Target::WindowsNsis)
                && release
                    .assets
                    .iter()
                    .any(|a| a.name.contains("_x64-update-"))
                && let Some(hash) = digest.get_or_init(|| {
                    runtime_digest(&std::env::current_exe().ok()?.with_file_name("libmpv-2.dll"))
                })
            {
                return Some((version, full.prefer_lite(release, hash)));
            }
            Some((version, full))
        })
        .max_by_key(|(version, _)| *version)
}

fn stable_version(text: &str) -> Option<Version> {
    let mut parts = text.split('.');
    let mut next = || {
        let part = parts.next()?;
        if !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        part.parse::<u32>().ok()
    };
    let version = [next()?, next()?, next()?];
    parts.next().is_none().then_some(version)
}

pub fn download(update: &Update, staging_directory: &Path) -> Result<DownloadedUpdate> {
    download_with_progress(update, staging_directory, |_| {})
}

/// Reports cumulative bytes written. Only a successful return means the package is verified.
pub fn download_with_progress(
    update: &Update,
    staging_directory: &Path,
    progress: impl FnMut(u64),
) -> Result<DownloadedUpdate> {
    let client = update.source.client()?;
    let asset = format!("{DOWNLOAD_PATH}/{}/{}", update.tag, update.name);
    let checksum_url = update
        .source
        .url("github.com", &format!("{asset}.sha256"))?;
    let checksum_body = small_body(
        client
            .get(checksum_url)
            .timeout(CHECK_TIMEOUT)
            .send()
            .context("fetch update checksum")?,
        CHECKSUM_LIMIT as usize,
    )?;
    ensure!(
        checksum_body.len() as u64 == update.checksum_size,
        "update checksum size does not match the release"
    );
    let signature = small_body(
        client
            .get(
                update
                    .source
                    .url("github.com", &format!("{asset}.sha256.sig"))?,
            )
            .timeout(CHECK_TIMEOUT)
            .send()
            .context("fetch update signature")?,
        SIGNATURE_SIZE as usize,
    )?;
    // The signed text names the package, and the package name has the version.
    verify_signature(&public_key()?, &checksum_body, &signature)?;
    let sha256 = parse_checksum(&checksum_body, &update.name)?;

    fs::create_dir_all(staging_directory).context("create update cache")?;
    let directory = tempfile::Builder::new()
        .prefix("download-")
        .tempdir_in(staging_directory)
        .context("create update staging directory")?;
    let mut lease = File::create_new(directory.path().join(".owner"))?;
    lease.try_lock()?;
    std::io::Write::write_all(&mut lease, update.name.as_bytes())?;
    let path = directory.path().join(&update.name);
    let mut file = File::create_new(path).context("create staged update package")?;
    let url = update.source.url("github.com", &asset)?;
    let mut response = client
        .get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .context("download update package")?;
    require_ok(&response)?;
    ensure!(
        response
            .content_length()
            .is_none_or(|size| size == update.size),
        "update package size does not match the release"
    );
    verify_body(&mut response, &mut file, update.size, sha256, progress)?;
    file.sync_all().context("sync staged update package")?;
    drop(file);

    Ok(DownloadedUpdate {
        lease,
        path: directory.keep().join(&update.name),
        size: update.size,
        #[cfg(windows)]
        full_package: update.full_package(),
        sha256,
    })
}

#[cfg(not(test))]
fn public_key() -> Result<Vec<u8>> {
    hex::decode(PUBLIC_KEY.trim()).context("invalid update key in this build")
}

#[cfg(test)]
fn public_key() -> Result<Vec<u8>> {
    Ok(tests::public_key())
}

fn verify_signature(key: &[u8], message: &[u8], signature: &[u8]) -> Result<()> {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, key)
        .verify(message, signature)
        .map_err(|_| anyhow::anyhow!("this update was not signed by the Sassy Player developer"))
}

mod cleanup;
pub use cleanup::clean_staging;

pub fn parse_checksum(bytes: &[u8], name: &str) -> Result<[u8; 32]> {
    let line = std::str::from_utf8(bytes).context("invalid update checksum text")?;
    let mut fields = line.trim_end_matches(['\r', '\n']).split_ascii_whitespace();
    let digest = fields.next().context("missing update checksum")?;
    let file = fields.next().context("missing update checksum filename")?;
    ensure!(
        file.strip_prefix('*').unwrap_or(file) == name
            && fields.next().is_none()
            && line.lines().count() == 1,
        "update checksum names a different package"
    );
    let mut sha256 = [0; 32];
    hex::decode_to_slice(digest, &mut sha256).context("invalid update SHA-256")?;
    Ok(sha256)
}

fn verify_body(
    input: &mut impl Read,
    output: &mut impl Write,
    size: u64,
    sha256: [u8; 32],
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let mut bounded = input.take(size + 1);
    let mut hasher = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    let mut total = 0;
    loop {
        let count = bounded.read(&mut buffer).context("read update package")?;
        if count == 0 {
            break;
        }
        total += count as u64;
        ensure!(total <= size, "update package exceeds the declared size");
        hasher.update(&buffer[..count]);
        output
            .write_all(&buffer[..count])
            .context("write staged update package")?;
        progress(total);
    }
    ensure!(total == size, "update package download is incomplete");
    ensure!(
        hasher.finalize().as_slice() == sha256,
        "update package SHA-256 does not match the release"
    );
    Ok(())
}

fn require_ok(response: &reqwest::blocking::Response) -> Result<()> {
    ensure!(
        response.status() == StatusCode::OK,
        "update server returned HTTP {}",
        response.status()
    );
    Ok(())
}

pub fn small_body(response: reqwest::blocking::Response, limit: usize) -> Result<Vec<u8>> {
    small_body_with_progress(response, limit, |_| {})
}

/// Report payload bytes as they arrive, retaining the response size bound.
pub fn small_body_with_progress(
    response: reqwest::blocking::Response,
    limit: usize,
    mut received: impl FnMut(usize),
) -> Result<Vec<u8>> {
    require_ok(&response)?;
    let mut reader = response.take(limit.saturating_add(1) as u64);
    let mut body = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        let size = reader
            .read(&mut chunk)
            .context("read update server response")?;
        if size == 0 {
            return Ok(body);
        }
        ensure!(
            size <= limit - body.len(),
            "update server response is too large"
        );
        body.extend_from_slice(&chunk[..size]);
        received(size);
    }
}

pub fn github_release_client() -> Result<Client> {
    Source::GitHub.client()
}

#[derive(Clone, Debug)]
enum Source {
    GitHub,
    Local(Url),
}

impl Source {
    fn configured() -> Result<Self> {
        if option_env!("SASSY_PLAYER_ENABLE_TEST_UPDATES") == Some("1")
            && let Some(origin) = std::env::var_os("SASSY_PLAYER_TEST_UPDATE_ORIGIN")
        {
            return Self::local(origin.to_str().context("invalid test update origin")?);
        }
        Ok(Self::GitHub)
    }

    fn local(origin: &str) -> Result<Self> {
        let origin = Url::parse(origin).context("invalid test update origin")?;
        ensure!(
            origin.scheme() == "http"
                && matches!(origin.host_str(), Some("127.0.0.1" | "[::1]"))
                && origin.port().is_some()
                && origin.path() == "/"
                && origin.query().is_none()
                && origin.fragment().is_none()
                && origin.username().is_empty()
                && origin.password().is_none(),
            "test update origin must be a literal loopback HTTP origin with a port"
        );
        Ok(Self::Local(origin))
    }

    fn url(&self, host: &str, path: &str) -> Result<Url> {
        match self {
            Self::GitHub => Ok(Url::parse(&format!("https://{host}/{path}"))?),
            Self::Local(origin) => Ok(origin.join(path)?),
        }
    }

    fn client(&self) -> Result<Client> {
        let source = self.clone();
        let builder = Client::builder()
            .user_agent(concat!("SassyPlayer/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .referer(false)
            .redirect(Policy::custom(move |attempt| {
                if attempt.previous().len() < 5 && source.allows(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("unexpected update download redirect")
                }
            }));
        let builder = match self {
            Self::GitHub => builder.https_only(true),
            Self::Local(_) => builder.no_proxy(),
        };
        builder.build().context("initialize update HTTP client")
    }

    fn allows(&self, url: &Url) -> bool {
        match self {
            Self::GitHub => {
                url.scheme() == "https"
                    && url.port_or_known_default() == Some(443)
                    && matches!(
                        url.host_str(),
                        Some(
                            "api.github.com"
                                | "github.com"
                                | "objects.githubusercontent.com"
                                | "release-assets.githubusercontent.com"
                        )
                    )
                    && url.username().is_empty()
                    && url.password().is_none()
            }
            Self::Local(origin) => url.origin() == origin.origin(),
        }
    }
}

#[cfg(test)]
mod tests;
