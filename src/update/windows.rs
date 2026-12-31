//! Download and replace-and-restart support for the Windows x64 executable.
//!
//! A running executable cannot be overwritten on Windows. The installed copy
//! is therefore copied to the temp directory and started as a tiny update
//! helper. It waits for Envelist to close, swaps in the verified executable,
//! and starts it again. The user has to approve both the download and the
//! restart.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::Context;
use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

use crate::update::{WindowsExe, current_version};

const HELPER_FLAG: &str = "--apply-update";
const HELPER_PREFIX: &str = "envelist-update-helper-";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_UPDATE_BYTES: u64 = 256 * 1024 * 1024;
const READ_CHUNK: usize = 64 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const WAIT_FOR_EXIT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Downloading {
        version: String,
        received: u64,
        total: u64,
    },
    Cancelling {
        version: String,
        received: u64,
        total: u64,
    },
    /// The executable is in the staging folder and its checksum matched. It
    /// has not replaced anything yet.
    Ready {
        version: String,
        /// Why the last attempt to start the helper failed. The download is
        /// still available to try again or discard.
        install_error: Option<String>,
    },
    /// The helper has been started and the window has been asked to close.
    Installing,
    Failed(String),
}

pub enum Notice {
    DownloadFinished { version: String },
}

#[derive(Debug)]
enum DownloadEvent {
    Progress {
        received: u64,
        total: u64,
    },
    Finished {
        version: String,
        executable: PathBuf,
    },
    Cancelled,
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    state: State,
    rx: Option<Receiver<DownloadEvent>>,
    cancel: Option<Arc<AtomicBool>>,
    executable: Option<PathBuf>,
}

