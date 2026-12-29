use super::*;
use ring::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    sync::OnceLock,
    thread,
};

/// A throwaway key made for each test run. The real private key never leaves the developer.
fn key() -> &'static EcdsaKeyPair {
    static KEY: OnceLock<EcdsaKeyPair> = OnceLock::new();
    KEY.get_or_init(|| {
        let random = SystemRandom::new();
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
        EcdsaKeyPair::from_pkcs8(algorithm, pkcs8.as_ref(), &random).unwrap()
    })
}

pub(super) fn public_key() -> Vec<u8> {
    key().public_key().as_ref().to_vec()
}

fn sign(message: &[u8]) -> Vec<u8> {
    key()
        .sign(&SystemRandom::new(), message)
        .unwrap()
        .as_ref()
        .to_vec()
}

const INSTALLER: &[u8] = b"verified package";
const INSTALLER_NAME: &str = "SassyPlayer_2.0.1_amd64.AppImage";

fn asset(name: &str, size: usize) -> serde_json::Value {
    json!({ "name": name, "state": "uploaded", "size": size })
}

fn release(
    tag: &str,
    draft: bool,
    prerelease: bool,
    assets: Vec<serde_json::Value>,
) -> serde_json::Value {
    json!({ "tag_name": tag, "draft": draft, "prerelease": prerelease, "assets": assets })
}

fn names(version: &str, target: Target, arch: &str) -> Vec<serde_json::Value> {
    let name = target.asset_name(version, arch).unwrap();
    signed(&name, 100)
}

fn signed(name: &str, size: usize) -> Vec<serde_json::Value> {
    vec![
        asset(name, size),
        asset(&format!("{name}.sha256"), 100),
        asset(&format!("{name}.sha256.sig"), 64),
    ]
}

#[cfg(windows)]
#[test]
#[ignore = "needs the local release fixture and an isolated copy of the test executable"]
fn windows_package_feed() -> Result<()> {
    let source = Source::local(&std::env::var("SASSY_PLAYER_TEST_UPDATE_ORIGIN")?)?;
    let update =
        check_from([2, 2, 0], Target::WindowsNsis, "x86_64", source)?.context("missing release")?;
    let expect_lite = std::env::var("SASSY_PLAYER_TEST_PAYLOAD")? == "lite";
    assert_eq!(update.is_lightweight(), expect_lite);
    let cache = tempfile::tempdir()?;
    let package = download(&update, cache.path())?;
    package.verify(package.path())?;
    assert_eq!(package.full_package.is_some(), expect_lite);
    eprintln!("verified {} bytes for {}", update.size_bytes(), update.name);
    package.remove()?;
    Ok(())
}

#[test]
fn windows_updates_require_a_verified_full_fallback_and_the_exact_runtime() {
    let target = Target::WindowsNsis;
    let runtime = tempfile::tempdir().unwrap();
    let dll = runtime.path().join("libmpv-2.dll");
    assert_eq!(runtime_digest(&dll), None);
    fs::write(&dll, b"expected").unwrap();
    let hash = runtime_digest(&dll).unwrap();
    let lite = format!("SassyPlayer_2.3.1_x64-update-{hash}.exe");
    let list =
        |files| serde_json::from_value::<Release>(release("v2.3.1", false, false, files)).unwrap();
    let full_names = names("2.3.1", target, "x86_64");
    let lite_names = signed(&lite, 10);
    let select = |assets| {
        latest_update(
            &[list(assets)],
            [2, 3, 0],
            target,
            "x86_64",
            &Source::GitHub,
        )
        .map(|(_, v)| v)
    };
    assert!(select(lite_names.clone()).is_none());
    let full = select(full_names.clone()).unwrap();
    let mut files = full_names;
    files.extend_from_slice(&lite_names[..2]);
    assert!(
        full.clone()
            .prefer_lite(&list(files.clone()), &hash)
            .full_package()
            .is_none()
    );
    files.push(lite_names[2].clone());
    let both = list(files);
    let preferred = full.clone().prefer_lite(&both, &hash);
    assert_eq!(preferred.size_bytes(), 10);
    assert_eq!(preferred.name, lite);
    let fallback = preferred.full_package().unwrap();
    assert_eq!(fallback.name, full.name);
    assert!(fallback.full_package().is_none());
    fs::write(&dll, b"tampered").unwrap();
    assert!(
        full.prefer_lite(&both, &runtime_digest(&dll).unwrap())
            .full_package()
            .is_none()
    );
}

