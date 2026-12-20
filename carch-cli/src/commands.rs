use std::cmp::Ordering;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use carch_core::error::{CarchError, Result};
use carch_core::version;
use log::info;
use sha2::{Digest, Sha256};

const REPO: &str = "harilvfs/carch";
const PACKAGE: &str = "carch-cli";

fn update_error(message: impl Into<String>) -> CarchError {
    CarchError::Update(message.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallMethod {
    Cargo,
    CargoBinstall,
    InstallScript,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn cargo_home() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("CARGO_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(value));
    }
    home_dir().map(|home| home.join(".cargo"))
}

fn is_under(path: &Path, dir: &Path) -> bool {
    let normalize = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    normalize(path).starts_with(normalize(dir))
}

fn cargo_tracks_carch() -> bool {
    let Some(home) = cargo_home() else {
        return false;
    };
    [".crates.toml", ".crates2.json"].iter().any(|name| {
        fs::read_to_string(home.join(name)).is_ok_and(|content| content.contains("\"carch-cli "))
    })
}

fn has(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file()))
        .unwrap_or(false)
}

fn choose_method(in_cargo_bin: bool, has_cargo: bool, has_binstall: bool) -> InstallMethod {
    if !in_cargo_bin {
        return InstallMethod::InstallScript;
    }
    if has_cargo && has_binstall {
        InstallMethod::CargoBinstall
    } else if has_cargo {
        InstallMethod::Cargo
    } else {
        InstallMethod::InstallScript
    }
}

fn detect_method() -> InstallMethod {
    let exe = std::env::current_exe().ok();
    let cargo_bin = cargo_home().map(|home| home.join("bin"));
    let in_cargo_bin =
        exe.as_deref().zip(cargo_bin.as_deref()).is_some_and(|(exe, dir)| is_under(exe, dir))
            || cargo_tracks_carch();
    choose_method(in_cargo_bin, has("cargo"), has("cargo-binstall"))
}

fn run_command(command: &mut Command) -> Result<()> {
    let status = command.status()?;
    if !status.success() {
        return Err(CarchError::Command(format!("Command failed with exit code {status}")));
    }
    Ok(())
}

fn http_client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("carch/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| update_error(format!("failed to create HTTP client: {error}")))
}