impl Updater {
    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            State::Downloading { .. }
                | State::Cancelling { .. }
                | State::Ready { .. }
                | State::Installing
        )
    }

    /// Starts downloading after the user has approved the download prompt.
    /// Progress and completion are picked up by [`Self::poll`].
    pub fn start_download(&mut self, version: &str, asset: &WindowsExe, ctx: &Context) -> bool {
        if self.is_busy() {
            return false;
        }
        let Some(expected_digest) = asset.sha256.clone() else {
            self.fail("This release does not publish the SHA-256 digest needed to verify the update. Use the release page instead.");
            return false;
        };
        if asset.size == 0 || asset.size > MAX_UPDATE_BYTES {
            self.fail(
                "This release has an unexpected download size. Use the release page instead.",
            );
            return false;
        }

        let root = match update_root() {
            Ok(root) => root,
            Err(err) => {
                self.fail(err);
                return false;
            }
        };
        if let Err(err) = reset_staging(&root) {
            self.fail(err);
            return false;
        }
        let part = root.join("envelist.exe.part");
        let executable = root.join("envelist.exe");
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker_ctx = ctx.clone();
        let url = asset.url.clone();
        let size = asset.size;
        let worker_version = version.to_owned();

        self.rx = Some(rx);
        self.cancel = Some(cancel);
        self.executable = None;
        self.state = State::Downloading {
            version: version.to_owned(),
            received: 0,
            total: size,
        };

        thread::spawn(move || {
            let event = match download_to(
                &url,
                size,
                &expected_digest,
                &part,
                &executable,
                &worker_cancel,
                &tx,
                &worker_ctx,
            ) {
                Ok(()) => DownloadEvent::Finished {
                    version: worker_version,
                    executable,
                },
                Err(DownloadFailure::Cancelled) => DownloadEvent::Cancelled,
                Err(DownloadFailure::Message(err)) => {
                    let _ = fs::remove_file(&part);
                    DownloadEvent::Failed(err)
                }
            };
            let _ = tx.send(event);
            worker_ctx.request_repaint();
        });
        true
    }

    /// Applies worker events that have arrived. A completed download returns
    /// a notice so the caller can ask the user whether to restart.
    pub fn poll(&mut self) -> Option<Notice> {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = self.rx.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        let mut notice = None;
        for event in events {
            match event {
                DownloadEvent::Progress { received, total } => {
                    if let State::Downloading {
                        received: current,
                        total: known,
                        ..
                    } = &mut self.state
                    {
                        *current = received;
                        *known = total;
                    }
                }
                DownloadEvent::Finished {
                    version,
                    executable,
                } => {
                    let cancelled = self
                        .cancel
                        .as_ref()
                        .is_some_and(|cancel| cancel.load(Ordering::Relaxed));
                    self.finish_worker();
                    if cancelled {
                        if let Some(staging) = executable.parent() {
                            let _ = fs::remove_dir_all(staging);
                        }
                        self.executable = None;
                        self.state = State::Idle;
                        continue;
                    }
                    self.executable = Some(executable);
                    self.state = State::Ready {
                        version: version.clone(),
                        install_error: None,
                    };
                    notice = Some(Notice::DownloadFinished { version });
                }
                DownloadEvent::Cancelled => {
                    self.finish_worker();
                    self.executable = None;
                    self.state = State::Idle;
                }
                DownloadEvent::Failed(err) => {
                    self.finish_worker();
                    self.executable = None;
                    self.state = State::Failed(err);
                }
            }
        }
        if disconnected && self.rx.is_some() {
            self.fail("The update download stopped unexpectedly.");
        }
        notice
    }

    pub fn cancel_download(&mut self) {
        if let State::Downloading {
            version,
            received,
            total,
        } = self.state.clone()
            && let Some(cancel) = &self.cancel
        {
            cancel.store(true, Ordering::Relaxed);
            self.state = State::Cancelling {
                version,
                received,
                total,
            };
        }
    }

    /// Forgets a downloaded executable and removes its staging folder. The
    /// installed application is not touched.
    pub fn discard(&mut self) {
        if !matches!(self.state, State::Ready { .. }) {
            return;
        }
        if let Some(executable) = self.executable.take()
            && let Some(staging) = executable.parent()
        {
            let _ = fs::remove_dir_all(staging);
        }
        self.state = State::Idle;
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.executable = None;
        self.state = State::Failed(message.into());
    }

    pub fn clear_failure(&mut self) {
        if matches!(self.state, State::Failed(_)) {
            self.state = State::Idle;
        }
    }

    pub fn set_install_error(&mut self, message: String) {
        if let State::Ready { install_error, .. } = &mut self.state {
            *install_error = Some(message);
        }
    }

    /// Copies the installed executable to a helper, records a rollback copy,
    /// and starts the helper. The caller still has to save settings and close
    /// the window; until then the helper waits for this process to exit.
    pub fn start_install(&mut self) -> Result<(), String> {
        let State::Ready { version, .. } = &self.state else {
            return Err("There is no downloaded update ready to install.".to_owned());
        };
        let version = version.clone();
        let Some(executable) = self.executable.as_ref() else {
            self.fail("The downloaded update is no longer available. Download it again.");
            return Err("The downloaded update is no longer available.".to_owned());
        };
        match launch_helper(executable) {
            Ok(()) => {
                self.state = State::Installing;
                Ok(())
            }
            Err(err) => {
                if let State::Ready { install_error, .. } = &mut self.state {
                    *install_error = Some(err.clone());
                } else {
                    self.state = State::Ready {
                        version,
                        install_error: Some(err.clone()),
                    };
                }
                Err(err)
            }
        }
    }

    fn finish_worker(&mut self) {
        self.rx = None;
        self.cancel = None;
    }
}

#[derive(Debug)]
enum DownloadFailure {
    Cancelled,
    Message(String),
}