#[test]
fn chooses_the_newest_complete_stable_package_for_the_target() {
    let target = Target::LinuxDeb;
    let arch = "x86_64";
    let releases = [
        release("v3.0.0", true, false, names("3.0.0", target, arch)),
        release("v2.0.9", true, false, names("2.0.9", target, arch)),
        release("v2.0.8", false, true, names("2.0.8", target, arch)),
        release("v2.0.07", false, false, names("2.0.7", target, arch)),
        release("v2.0.7-rc.1", false, false, names("2.0.7", target, arch)),
        release(
            "v2.0.6",
            false,
            false,
            names("2.0.6", Target::LinuxAppImage, arch),
        ),
        release(
            "v2.0.5",
            false,
            false,
            vec![asset("SassyPlayer_2.0.5_amd64.deb", 100)],
        ),
        // A release without a signature is never offered.
        release(
            "v2.1.0",
            false,
            false,
            names("2.1.0", target, arch)[..2].to_vec(),
        ),
        release("v2.0.1", false, false, names("2.0.1", target, arch)),
        release("v2.0.4", false, false, names("2.0.4", target, arch)),
        release("v2.0.0", false, false, names("2.0.0", target, arch)),
        release("v1.6.10", false, false, names("1.6.10", target, arch)),
    ]
    .into_iter()
    .map(|value| serde_json::from_value::<Release>(value).unwrap());

    let (_, update) = latest_update(
        &releases.collect::<Vec<_>>(),
        [2, 0, 0],
        target,
        arch,
        &Source::GitHub,
    )
    .unwrap();
    assert_eq!(update.version, "2.0.4");
    assert_eq!(update.name, "SassyPlayer_2.0.4_amd64.deb");
}

#[test]
fn matches_each_package_and_architecture_by_exact_name() {
    let packages = [
        (Target::WindowsNsis, "x86_64", "x64-setup.exe"),
        (Target::MacDmg, "aarch64", "arm64.dmg"),
        (Target::MacDmg, "x86_64", "x64.dmg"),
        (Target::LinuxDeb, "x86_64", "amd64.deb"),
        (Target::LinuxAppImage, "x86_64", "amd64.AppImage"),
    ];
    for (target, arch, suffix) in packages {
        assert_eq!(
            target.asset_name("2.0.1", arch).unwrap(),
            format!("SassyPlayer_2.0.1_{suffix}")
        );
    }
    assert!(Target::WindowsNsis.asset_name("2.0.1", "aarch64").is_none());
    assert!(Target::LinuxDeb.asset_name("2.0.1", "aarch64").is_none());
}

#[test]
fn restricts_redirects_and_test_origins() {
    assert!(
        Source::GitHub
            .allows(&Url::parse("https://release-assets.githubusercontent.com/f").unwrap())
    );
    for url in [
        "http://github.com/file",
        "https://github.com:8443/file",
        "https://github.com.evil.example/file",
        "https://api.github.com@evil.example/file",
        "https://token@github.com/file",
    ] {
        assert!(!Source::GitHub.allows(&Url::parse(url).unwrap()));
    }

    let source = Source::local("http://127.0.0.1:4444").unwrap();
    assert!(source.allows(&Url::parse("http://127.0.0.1:4444/file").unwrap()));
    assert!(!source.allows(&Url::parse("http://127.0.0.1:4445/file").unwrap()));
    assert!(Source::local("http://[::1]:4444").is_ok());
    for url in [
        "http://localhost:4444",
        "http://127.0.0.1",
        "http://127.0.0.1:4444/file",
        "https://127.0.0.1:4444",
        "http://127.0.0.1:4444?key=value",
        "http://0.0.0.0:4444",
    ] {
        assert!(Source::local(url).is_err());
    }
}