fn download_once(agent: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>> {
    let response = agent
        .get(url)
        .send()
        .map_err(|error| update_error(format!("failed to reach {url}: {error}")))?;
    let status = response.status();
    if !status.is_success() {
        return Err(update_error(format!("HTTP {} for {url}", status.as_u16())));
    }
    let bytes =
        response.bytes().map_err(|error| update_error(format!("failed to read {url}: {error}")))?;
    if bytes.is_empty() {
        return Err(update_error(format!("download from {url} was empty")));
    }
    Ok(bytes.to_vec())
}

fn download(agent: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>> {
    let mut last_error = None;
    for attempt in 1..=3 {
        match download_once(agent, url) {
            Ok(bytes) => return Ok(bytes),
            Err(error) => {
                last_error = Some(error);
                if attempt < 3 {
                    eprintln!("download failed (attempt {attempt} of 3), retrying...");
                    std::thread::sleep(Duration::from_secs(attempt));
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| update_error(format!("failed to download {url}"))))
}

fn download_text(agent: &reqwest::blocking::Client, url: &str) -> Result<String> {
    let bytes = download(agent, url)?;
    String::from_utf8(bytes)
        .map_err(|error| update_error(format!("response from {url} was not valid UTF-8: {error}")))
}

fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = match parts.next() {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn compare_versions(latest: &str, current: &str) -> Option<Ordering> {
    if latest == current {
        return Some(Ordering::Equal);
    }
    Some(parse_version(latest)?.cmp(&parse_version(current)?))
}

fn release_target_for(os: &str, arch: &str, termux: bool) -> Option<&'static str> {
    if termux || os == "android" {
        match arch {
            "aarch64" => Some("aarch64-linux-android"),
            "arm" => Some("armv7-linux-androideabi"),
            _ => None,
        }
    } else if os == "linux" {
        match arch {
            "x86_64" => Some("x86_64-unknown-linux-musl"),
            "aarch64" => Some("aarch64-unknown-linux-musl"),
            _ => None,
        }
    } else {
        None
    }
}

fn is_termux() -> bool {
    std::env::var_os("TERMUX_VERSION").is_some()
        || std::env::var("PREFIX").is_ok_and(|prefix| prefix.contains("com.termux"))
        || Path::new("/data/data/com.termux/files/usr").exists()
}

fn release_target() -> Result<&'static str> {
    release_target_for(std::env::consts::OS, std::env::consts::ARCH, is_termux()).ok_or_else(|| {
        update_error(format!(
            "no prebuilt carch binary for {} {}; update with cargo instead",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    })
}

fn verify_checksum(bytes: &[u8], expected: &str) -> Result<()> {
    let mut actual = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(actual, "{byte:02x}");
    }
    let expected = expected.trim();
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(update_error(format!("checksum mismatch: expected {expected}, got {actual}")));
    }
    Ok(())
}

fn is_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .is_some_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "0")
}

fn privilege_command(program: &str) -> Option<Command> {
    if is_root() {
        let mut command = Command::new(program);
        command.env("LC_ALL", "C");
        return Some(command);
    }
    let prefix = if has("sudo") {
        "sudo"
    } else if has("doas") {
        "doas"
    } else {
        return None;
    };
    let mut command = Command::new(prefix);
    command.arg(program).env("LC_ALL", "C");
    Some(command)
}

fn privileged_install(source: &Path, target: &Path) -> Result<()> {
    let mut command = privilege_command("install")
        .ok_or_else(|| update_error("permission denied and no sudo or doas is available"))?;
    command.arg("-m755").arg(source).arg(target);
    let status = command
        .status()
        .map_err(|error| update_error(format!("failed to run install: {error}")))?;
    if !status.success() {
        return Err(update_error(format!("failed to install {} ({status})", target.display())));
    }
    Ok(())
}

fn install_binary(bytes: &[u8]) -> Result<()> {
    let target = std::env::current_exe()
        .map_err(|error| update_error(format!("failed to locate running carch binary: {error}")))?;
    let parent = target
        .parent()
        .ok_or_else(|| update_error("running carch binary has no parent directory"))?;
    let staged = parent.join(format!(".carch-update-{}", std::process::id()));

    let staged_result = fs::write(&staged, bytes)
        .and_then(|()| fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)))
        .and_then(|()| fs::rename(&staged, &target));
    if staged_result.is_ok() {
        return Ok(());
    }
    let direct_error = staged_result.unwrap_err();
    let _ = fs::remove_file(&staged);
    if !matches!(
        direct_error.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
    ) {
        return Err(update_error(format!(
            "failed to replace {}: {direct_error}",
            target.display()
        )));
    }

    let temp = std::env::temp_dir().join(format!("carch-update-{}.tmp", std::process::id()));
    fs::write(&temp, bytes)
        .map_err(|error| update_error(format!("failed to write {}: {error}", temp.display())))?;
    let result = privileged_install(&temp, &target);
    let _ = fs::remove_file(&temp);
    result
}

fn run_builtin_update() -> Result<()> {
    let target = release_target()?;
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    let tag = version::latest_tag()?;
    if tag == current {
        println!("carch is already up to date ({current})");
        return Ok(());
    }

    let agent = http_client()?;
    println!("Updating carch {current} to {tag} ({target})");
    let base = format!("https://github.com/{REPO}/releases/download/{tag}/carch-{target}");
    let binary = download(&agent, &base)?;
    let checksum = download_text(&agent, &format!("{base}.sha256"))?;
    let expected =
        checksum.split_whitespace().next().ok_or_else(|| update_error("checksum file is empty"))?;
    verify_checksum(&binary, expected)?;
    install_binary(&binary)?;
    Ok(())
}