#[allow(clippy::too_many_arguments)]
fn download_to(
    url: &str,
    expected_size: u64,
    expected_digest: &str,
    part: &Path,
    executable: &Path,
    cancel: &AtomicBool,
    tx: &Sender<DownloadEvent>,
    ctx: &Context,
) -> Result<(), DownloadFailure> {
    let fail = |message: String| DownloadFailure::Message(message);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(30))
        .build();
    let response = agent
        .get(url)
        .set("Accept", "application/octet-stream")
        .set(
            "User-Agent",
            concat!("Envelist/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|err| fail(format!("Could not download the update: {err}")))?;

    if let Some(reported) = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok())
        && reported != expected_size
    {
        return Err(fail(
            "GitHub reported a different download size than the release metadata.".to_owned(),
        ));
    }

    let mut reader = response.into_reader();
    let mut file = File::create(part)
        .map_err(|err| fail(format!("Could not create the update file: {err}")))?;
    let mut hasher = Sha256::new();
    let mut received = 0_u64;
    let mut last_report = Instant::now();
    let mut buffer = vec![0_u8; READ_CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(part);
            return Err(DownloadFailure::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|err| fail(format!("Could not finish downloading the update: {err}")))?;
        if read == 0 {
            break;
        }
        received = received
            .checked_add(read as u64)
            .ok_or_else(|| fail("The update download was too large.".to_owned()))?;
        if received > expected_size {
            return Err(fail(
                "The update is larger than GitHub said it would be.".to_owned(),
            ));
        }
        file.write_all(&buffer[..read])
            .map_err(|err| fail(format!("Could not write the update file: {err}")))?;
        hasher.update(&buffer[..read]);
        if last_report.elapsed() >= PROGRESS_INTERVAL || received == expected_size {
            tx.send(DownloadEvent::Progress {
                received,
                total: expected_size,
            })
            .map_err(|_| fail("The update window is no longer open.".to_owned()))?;
            ctx.request_repaint();
            last_report = Instant::now();
        }
    }
    file.flush()
        .map_err(|err| fail(format!("Could not finish writing the update: {err}")))?;
    drop(file);

    if received != expected_size {
        return Err(fail(format!(
            "The download ended early ({received} of {expected_size} bytes)."
        )));
    }
    let actual_digest = lower_hex(&hasher.finalize());
    if !actual_digest.eq_ignore_ascii_case(expected_digest) {
        return Err(fail(
            "The downloaded update did not match the checksum published with the release."
                .to_owned(),
        ));
    }
    fs::rename(part, executable)
        .map_err(|err| fail(format!("Could not finish saving the update: {err}")))?;
    Ok(())
}

fn update_root() -> Result<PathBuf, String> {
    dirs::data_local_dir()
        .or_else(dirs::cache_dir)
        .map(|base| base.join("Envelist").join("updates"))
        .ok_or_else(|| "Could not find a local folder for the update download.".to_owned())
}

fn reset_staging(root: &Path) -> Result<(), String> {
    if root.exists() {
        fs::remove_dir_all(root)
            .map_err(|err| format!("Could not clear the previous update download: {err}"))?;
    }
    fs::create_dir_all(root).map_err(|err| format!("Could not create the update folder: {err}"))
}

fn lower_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|err| format!("Could not read {}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; READ_CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| format!("Could not read {}: {err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(lower_hex(&hasher.finalize()))
}

fn launch_helper(executable: &Path) -> Result<(), String> {
    let running = std::env::current_exe()
        .map_err(|err| format!("Could not find the running Envelist executable: {err}"))?;
    if !running.is_file() {
        return Err("The running Envelist executable could not be found.".to_owned());
    }
    let target = installed_executable_path(&running)?;
    let separate_copy = target != running;
    if !executable.is_file() {
        return Err("The downloaded update is no longer available. Download it again.".to_owned());
    }

    let new_digest = sha256_file(executable)?;
    let root = update_root()?;
    let rollback_dir = root.join("rollback");
    fs::create_dir_all(&rollback_dir)
        .map_err(|err| format!("Could not prepare the update rollback copy: {err}"))?;

    // A versioned standalone download has no envelist.exe to update yet. Put
    // one in place first, using the running copy as the previous version. If
    // the helper cannot be started, remove the copy this attempt created.
    let created_target = separate_copy && !target.exists();
    if created_target {
        let prepared = (|| -> Result<(), String> {
            check_replaceable(&running)?;
            fs::copy(&running, &target)
                .map_err(|err| format!("Could not prepare the installed Envelist.exe: {err}"))?;
            if sha256_file(&target)? != sha256_file(&running)? {
                return Err("The prepared Envelist.exe did not verify.".to_owned());
            }
            Ok(())
        })();
        if let Err(err) = prepared {
            let _ = fs::remove_file(&target);
            return Err(err);
        }
    } else {
        check_replaceable(&target)?;
    }

    let outcome = (|| -> Result<(), String> {
        let old_digest = sha256_file(&target)?;
        let rollback = rollback_dir.join(format!("envelist-{}.exe", current_version()));
        fs::copy(&target, &rollback)
            .map_err(|err| format!("Could not back up the current Envelist version: {err}"))?;
        if !sha256_file(&rollback)?.eq_ignore_ascii_case(&old_digest) {
            return Err("The backup of the current Envelist version did not verify.".to_owned());
        }

        let helper = std::env::temp_dir().join(format!(
            "{HELPER_PREFIX}{}-{}.exe",
            process::id(),
            unique_suffix()
        ));
        // Run this version's helper code, even when an older envelist.exe is
        // already beside the versioned copy that was started.
        fs::copy(&running, &helper)
            .map_err(|err| format!("Could not prepare the Envelist update helper: {err}"))?;
        let mut command = Command::new(&helper);
        command
            .arg(HELPER_FLAG)
            .arg(process::id().to_string())
            .arg(&target)
            .arg(executable)
            .arg(&new_digest)
            .arg(&old_digest)
            .arg(&rollback)
            .arg(if separate_copy {
                running.as_os_str()
            } else {
                OsStr::new("")
            })
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if let Err(err) = command.spawn() {
            let _ = fs::remove_file(&helper);
            return Err(format!("Could not start the Envelist update helper: {err}"));
        }
        Ok(())
    })();
    if outcome.is_err() && created_target {
        let _ = fs::remove_file(&target);
    }
    outcome
}

/// The executable the updater installs to. A copy started from a versioned
/// download is normalized to `envelist.exe` in the same folder, so a shortcut
/// to that stable path keeps working across updates.
fn installed_executable_path(running: &Path) -> Result<PathBuf, String> {
    if running
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("envelist.exe"))
    {
        return Ok(running.to_path_buf());
    }
    let parent = running
        .parent()
        .ok_or_else(|| "The Envelist executable has no containing folder.".to_owned())?;
    Ok(parent.join("envelist.exe"))
}