#[test]
fn verifies_download_and_rechecks_the_staged_file() {
    let (source, server) = serve_package(INSTALLER, INSTALLER.len());
    let directory = tempfile::tempdir().unwrap();
    let update = available(source);
    let mut progress = Vec::new();
    let download = download_with_progress(&update, directory.path(), |n| progress.push(n)).unwrap();
    assert_eq!(progress.last(), Some(&update.size_bytes()));
    assert!(progress.windows(2).all(|pair| pair[0] < pair[1]));
    server.join().unwrap();

    assert_eq!(download.path().file_name().unwrap(), INSTALLER_NAME);
    assert_eq!(fs::read(download.path()).unwrap(), INSTALLER);
    download.verify(download.path()).unwrap();

    fs::write(download.path(), b"modified package").unwrap();
    assert!(download.verify(download.path()).is_err());
    download.remove().unwrap();
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn streaming_progress_does_not_bypass_verification() {
    let data = vec![7; 100_000];
    let mut received = Vec::new();
    let result = verify_body(
        &mut data.as_slice(),
        &mut io::sink(),
        data.len() as u64,
        [0; 32],
        |n| received.push(n),
    );
    assert!(result.is_err());
    assert!(received.len() > 1);
    assert_eq!(received.last(), Some(&100_000));
}

#[test]
fn rejects_corrupted_or_interrupted_downloads_and_removes_partial_files() {
    let directory = tempfile::tempdir().unwrap();
    for bytes in [b"modified package".as_slice(), b"partial".as_slice()] {
        let (source, server) = serve_package(bytes, INSTALLER.len());
        assert!(download(&available(source), directory.path()).is_err());
        server.join().unwrap();
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}

#[test]
fn reports_an_offline_feed_as_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let source = Source::local(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    // Reserve the port so a parallel release fixture cannot claim it between
    // bind and connect. Disconnect without sending an HTTP response.
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        drop(stream);
    });
    assert!(check_from([2, 0, 0], Target::LinuxAppImage, "x86_64", source).is_err());
    server.join().unwrap();
}

#[test]
fn checksum_requires_the_exact_filename_and_a_single_sha256() {
    let digest = hex::encode(Sha256::digest(INSTALLER));
    for invalid in [
        format!("{digest}  wrong.AppImage\n"),
        format!("{digest}  {INSTALLER_NAME}\n{digest}  other.AppImage\n"),
        format!("xx  {INSTALLER_NAME}\n"),
        format!("{digest}  /tmp/{INSTALLER_NAME}\n"),
    ] {
        assert!(parse_checksum(invalid.as_bytes(), INSTALLER_NAME).is_err());
    }
    assert!(
        parse_checksum(
            format!("{digest} *{INSTALLER_NAME}\r\n").as_bytes(),
            INSTALLER_NAME
        )
        .is_ok()
    );
}

fn available(source: Source) -> Update {
    check_from([2, 0, 0], Target::LinuxAppImage, "x86_64", source)
        .unwrap()
        .unwrap()
}

fn serve_package(bytes: &'static [u8], content_length: usize) -> (Source, thread::JoinHandle<()>) {
    serve_version("2.0.1", INSTALLER_NAME, bytes, content_length, sign)
}