fn parse_version_output(output: &str) -> Option<String> {
    let version = output.split_whitespace().last()?.trim_start_matches('v');
    (!version.is_empty()).then(|| version.to_string())
}

fn installed_version(binary: &str) -> String {
    let running = env!("CARGO_PKG_VERSION");
    let Some(candidate) = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).map(|dir| dir.join(binary)).find(|path| path.is_file())
    }) else {
        return running.to_string();
    };
    let same_exe = candidate
        .canonicalize()
        .ok()
        .zip(std::env::current_exe().ok().and_then(|exe| exe.canonicalize().ok()))
        .is_some_and(|(candidate, current)| candidate == current);
    if same_exe {
        return running.to_string();
    }
    Command::new(&candidate)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| parse_version_output(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_else(|| running.to_string())
}

pub fn check_for_updates() -> Result<()> {
    println!("Checking for updates...");

    let current_version = installed_version("carch");
    let tag = version::latest_tag()
        .map_err(|error| update_error(format!("failed to check for updates: {error}")))?;
    let latest_version = tag.trim_start_matches('v');
    println!("Current version: {current_version}");
    println!("Latest version: {latest_version}");

    match compare_versions(latest_version, &current_version) {
        Some(Ordering::Greater) | None => {
            println!("\nUpdate available!");
            println!("Run 'carch update' to update to the latest version.");
        }
        Some(Ordering::Equal) => {
            println!("\nYou are using the latest version of Carch.");
        }
        Some(Ordering::Less) => {
            println!("\nYou are running a newer version than the latest release.");
        }
    }

    Ok(())
}

pub fn update() -> Result<()> {
    println!("Updating carch...");

    match detect_method() {
        InstallMethod::Cargo => {
            println!("Updating carch with cargo");
            run_command(Command::new("cargo").args(["install", PACKAGE, "--force"]))?;
        }
        InstallMethod::CargoBinstall => {
            println!("Updating carch with cargo-binstall");
            run_command(Command::new("cargo").args(["binstall", PACKAGE, "--force"]))?;
        }
        InstallMethod::InstallScript => {
            println!("Updating carch with the built-in updater");
            run_builtin_update()?;
        }
    }

    println!("Update done.");
    Ok(())
}

fn get_install_method_for_uninstall() -> Result<InstallMethod> {
    print!("Installed via (c)argo or (i)nstall script? ");
    io::stdout().flush()?;
    let mut choice = String::new();
    io::stdin().read_line(&mut choice)?;
    match choice.trim().to_lowercase().as_str() {
        "c" | "cargo" => Ok(InstallMethod::Cargo),
        "i" | "install script" => Ok(InstallMethod::InstallScript),
        _ => Err(CarchError::Command("Invalid choice. Please run the command again.".into())),
    }
}