/// Checks the two things the helper needs: a writable executable folder and
/// an executable that is not marked read-only.
fn check_replaceable(target: &Path) -> Result<(), String> {
    let metadata = fs::metadata(target)
        .map_err(|err| format!("Could not inspect the Envelist executable: {err}"))?;
    if metadata.permissions().readonly() {
        return Err(
            "The current Envelist.exe is read-only. Remove its read-only attribute and try again."
                .to_owned(),
        );
    }
    let parent = target
        .parent()
        .ok_or_else(|| "The Envelist executable has no containing folder.".to_owned())?;
    let probe = parent.join(format!(
        ".envelist-write-test-{}-{}.tmp",
        process::id(),
        unique_suffix()
    ));
    let result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|err| {
            format!(
                "Envelist cannot update itself in {}: {err}. Move Envelist to a folder you can write to, or download the new version from the release page.",
                parent.display()
            )
        });
    if result.is_ok() {
        let _ = fs::remove_file(&probe);
    }
    result.map(|_| ())
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0)
}

/// Removes helper copies left in the temp folder by earlier updates. A running
/// helper's file is locked, so this only deletes copies that have finished.
pub fn cleanup_old_helpers() {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(HELPER_PREFIX) || !name.ends_with(".exe") {
            continue;
        }
        let old = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        if old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

struct HelperArgs {
    parent_pid: u32,
    target: PathBuf,
    downloaded: PathBuf,
    new_digest: String,
    old_digest: String,
    rollback: PathBuf,
    /// A versioned executable that was running when the update started. It is
    /// removed only after the new envelist.exe has started successfully.
    retired: Option<PathBuf>,
}

/// Called at the very start of `main`. Returns true only when this process is
/// the temporary helper started by an earlier Envelist process.
pub fn run_helper_if_requested() -> bool {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.first().and_then(|arg| arg.to_str()) != Some(HELPER_FLAG) {
        return false;
    }

    let target_for_error = args.get(2).map(PathBuf::from);
    let result = parse_helper_args(&args).and_then(apply_update);
    if let Err(err) = result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Envelist update not installed")
            .set_description(format!(
                "{err}\n\nYour notes and settings were not touched."
            ))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        if let Some(target) = target_for_error {
            let _ = Command::new(target).spawn();
        }
    }
    true
}

fn parse_helper_args(args: &[OsString]) -> Result<HelperArgs, String> {
    if args.len() != 8 {
        return Err("The update helper received an unexpected set of arguments.".to_owned());
    }
    let parent_pid = args[1]
        .to_str()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| "The update helper received an invalid process id.".to_owned())?;
    let new_digest = args[4]
        .to_str()
        .filter(|value| is_sha256(value))
        .ok_or_else(|| "The update helper received an invalid new checksum.".to_owned())?
        .to_owned();
    let old_digest = args[5]
        .to_str()
        .filter(|value| is_sha256(value))
        .ok_or_else(|| "The update helper received an invalid old checksum.".to_owned())?
        .to_owned();
    Ok(HelperArgs {
        parent_pid,
        target: PathBuf::from(&args[2]),
        downloaded: PathBuf::from(&args[3]),
        new_digest,
        old_digest,
        rollback: PathBuf::from(&args[6]),
        retired: (!args[7].is_empty()).then(|| PathBuf::from(&args[7])),
    })
}