fn serve_version(
    version: &'static str,
    name: &'static str,
    bytes: &'static [u8],
    content_length: usize,
    signer: fn(&[u8]) -> Vec<u8>,
) -> (Source, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let source = Source::local(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let thread = thread::spawn(move || {
        let digest = hex::encode(Sha256::digest(INSTALLER));
        let checksum = format!("{digest}  {name}\n");
        let checksum_name = format!("{name}.sha256");
        let signature_name = format!("{checksum_name}.sig");
        let signature = signer(checksum.as_bytes());
        let release_list = serde_json::to_vec(&vec![release(
            &format!("v{version}"),
            false,
            false,
            vec![
                asset(name, INSTALLER.len()),
                asset(&checksum_name, checksum.len()),
                asset(&signature_name, 64),
            ],
        )])
        .unwrap();
        let expected_responses = [
            (
                format!("/{RELEASE_PATH}?per_page=100&page=1"),
                release_list.as_slice(),
                release_list.len(),
            ),
            (
                format!("/{DOWNLOAD_PATH}/v{version}/{checksum_name}"),
                checksum.as_bytes(),
                checksum.len(),
            ),
            (
                format!("/{DOWNLOAD_PATH}/v{version}/{signature_name}"),
                signature.as_slice(),
                signature.len(),
            ),
            (
                format!("/{DOWNLOAD_PATH}/v{version}/{name}"),
                bytes,
                content_length,
            ),
        ];
        for (path, body, size) in expected_responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = BufReader::new(&stream);
            let mut line = String::new();
            request.read_line(&mut line).unwrap();
            assert_eq!(line.split_ascii_whitespace().nth(1).unwrap(), path);
            loop {
                line.clear();
                let read = request.read_line(&mut line).unwrap();
                if line == "\r\n" || read == 0 {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });
    (source, thread)
}

#[test]
fn a_new_major_version_is_a_normal_update() {
    let (source, server) = serve_version(
        "4.0.0",
        "SassyPlayer_4.0.0_amd64.AppImage",
        INSTALLER,
        INSTALLER.len(),
        sign,
    );
    let update = check_from([3, 10, 2], Target::LinuxAppImage, "x86_64", source)
        .unwrap()
        .unwrap();
    assert_eq!(update.version, "4.0.0");
    let cache = tempfile::tempdir().unwrap();
    let downloaded = download(&update, cache.path()).unwrap();
    server.join().unwrap();
    downloaded.verify(downloaded.path()).unwrap();
    downloaded.remove().unwrap();
}

#[test]
fn an_update_signed_by_someone_else_is_refused_before_the_package_is_fetched() {
    let stranger = |message: &[u8]| {
        let random = SystemRandom::new();
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(algorithm, pkcs8.as_ref(), &random).unwrap();
        key.sign(&random, message).unwrap().as_ref().to_vec()
    };
    let empty = |_: &[u8]| vec![0; 64];
    let other_file = |_: &[u8]| sign(b"another checksum file");
    for signer in [stranger as fn(&[u8]) -> Vec<u8>, empty, other_file] {
        let (source, server) =
            serve_version("2.0.1", INSTALLER_NAME, INSTALLER, INSTALLER.len(), signer);
        let cache = tempfile::tempdir().unwrap();
        let error = download(&available(source), cache.path()).unwrap_err();
        assert!(error.to_string().contains("not signed"), "{error:#}");
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
        // The server still waits for the package request that never came.
        drop(server);
    }
}

/// Signed once with `tools/release/signing.ps1`, so the script and the app cannot drift apart.
#[test]
fn the_key_in_the_app_accepts_a_signature_from_the_release_script() {
    let key = hex::decode(include_str!("update-key.pub").trim()).unwrap();
    let text = "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4  sigtest.bin\n";
    let signature = hex::decode(concat!(
        "d91b9df74e3111afa99feaad6c7cc7f68310872c72f0c583b8491d92ac7c8121",
        "639d2a55cc4b0e2a5b7ea8754319d06230c0271afb3780316b74706b485782f4",
    ))
    .unwrap();
    verify_signature(&key, text.as_bytes(), &signature).unwrap();
    assert!(verify_signature(&key, b"something else", &signature).is_err());
}

#[test]
fn the_news_are_short_plain_lines() {
    let notes = "# Sassy Player 4.0.0\r\n\r\nA big one.\r\n\r\n## Highlights\r\n\r\n- An **equalizer**, press `E`\r\n  over the video.\r\n- Two\r\n- Three\r\n- Four\r\n- Five\r\n\r\n## Install\r\n\r\n- Download it\r\n";
    assert_eq!(
        highlights(notes),
        [
            "An equalizer, press E over the video.",
            "Two",
            "Three",
            "Four"
        ]
    );
    assert!(highlights("No list here.").is_empty());
    let long = highlights(&format!("- {}", "word ".repeat(80)));
    assert!(long[0].chars().count() <= 110 && long[0].ends_with("word…"));
    let own = include_str!("../../../docs/releases/v3.10.2.md");
    assert_eq!(highlights(own).len(), 4);
}