fn command_exists(command: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {command}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn uninstall() -> Result<()> {
    if !command_exists("carch") {
        println!("Carch is not installed.");
        return Ok(());
    }

    info!("Starting uninstall...");

    match get_install_method_for_uninstall()? {
        InstallMethod::Cargo | InstallMethod::CargoBinstall => {
            run_command(Command::new("cargo").arg("uninstall").arg("carch-cli"))?;
        }
        InstallMethod::InstallScript => {
            println!("Removing carch...");

            let is_termux = std::env::var("TERMUX_VERSION").is_ok()
                || Path::new("/data/data/com.termux").exists();
            let is_root = std::env::var("EUID").is_ok_and(|v| v == "0");

            let binary_paths: Vec<String> = if is_termux {
                let prefix =
                    std::env::var("PREFIX").unwrap_or("/data/data/com.termux/files/usr".into());
                vec![
                    format!("{prefix}/bin/carch"),
                    format!("{prefix}/share/bash-completion/completions/carch"),
                    format!("{prefix}/share/zsh/site-functions/_carch"),
                    format!("{prefix}/share/fish/vendor_completions.d/carch.fish"),
                    format!("{prefix}/share/man/man1/carch.1"),
                ]
            } else if let Ok(home) = std::env::var("HOME") {
                if is_root {
                    vec![
                        "/usr/local/bin/carch".into(),
                        "/usr/share/bash-completion/completions/carch".into(),
                        "/usr/share/zsh/site-functions/_carch".into(),
                        "/usr/share/fish/vendor_completions.d/carch.fish".into(),
                        "/usr/share/man/man1/carch.1".into(),
                        "/usr/share/applications/carch.desktop".into(),
                    ]
                } else {
                    let data = format!("{home}/.local/share");
                    vec![
                        "/usr/local/bin/carch".into(),
                        format!("{data}/bash-completion/completions/carch"),
                        format!("{data}/zsh/site-functions/_carch"),
                        format!("{data}/fish/vendor_completions.d/carch.fish"),
                        format!("{data}/man/man1/carch.1"),
                        format!("{data}/applications/carch.desktop"),
                    ]
                }
            } else {
                vec![]
            };

            for path in &binary_paths {
                if Path::new(path).exists() {
                    if is_termux || is_root {
                        run_command(Command::new("rm").arg("-f").arg(path))?;
                    } else {
                        run_command(Command::new("sudo").arg("rm").arg("-f").arg(path))?;
                    }
                    println!("  Removed {path}");
                }
            }

            if let Ok(home) = std::env::var("HOME") {
                let config_dir = Path::new(&home).join(".config/carch");
                if config_dir.exists() {
                    fs::remove_dir_all(&config_dir)?;
                    println!("  Removed {config_dir:?}");
                }
            }

            println!("carch has been removed.");
        }
    }

    println!("Uninstallation done.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_update_method() {
        assert_eq!(choose_method(true, true, true), InstallMethod::CargoBinstall);
        assert_eq!(choose_method(true, true, false), InstallMethod::Cargo);
        assert_eq!(choose_method(true, false, true), InstallMethod::InstallScript);
        assert_eq!(choose_method(false, true, true), InstallMethod::InstallScript);
    }

    #[test]
    fn maps_release_targets() {
        assert_eq!(release_target_for("linux", "x86_64", false), Some("x86_64-unknown-linux-musl"));
        assert_eq!(
            release_target_for("linux", "aarch64", false),
            Some("aarch64-unknown-linux-musl")
        );
        assert_eq!(release_target_for("android", "aarch64", true), Some("aarch64-linux-android"));
        assert_eq!(release_target_for("android", "arm", true), Some("armv7-linux-androideabi"));
        assert_eq!(release_target_for("darwin", "x86_64", false), None);
    }

    #[test]
    fn verifies_checksums() {
        let bytes = b"carch";
        assert!(verify_checksum(bytes, "deadbeef").is_err());
        let digest = Sha256::digest(bytes);
        let expected = digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        verify_checksum(bytes, &expected).unwrap();
    }

    #[test]
    fn parses_installed_version_output() {
        assert_eq!(parse_version_output("v6.2.0\n").as_deref(), Some("6.2.0"));
        assert_eq!(parse_version_output("carch v6.2.0\n").as_deref(), Some("6.2.0"));
        assert_eq!(parse_version_output(""), None);
    }

    #[test]
    fn compares_release_versions() {
        assert_eq!(compare_versions("1.0.0", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("1.1.0", "1.0.0"), Some(Ordering::Greater));
        assert_eq!(compare_versions("v1.0.1", "1.0.0"), Some(Ordering::Greater));
        assert_eq!(compare_versions("0.9.9", "1.0.0"), Some(Ordering::Less));
        assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("not-a-version", "1.0.0"), None);
    }
}