fn apply_update(args: HelperArgs) -> Result<(), String> {
    if !wait_for_parent(args.parent_pid) {
        return Err(
            "Envelist did not close in time, so the update was not installed. Close all Envelist windows and try again."
                .to_owned(),
        );
    }
    replace_executable(
        &args.target,
        &args.downloaded,
        &args.new_digest,
        &args.old_digest,
        &args.rollback,
    )?;

    match Command::new(&args.target).spawn() {
        Ok(_) => {
            if let Some(retired) = args.retired.as_deref()
                && retired != args.target
            {
                // The new executable is already running. If the old copy is
                // locked by another process it can stay; the stable path is
                // still the one that was just updated and launched.
                let _ = fs::remove_file(retired);
            }
            Ok(())
        }
        Err(err) => {
            let restored = fs::copy(&args.rollback, &args.target);
            Err(match restored {
                Ok(_) => format!(
                    "The new version could not be started ({err}). The previous version was restored and will reopen."
                ),
                Err(restore_err) => format!(
                    "The new version could not be started ({err}), and the previous version could not be restored ({restore_err}). A rollback copy is at {}.",
                    args.rollback.display()
                ),
            })
        }
    }
}

fn wait_for_parent(parent_pid: u32) -> bool {
    // SAFETY: OpenProcess only asks for SYNCHRONIZE access to the process whose
    // id was passed by the parent. A missing process means it already exited.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, parent_pid);
        if handle.is_null() {
            return true;
        }
        let result = WaitForSingleObject(handle, WAIT_FOR_EXIT.as_millis() as u32);
        CloseHandle(handle);
        result == WAIT_OBJECT_0
    }
}

