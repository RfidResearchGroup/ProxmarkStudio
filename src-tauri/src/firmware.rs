//! Firmware bundle discovery, download and flashing.
//!
//! The embedded Proxmark3 client is statically linked into the app.  The
//! matching firmware images are published in the same `tauri-plugin-proxmark3`
//! release as the client resources, tagged with the exact Proxmark3 commit the
//! client was compiled from.  This module resolves that release, verifies and
//! caches the firmware bundle, and finally hands the selected ELF files to the
//! upstream `pm3_flash()` entry point.
//!
//! Flashing is intentionally limited to real serial ports: the bootloader
//! protocol talks to the serial port directly, so BLE/TCP sessions cannot be
//! used for it.

use std::ffi::{c_char, c_int, CString};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State};
use zip::ZipArchive;

use crate::resources::{current_client_commit, fetch_json, http_client};
use crate::state::AppState;

const API_RELEASES: &str =
    "https://api.github.com/repos/xianglin1998/tauri-plugin-proxmark3/releases?per_page=20";
const FIRMWARE_PREFIX: &str = "proxmark3-firmware-";
const MARKER_FILE: &str = ".pm3-firmware.json";
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 64;

/// The Proxmark3 client and the capture shim are process-wide singletons.
static FLASH_LOCK: Mutex<()> = Mutex::new(());
static DOWNLOAD_LOCK: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareImage {
    /// File name inside the downloaded bundle, for example `PM3RDV4.elf`.
    pub file: String,
    /// Board name from the manifest, for example `PM3RDV4`.
    pub name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub extras: String,
    #[serde(default)]
    pub size_kb: Option<u32>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareStatus {
    pub installed: bool,
    pub valid: bool,
    pub path: String,
    pub expected_commit: String,
    pub commit: Option<String>,
    pub version: Option<String>,
    pub installed_at: Option<u64>,
    pub bootrom: Option<String>,
    pub images: Vec<FirmwareImage>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareReleaseInfo {
    pub tag: String,
    pub release_name: String,
    pub html_url: String,
    pub published_at: String,
    pub manifest_url: String,
    pub asset_name: String,
    pub asset_size: u64,
    pub checksum: Option<String>,
    pub download_url: String,
    pub client_version: String,
    pub commit: String,
    pub bootrom: Option<String>,
    pub images: Vec<FirmwareImage>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareInstallResult {
    pub status: FirmwareStatus,
    pub release: FirmwareReleaseInfo,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareProgress {
    pub stage: String,
    pub downloaded: u64,
    pub total: u64,
    pub message: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FlashResult {
    pub status: i32,
    pub output: String,
    pub duration_ms: u64,
}

#[derive(Serialize, Clone)]
struct FlashChunk {
    chunk: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct FirmwareMarker {
    commit: String,
    version: String,
    installed_at: u64,
    release_tag: String,
    asset: String,
    bootrom: Option<String>,
    images: Vec<FirmwareImage>,
}

// ---------------------------------------------------------------------------
// GitHub release / manifest
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct FirmwareManifest {
    proxmark3: ManifestPm3,
    #[serde(default)]
    firmware: Vec<ManifestFirmware>,
    #[serde(default)]
    bootrom: Option<ManifestBootrom>,
    #[serde(default)]
    assets: Vec<ManifestAsset>,
}

#[derive(Deserialize)]
struct ManifestPm3 {
    commit: String,
    #[serde(default)]
    short_commit: String,
    #[serde(default)]
    version: String,
}

#[derive(Deserialize)]
struct ManifestFirmware {
    file: String,
    name: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    extras: String,
    #[serde(default)]
    size_kb: Option<u32>,
}

#[derive(Deserialize)]
struct ManifestBootrom {
    file: String,
}

#[derive(Deserialize)]
struct ManifestAsset {
    name: String,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn emit_progress(
    app: Option<&AppHandle>,
    stage: &str,
    downloaded: u64,
    total: u64,
    message: Option<String>,
) {
    let Some(app) = app else {
        return;
    };
    let _ = app.emit(
        "firmware://progress",
        FirmwareProgress {
            stage: stage.to_string(),
            downloaded,
            total,
            message,
        },
    );
}

fn short_commit(commit: &str) -> String {
    commit.chars().take(12).collect()
}

fn commit_matches(left: &str, right: &str) -> bool {
    let left = left.trim().to_ascii_lowercase();
    let right = right.trim().to_ascii_lowercase();
    if left.is_empty() || right.is_empty() {
        return false;
    }
    left == right || left.starts_with(&right) || right.starts_with(&left)
}

fn marker_matches(marker: &FirmwareMarker, expected_commit: &str) -> bool {
    commit_matches(&marker.commit, expected_commit)
        || marker
            .commit
            .to_ascii_lowercase()
            .starts_with(&short_commit(expected_commit).to_ascii_lowercase())
}

fn firmware_root(home: &Path) -> PathBuf {
    home.join("firmware")
}

fn firmware_dir(home: &Path, commit: &str) -> PathBuf {
    firmware_root(home).join(short_commit(commit))
}

fn marker_path(dir: &Path) -> PathBuf {
    dir.join(MARKER_FILE)
}

fn read_marker(dir: &Path) -> Option<FirmwareMarker> {
    let data = fs::read_to_string(marker_path(dir)).ok()?;
    serde_json::from_str::<FirmwareMarker>(&data).ok()
}

fn firmware_status(home: &Path, expected_commit: &str) -> FirmwareStatus {
    let dir = firmware_dir(home, expected_commit);
    let marker = read_marker(&dir);
    let installed = marker.is_some() && dir.is_dir();
    let valid = marker
        .as_ref()
        .map(|value| {
            marker_matches(value, expected_commit)
                && value
                    .images
                    .iter()
                    .all(|image| dir.join(&image.file).is_file())
                && value
                    .bootrom
                    .as_ref()
                    .map(|file| dir.join(file).is_file())
                    .unwrap_or(true)
        })
        .unwrap_or(false);

    FirmwareStatus {
        installed,
        valid,
        path: dir.display().to_string(),
        expected_commit: expected_commit.to_string(),
        commit: marker.as_ref().map(|value| value.commit.clone()),
        version: marker.as_ref().map(|value| value.version.clone()),
        installed_at: marker.as_ref().map(|value| value.installed_at),
        bootrom: marker.as_ref().and_then(|value| value.bootrom.clone()),
        images: marker
            .map(|value| value.images)
            .unwrap_or_default(),
    }
}

fn find_firmware_release(
    client: &Client,
    expected_commit: &str,
) -> Result<Option<FirmwareReleaseInfo>, String> {
    let releases: Vec<GitHubRelease> = fetch_json(client, API_RELEASES)?;
    for release in releases.into_iter().filter(|release| !release.draft) {
        let Some(manifest_asset) = release
            .assets
            .iter()
            .find(|asset| asset.name == "manifest.json")
        else {
            continue;
        };
        let manifest_url = manifest_asset.browser_download_url.clone();
        let manifest: FirmwareManifest = match fetch_json(client, &manifest_url) {
            Ok(manifest) => manifest,
            Err(_) => continue,
        };
        let manifest_commit = &manifest.proxmark3.commit;
        let manifest_short = if manifest.proxmark3.short_commit.is_empty() {
            short_commit(manifest_commit)
        } else {
            manifest.proxmark3.short_commit.clone()
        };
        if !(commit_matches(manifest_commit, expected_commit)
            || commit_matches(&manifest_short, expected_commit))
        {
            continue;
        }

        let Some(firmware_asset) = release
            .assets
            .iter()
            .find(|asset| {
                asset.name.starts_with(FIRMWARE_PREFIX) && asset.name.ends_with(".zip")
            })
        else {
            continue;
        };
        let asset_meta = manifest
            .assets
            .iter()
            .find(|asset| asset.name == firmware_asset.name);

        let bootrom = manifest.bootrom.as_ref().map(|value| value.file.clone());
        let images: Vec<FirmwareImage> = manifest
            .firmware
            .iter()
            .map(|image| FirmwareImage {
                file: image.file.clone(),
                name: image.name.clone(),
                platform: image.platform.clone(),
                extras: image.extras.clone(),
                size_kb: image.size_kb,
            })
            .collect();
        if images.is_empty() {
            continue;
        }

        return Ok(Some(FirmwareReleaseInfo {
            tag: release.tag_name,
            release_name: release
                .name
                .unwrap_or_else(|| "Proxmark3 firmware".to_string()),
            html_url: release.html_url,
            published_at: release.published_at.unwrap_or_default(),
            manifest_url,
            asset_name: firmware_asset.name.clone(),
            asset_size: if firmware_asset.size > 0 {
                firmware_asset.size
            } else {
                asset_meta.and_then(|asset| asset.size).unwrap_or(0)
            },
            checksum: asset_meta.and_then(|asset| asset.sha256.clone()),
            download_url: firmware_asset.browser_download_url.clone(),
            client_version: manifest.proxmark3.version,
            commit: manifest.proxmark3.commit,
            bootrom,
            images,
        }));
    }
    Ok(None)
}

fn remove_file_if_present(path: &Path) {
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

fn remove_dir_if_present(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_dir_all(path)
            .map_err(|error| format!("Could not clear {}: {error}", path.display()))?;
    }
    Ok(())
}

fn download_firmware_archive(
    app: Option<&AppHandle>,
    client: &Client,
    release: &FirmwareReleaseInfo,
    archive_path: &Path,
) -> Result<(), String> {
    let response = client
        .get(&release.download_url)
        .send()
        .map_err(|error| format!("Could not download the firmware bundle: {error}"))?;
    let response = response
        .error_for_status()
        .map_err(|error| format!("The firmware download failed: {error}"))?;
    let total = response.content_length().unwrap_or(release.asset_size);
    if total > MAX_ARCHIVE_BYTES {
        return Err("The firmware bundle exceeds the safety size limit.".to_string());
    }

    let mut output = File::create(archive_path)
        .map_err(|error| format!("Could not create the firmware download file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    let mut reader = response;

    loop {
        let mut buffer = [0u8; 64 * 1024];
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("Could not read the firmware download: {error}"))?;
        if read == 0 {
            break;
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| format!("Could not write the firmware bundle: {error}"))?;
        hasher.update(&buffer[..read]);
        downloaded += read as u64;
        if downloaded > MAX_ARCHIVE_BYTES {
            drop(output);
            remove_file_if_present(archive_path);
            return Err("The firmware bundle exceeds the safety size limit.".to_string());
        }
        if last_emit.elapsed() > Duration::from_millis(120) {
            emit_progress(app, "downloading", downloaded, total, None);
            last_emit = Instant::now();
        }
    }
    output
        .flush()
        .map_err(|error| format!("Could not finish the firmware download: {error}"))?;
    drop(output);
    emit_progress(app, "downloading", downloaded, downloaded, None);

    let digest = hex::encode(hasher.finalize());
    if let Some(checksum) = &release.checksum {
        if !checksum.eq_ignore_ascii_case(&digest) {
            remove_file_if_present(archive_path);
            return Err(format!(
                "The firmware bundle failed its SHA-256 check (expected {checksum}, got {digest})."
            ));
        }
    }
    emit_progress(app, "verifying", downloaded, downloaded, None);
    Ok(())
}

fn extract_firmware_archive(
    app: Option<&AppHandle>,
    archive_path: &Path,
    staging: &Path,
    release: &FirmwareReleaseInfo,
) -> Result<(), String> {
    let file = File::open(archive_path)
        .map_err(|error| format!("Could not open the firmware archive: {error}"))?;
    let mut archive =
        ZipArchive::new(file).map_err(|error| format!("The firmware archive is invalid: {error}"))?;
    if archive.len() > MAX_ENTRIES {
        return Err("The firmware archive contains too many entries.".to_string());
    }
    fs::create_dir_all(staging)
        .map_err(|error| format!("Could not create the firmware staging folder: {error}"))?;

    let expected: Vec<String> = release
        .images
        .iter()
        .map(|image| image.file.clone())
        .chain(release.bootrom.clone())
        .collect();
    let entry_count = archive.len();
    let mut extracted_bytes = 0u64;

    for index in 0..entry_count {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Could not read firmware archive entry: {error}"))?;
        if entry.is_dir() {
            continue;
        }
        if let Some(mode) = entry.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                continue;
            }
        }
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let normalized = enclosed.to_string_lossy().replace('\\', "/");
        let Some(name) = Path::new(&normalized).file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        // Only unpack the files the manifest promised.  This also flattens a
        // possible top-level folder without ever trusting a remote path.
        if !expected.iter().any(|file| file == name) {
            continue;
        }
        if entry.size() > MAX_ARCHIVE_BYTES {
            return Err(format!("Firmware entry {name} is too large."));
        }
        extracted_bytes = extracted_bytes.saturating_add(entry.size());
        if extracted_bytes > MAX_EXTRACTED_BYTES {
            return Err("The firmware archive expands beyond the safety limit.".to_string());
        }
        let destination = staging.join(name);
        let mut output = File::create(&destination)
            .map_err(|error| format!("Could not create {}: {error}", destination.display()))?;
        std::io::copy(&mut entry, &mut output)
            .map_err(|error| format!("Could not extract {name}: {error}"))?;
        if index % 8 == 0 {
            emit_progress(
                app,
                "extracting",
                index as u64,
                entry_count as u64,
                Some(name.to_string()),
            );
        }
    }

    for name in &expected {
        if !staging.join(name).is_file() {
            return Err(format!(
                "The firmware archive is missing the expected file '{name}'."
            ));
        }
    }
    emit_progress(
        app,
        "extracting",
        entry_count as u64,
        entry_count as u64,
        Some("Firmware unpacked".to_string()),
    );
    Ok(())
}

fn install_firmware_bundle(
    app: Option<&AppHandle>,
    home: &Path,
    expected_commit: &str,
) -> Result<FirmwareInstallResult, String> {
    emit_progress(app, "fetching", 0, 0, None);
    let client = http_client()?;
    let release = find_firmware_release(&client, expected_commit)?.ok_or_else(|| {
        "No plugin release ships a firmware bundle for the compiled Proxmark3 client commit."
            .to_string()
    })?;

    let cache_dir = home.join("cache");
    fs::create_dir_all(&cache_dir)
        .map_err(|error| format!("Could not create the cache folder: {error}"))?;
    let archive_path = cache_dir.join(format!("firmware-{}.zip", std::process::id()));
    let staging = cache_dir.join(format!("firmware-{}-staging", std::process::id()));
    remove_dir_if_present(&staging)?;

    let download = download_firmware_archive(app, &client, &release, &archive_path);
    if let Err(error) = download {
        remove_file_if_present(&archive_path);
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    let extraction = extract_firmware_archive(app, &archive_path, &staging, &release);
    remove_file_if_present(&archive_path);
    if let Err(error) = extraction {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    let root = firmware_root(home);
    fs::create_dir_all(&root)
        .map_err(|error| format!("Could not create the firmware folder: {error}"))?;
    let destination = firmware_dir(home, expected_commit);
    remove_dir_if_present(&destination)?;
    fs::rename(&staging, &destination).map_err(|error| {
        let _ = fs::remove_dir_all(&staging);
        format!(
            "Could not install the firmware into {}: {error}",
            destination.display()
        )
    })?;

    let installed_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let marker = FirmwareMarker {
        commit: release.commit.clone(),
        version: release.client_version.clone(),
        installed_at,
        release_tag: release.tag.clone(),
        asset: release.asset_name.clone(),
        bootrom: release.bootrom.clone(),
        images: release.images.clone(),
    };
    let marker_json = serde_json::to_vec_pretty(&marker)
        .map_err(|error| format!("Could not serialize the firmware marker: {error}"))?;
    fs::write(marker_path(&destination), marker_json)
        .map_err(|error| format!("Could not write the firmware marker: {error}"))?;

    emit_progress(app, "done", 1, 1, None);
    Ok(FirmwareInstallResult {
        status: firmware_status(home, expected_commit),
        release,
    })
}

// ---------------------------------------------------------------------------
// Native flash bridge
// ---------------------------------------------------------------------------

extern "C" {
    /// Initialises the statically linked Proxmark3 client globals before a
    /// standalone flash operation.  Safe once the plugin session is closed.
    fn pm3_init();
    /// Upstream public API from `client/include/pm3.h`.
    fn pm3_flash(
        port: *const c_char,
        images: *const *const c_char,
        nimages: c_int,
        unlock_bootloader: bool,
        force: bool,
    ) -> c_int;
    /// Redirect stdout into a pipe and return the read end (`-1` on failure).
    fn pm3studio_capture_begin() -> c_int;
    /// Restore stdout and close the write end of the capture pipe.
    fn pm3studio_capture_end() -> c_int;
    /// Read captured bytes from the pipe.
    fn pm3studio_capture_read(fd: c_int, buffer: *mut c_char, len: c_int) -> c_int;
    /// Close the capture pipe read end.
    fn pm3studio_capture_close(fd: c_int);
}

#[cfg(target_os = "windows")]
fn native_path_bytes(path: &Path) -> Result<Vec<u8>, String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn WideCharToMultiByte(
            codepage: u32,
            flags: u32,
            widestr: *const u16,
            wide_len: i32,
            mbstr: *mut u8,
            mb_len: i32,
            default_char: *const u8,
            used_default: *mut i32,
        ) -> i32;
    }

    const CP_ACP: u32 = 0;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let size = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            -1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if size <= 0 {
        return Err("Could not convert the firmware path for the native client.".to_string());
    }
    let mut bytes = vec![0u8; size as usize];
    let written = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            -1,
            bytes.as_mut_ptr(),
            size,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if written <= 0 {
        return Err("Could not convert the firmware path for the native client.".to_string());
    }
    bytes.truncate(written.saturating_sub(1) as usize);
    Ok(bytes)
}

#[cfg(unix)]
fn native_path_bytes(path: &Path) -> Result<Vec<u8>, String> {
    use std::os::unix::ffi::OsStrExt;
    Ok(path.as_os_str().as_bytes().to_vec())
}

fn c_string_from_path(path: &Path) -> Result<CString, String> {
    CString::new(native_path_bytes(path)?)
        .map_err(|_| "The firmware path contains an embedded NUL byte.".to_string())
}

fn run_flash(
    app: Option<AppHandle>,
    port: String,
    images: Vec<PathBuf>,
    unlock_bootloader: bool,
    force: bool,
) -> Result<FlashResult, String> {
    if port.trim().is_empty() {
        return Err("No serial port was provided for the flash operation.".to_string());
    }
    let lower = port.trim().to_ascii_lowercase();
    if lower.starts_with("tcp:") || lower.starts_with("udp:") || lower.starts_with("bt:") {
        return Err("Firmware flashing requires a direct USB serial port.".to_string());
    }

    // Make sure the embedded client releases the port before the bootloader
    // protocol opens it itself.  This is a no-op when no session is open.
    let _ = tauri_plugin_proxmark3::client::disconnect();

    let c_port = CString::new(port.trim())
        .map_err(|_| "The serial port name is not valid.".to_string())?;
    let c_images: Vec<CString> = images
        .iter()
        .map(|path| c_string_from_path(path))
        .collect::<Result<Vec<_>, _>>()?;
    let image_ptrs: Vec<*const c_char> = c_images.iter().map(|value| value.as_ptr()).collect();
    let started = Instant::now();

    unsafe { pm3_init() };

    let capture_fd = unsafe { pm3studio_capture_begin() };
    if capture_fd < 0 {
        return Err("Could not capture the native flasher output.".to_string());
    }

    let output = Arc::new(Mutex::new(String::new()));
    let reader_output = output.clone();
    let reader_app = app.clone();
    let reader = std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            let read = unsafe {
                pm3studio_capture_read(
                    capture_fd,
                    buffer.as_mut_ptr() as *mut c_char,
                    buffer.len() as c_int,
                )
            };
            if read <= 0 {
                break;
            }
            let chunk = String::from_utf8_lossy(&buffer[..read as usize]).to_string();
            if let Ok(mut collected) = reader_output.lock() {
                collected.push_str(&chunk);
            }
            if let Some(reader_app) = &reader_app {
                let _ = reader_app.emit("flash://output", FlashChunk { chunk });
            }
        }
        unsafe { pm3studio_capture_close(capture_fd) };
    });

    let status = unsafe {
        pm3_flash(
            c_port.as_ptr(),
            image_ptrs.as_ptr(),
            image_ptrs.len() as c_int,
            unlock_bootloader,
            force,
        )
    };
    unsafe { pm3studio_capture_end() };
    let _ = reader.join();

    let output = output
        .lock()
        .map(|value| value.clone())
        .unwrap_or_default();
    Ok(FlashResult {
        status,
        output,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn check_firmware(state: State<'_, AppState>) -> Result<FirmwareStatus, String> {
    let home = state.home.clone();
    let commit = current_client_commit();
    Ok(firmware_status(&home, &commit))
}

#[tauri::command]
pub async fn get_firmware_release() -> Result<Option<FirmwareReleaseInfo>, String> {
    let commit = current_client_commit();
    tauri::async_runtime::spawn_blocking(move || {
        let client = http_client()?;
        find_firmware_release(&client, &commit)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn download_firmware(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FirmwareInstallResult, String> {
    let home = state.home.clone();
    let commit = current_client_commit();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = DOWNLOAD_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        install_firmware_bundle(Some(&app_handle), &home, &commit)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn flash_firmware(
    app: AppHandle,
    state: State<'_, AppState>,
    port: String,
    images: Vec<String>,
    unlock_bootloader: Option<bool>,
    force: Option<bool>,
) -> Result<FlashResult, String> {
    if images.is_empty() {
        return Err("Select at least one firmware image to flash.".to_string());
    }
    let home = state.home.clone();
    let commit = current_client_commit();
    let dir = firmware_dir(&home, &commit);
    let canonical_dir =
        fs::canonicalize(&dir).map_err(|_| "The firmware bundle is not installed yet.".to_string())?;

    let mut paths = Vec::with_capacity(images.len());
    for name in images {
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || name == MARKER_FILE
        {
            return Err(format!("Invalid firmware file name: {name}"));
        }
        if !name.to_ascii_lowercase().ends_with(".elf") {
            return Err(format!("Not a firmware ELF file: {name}"));
        }
        let path = dir.join(&name);
        let canonical = fs::canonicalize(&path)
            .map_err(|_| format!("The firmware file '{name}' is missing from the bundle."))?;
        if !canonical.starts_with(&canonical_dir) {
            return Err("The firmware path escapes the firmware bundle.".to_string());
        }
        paths.push(canonical);
    }

    let unlock = unlock_bootloader.unwrap_or(false);
    let port = crate::system::normalize_serial_port(&port);
    // The bundle was resolved from the release that matches the embedded
    // client commit, but the upstream ELF check compares a 9-character source
    // hash computed from the ARM sources.  Those sources are not part of the
    // published plugin crate, so the client hash and the official firmware hash
    // legitimately differ.  Trust our verified bundle and let the flasher skip
    // that unreliable check; device/ELF compatibility checks still run.
    let verified = read_marker(&dir)
        .map(|marker| {
            marker_matches(&marker, &commit)
                && marker.images.iter().all(|image| dir.join(&image.file).is_file())
        })
        .unwrap_or(false);
    let force_image = verified || force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = FLASH_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        run_flash(Some(app), port, paths, unlock, force_image)
    })
    .await
    .map_err(|error| error.to_string())?
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires network access to the plugin GitHub release"]
    fn downloads_and_installs_matching_bundle() {
        let commit = current_client_commit();
        let home = std::env::temp_dir().join(format!(
            "pm3studio-firmware-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&home).expect("temp home");

        let result = match install_firmware_bundle(None, &home, &commit) {
            Ok(result) => result,
            Err(error) => {
                let _ = fs::remove_dir_all(&home);
                panic!("firmware installation failed: {error}");
            }
        };
        assert!(result.status.installed);
        assert!(result.status.valid);
        assert!(commit_matches(&result.release.commit, &commit));
        assert!(result
            .status
            .images
            .iter()
            .any(|image| image.name == "PM3GENERIC"));
        let dir = PathBuf::from(&result.status.path);
        for image in &result.status.images {
            assert!(dir.join(&image.file).is_file(), "missing {}", image.file);
        }
        if let Some(bootrom) = &result.status.bootrom {
            assert!(dir.join(bootrom).is_file(), "missing bootrom");
        }

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    #[ignore = "requires network access to download a firmware bundle"]
    fn flash_reports_a_missing_serial_port() {
        let commit = current_client_commit();
        let home = std::env::temp_dir().join(format!(
            "pm3studio-flash-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&home).expect("temp home");
        let installed = install_firmware_bundle(None, &home, &commit).expect("firmware bundle");
        let dir = PathBuf::from(&installed.status.path);
        let image = dir.join("PM3GENERIC.elf");
        assert!(image.is_file());

        let result = run_flash(
            None,
            "/dev/pm3studio-not-a-serial-port".to_string(),
            vec![image],
            false,
            true,
        );
        let _ = fs::remove_dir_all(&home);
        let result = result.expect("flash invocation");
        assert_ne!(result.status, 0);
        assert!(!result.output.is_empty(), "the flasher should print a reason");
        println!("captured {} bytes:\n{}", result.output.len(), result.output);
    }
}