/// Places `downloaded` at `target` only after both the currently installed
/// file and the new file match the checksums recorded before the restart.
fn replace_executable(
    target: &Path,
    downloaded: &Path,
    new_digest: &str,
    old_digest: &str,
    rollback: &Path,
) -> Result<(), String> {
    if !sha256_file(downloaded)?.eq_ignore_ascii_case(new_digest) {
        return Err(
            "The downloaded update changed after it was verified. Nothing was replaced.".to_owned(),
        );
    }
    if !sha256_file(target)?.eq_ignore_ascii_case(old_digest) {
        return Err(
            "The installed Envelist.exe changed while the update was waiting. Nothing was replaced."
                .to_owned(),
        );
    }
    if !sha256_file(rollback)?.eq_ignore_ascii_case(old_digest) {
        return Err(
            "The backup of the current Envelist.exe did not verify. Nothing was replaced."
                .to_owned(),
        );
    }
    let parent = target
        .parent()
        .ok_or_else(|| "The installed Envelist.exe has no containing folder.".to_owned())?;
    let incoming = parent.join(format!(
        ".envelist-incoming-{}-{}.exe",
        process::id(),
        unique_suffix()
    ));
    fs::copy(downloaded, &incoming)
        .map_err(|err| format!("Could not write the new version next to Envelist.exe: {err}"))?;
    if !sha256_file(&incoming)?.eq_ignore_ascii_case(new_digest) {
        let _ = fs::remove_file(&incoming);
        return Err("The copied update did not verify. Nothing was replaced.".to_owned());
    }
    if let Err(err) = fs::rename(&incoming, target) {
        let _ = fs::remove_file(&incoming);
        return Err(format!(
            "Could not replace Envelist.exe: {err}. Close all other Envelist windows and try again."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "envelist-updater-test-{name}-{}-{}",
            process::id(),
            unique_suffix()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sha256_matches_the_standard_test_vector() {
        let mut hasher = Sha256::new();
        hasher.update(b"abc");
        assert_eq!(
            lower_hex(&hasher.finalize()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    fn serve_once(body: Vec<u8>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 4096];
            let _ = stream.read(&mut request);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
            stream.flush().unwrap();
        });
        (format!("http://{address}/envelist.exe"), server)
    }

    #[test]
    fn download_writes_only_after_its_checksum_matches() {
        let body = b"MZ example update bytes".repeat(400);
        let digest = {
            let mut hasher = Sha256::new();
            hasher.update(&body);
            lower_hex(&hasher.finalize())
        };
        let dir = scratch_dir("download");
        let part = dir.join("envelist.exe.part");
        let executable = dir.join("envelist.exe");
        let (tx, rx) = mpsc::channel();
        let ctx = Context::default();

        let (url, server) = serve_once(body.clone());
        let result = download_to(
            &url,
            body.len() as u64,
            &digest,
            &part,
            &executable,
            &AtomicBool::new(false),
            &tx,
            &ctx,
        );
        server.join().unwrap();
        assert!(result.is_ok());
        assert_eq!(fs::read(&executable).unwrap(), body);
        assert!(!part.exists());
        assert!(rx.try_iter().any(|event| matches!(
            event,
            DownloadEvent::Progress {
                received,
                total,
            } if received == body.len() as u64 && total == body.len() as u64
        )));

        fs::remove_file(&executable).unwrap();
        let wrong_digest = "0".repeat(64);
        let (url, server) = serve_once(body.clone());
        let result = download_to(
            &url,
            body.len() as u64,
            &wrong_digest,
            &part,
            &executable,
            &AtomicBool::new(false),
            &tx,
            &ctx,
        );
        server.join().unwrap();
        assert!(matches!(result, Err(DownloadFailure::Message(_))));
        assert!(!executable.exists());
        assert!(part.is_file());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replacement_requires_matching_old_new_and_rollback_hashes() {
        let dir = scratch_dir("hashes");
        let target = dir.join("envelist.exe");
        let downloaded = dir.join("download.exe");
        let rollback = dir.join("rollback.exe");
        fs::write(&target, b"old binary").unwrap();
        fs::write(&downloaded, b"new binary").unwrap();
        fs::write(&rollback, b"old binary").unwrap();
        let old_digest = sha256_file(&target).unwrap();
        let new_digest = sha256_file(&downloaded).unwrap();

        let wrong_new = "0".repeat(64);
        assert!(
            replace_executable(&target, &downloaded, &wrong_new, &old_digest, &rollback).is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"old binary");

        assert!(
            replace_executable(&target, &downloaded, &new_digest, &wrong_new, &rollback).is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"old binary");

        fs::write(&rollback, b"tampered rollback").unwrap();
        assert!(
            replace_executable(&target, &downloaded, &new_digest, &old_digest, &rollback).is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"old binary");

        fs::write(&rollback, b"old binary").unwrap();
        replace_executable(&target, &downloaded, &new_digest, &old_digest, &rollback).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new binary");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn versioned_downloads_install_as_envelist_exe() {
        let dir = scratch_dir("install-name");
        let versioned = dir.join("envelist-0.8.1-windows-x64.exe");
        let canonical = dir.join("envelist.exe");
        assert_eq!(installed_executable_path(&versioned).unwrap(), canonical);

        // A differently cased canonical path is still the same Windows file.
        let differently_cased = dir.join("Envelist.EXE");
        assert_eq!(
            installed_executable_path(&differently_cased).unwrap(),
            differently_cased
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn helper_receives_the_versioned_copy_to_retire() {
        let args = vec![
            OsString::from(HELPER_FLAG),
            OsString::from("1234"),
            OsString::from(r"C:\Apps\envelist.exe"),
            OsString::from(r"C:\Updates\envelist.exe"),
            OsString::from("a".repeat(64)),
            OsString::from("b".repeat(64)),
            OsString::from(r"C:\Updates\rollback\envelist-0.8.1.exe"),
            OsString::from(r"C:\Apps\envelist-0.8.1-windows-x64.exe"),
        ];
        let parsed = parse_helper_args(&args).unwrap();
        assert_eq!(
            parsed.retired.as_deref(),
            Some(Path::new(r"C:\Apps\envelist-0.8.1-windows-x64.exe"))
        );
    }

    #[test]
    fn malformed_helper_arguments_are_rejected() {
        let args = vec![OsString::from(HELPER_FLAG), OsString::from("not-a-pid")];
        assert!(parse_helper_args(&args).is_err());
    }
}
