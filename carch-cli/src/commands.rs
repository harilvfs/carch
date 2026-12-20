use std::cmp::Ordering;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use carch_core::error::{CarchError, Result};
use carch_core::version;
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

fn installed_version(binary: &str) -> Option<String> {
    let running = env!("CARGO_PKG_VERSION");
    let candidate = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).map(|dir| dir.join(binary)).find(|path| path.is_file())
    })?;
    let same_exe = candidate
        .canonicalize()
        .ok()
        .zip(std::env::current_exe().ok().and_then(|exe| exe.canonicalize().ok()))
        .is_some_and(|(candidate, current)| candidate == current);
    if same_exe {
        return Some(running.to_string());
    }
    Command::new(&candidate)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| parse_version_output(&String::from_utf8_lossy(&output.stdout)))
}

pub fn check_for_updates() -> Result<()> {
    println!("Checking for updates...");
    let tag = version::latest_tag()
        .map_err(|error| update_error(format!("failed to check for updates: {error}")))?;
    let latest_version = tag.trim_start_matches('v');

    let Some(current_version) = installed_version("carch") else {
        println!("Current version: not installed");
        println!("Latest version: {latest_version}");
        println!("\ncarch is not installed.");
        return Ok(());
    };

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

struct Removal {
    label: &'static str,
    path:  PathBuf,
}

fn termux_prefix() -> PathBuf {
    std::env::var_os("PREFIX")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data/data/com.termux/files/usr"))
}

fn data_dir() -> PathBuf {
    if let Some(value) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return path;
        }
    }
    home_dir().unwrap_or_else(|| PathBuf::from("/")).join(".local/share")
}

fn xdg_config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home_dir() {
        dirs.push(home.join(".config/carch"));
    }
    if let Some(config) = xdg_config_dir() {
        let dir = config.join("carch");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn share_dirs() -> Vec<PathBuf> {
    if is_termux() {
        return vec![termux_prefix().join("share")];
    }
    let mut dirs = vec![PathBuf::from("/usr/share")];
    let data = data_dir();
    if !dirs.contains(&data) {
        dirs.push(data);
    }
    dirs
}

fn binary_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if is_termux() {
        paths.push(termux_prefix().join("bin/carch"));
    } else {
        paths.push(PathBuf::from("/usr/local/bin/carch"));
    }
    if let Some(cargo) = cargo_home() {
        paths.push(cargo.join("bin/carch"));
    }
    if let Some(home) = home_dir() {
        paths.push(home.join(".local/bin/carch"));
    }
    paths
}

fn add_existing(entries: &mut Vec<Removal>, label: &'static str, path: PathBuf) {
    if fs::symlink_metadata(&path).is_ok() && !entries.iter().any(|entry| entry.path == path) {
        entries.push(Removal { label, path });
    }
}

fn uninstall_entries(keep_config: bool) -> Vec<Removal> {
    let mut entries = Vec::new();

    for path in binary_candidates() {
        add_existing(&mut entries, "binary", path);
    }
    for share in share_dirs() {
        add_existing(
            &mut entries,
            "bash completions",
            share.join("bash-completion/completions/carch"),
        );
        add_existing(&mut entries, "zsh completions", share.join("zsh/site-functions/_carch"));
        add_existing(
            &mut entries,
            "fish completions",
            share.join("fish/vendor_completions.d/carch.fish"),
        );
        add_existing(&mut entries, "desktop entry", share.join("applications/carch.desktop"));
        add_existing(&mut entries, "man page", share.join("man/man1/carch.1"));
    }
    if !keep_config {
        for dir in config_dirs() {
            add_existing(&mut entries, "config directory", dir);
        }
    }

    entries
}

fn remove_with_privilege(path: &Path, is_dir: bool) -> Result<()> {
    let mut command = privilege_command("rm").ok_or_else(|| {
        CarchError::Command("permission denied and no sudo or doas is available".into())
    })?;
    command.arg(if is_dir { "-rf" } else { "-f" }).arg(path);
    let status = command
        .status()
        .map_err(|error| CarchError::Command(format!("failed to run rm: {error}")))?;
    if !status.success() {
        return Err(CarchError::Command(format!("failed to remove {} ({status})", path.display())));
    }
    Ok(())
}

fn remove_entry(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(CarchError::Command(format!(
                "failed to inspect {}: {error}",
                path.display()
            )));
        }
    };
    let is_dir = meta.is_dir();
    let result = if is_dir { fs::remove_dir_all(path) } else { fs::remove_file(path) };
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            remove_with_privilege(path, is_dir)
        }
        Err(error) => {
            Err(CarchError::Command(format!("failed to remove {}: {error}", path.display())))
        }
    }
}

fn package_matches_key(package: &str, key: &str) -> bool {
    key.split_whitespace().next() == Some(package)
}

fn prune_crates_toml(contents: &str, package: &str) -> Result<Option<String>> {
    let mut table: toml::Table = contents.parse().map_err(|error| {
        CarchError::Command(format!("failed to parse Cargo install metadata: {error}"))
    })?;
    let Some(v1) = table.get_mut("v1").and_then(toml::Value::as_table_mut) else {
        return Ok(None);
    };
    let before = v1.len();
    v1.retain(|key, _| !package_matches_key(package, key));
    if v1.len() == before {
        return Ok(None);
    }
    let mut rendered = toml::to_string(&table).map_err(|error| {
        CarchError::Command(format!("failed to serialize Cargo install metadata: {error}"))
    })?;
    if !contents.ends_with('\n') {
        rendered = rendered.trim_end_matches('\n').to_string();
    }
    Ok(Some(rendered))
}

fn prune_crates2_json(contents: &str, package: &str) -> Result<Option<String>> {
    let mut value: serde_json::Value = serde_json::from_str(contents).map_err(|error| {
        CarchError::Command(format!("failed to parse Cargo install metadata: {error}"))
    })?;
    let Some(installs) = value.get_mut("installs").and_then(serde_json::Value::as_object_mut)
    else {
        return Ok(None);
    };
    let before = installs.len();
    installs.retain(|key, _| !package_matches_key(package, key));
    if installs.len() == before {
        return Ok(None);
    }
    let mut rendered = serde_json::to_string(&value).map_err(|error| {
        CarchError::Command(format!("failed to serialize Cargo install metadata: {error}"))
    })?;
    if contents.ends_with('\n') {
        rendered.push('\n');
    }
    Ok(Some(rendered))
}

fn push_metadata_update(
    updates: &mut Vec<(PathBuf, String)>,
    path: PathBuf,
    package: &str,
    prune: fn(&str, &str) -> Result<Option<String>>,
) -> Result<()> {
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(CarchError::Command(format!("failed to read {}: {error}", path.display())));
        }
    };
    if let Some(updated) = prune(&contents, package).map_err(|error| {
        CarchError::Command(format!("failed to parse {}: {error}", path.display()))
    })? {
        updates.push((path, updated));
    }
    Ok(())
}

fn cargo_metadata_updates(package: &str) -> Result<Vec<(PathBuf, String)>> {
    let Some(cargo_home) = cargo_home() else {
        return Ok(Vec::new());
    };
    let mut updates = Vec::new();
    push_metadata_update(
        &mut updates,
        cargo_home.join(".crates.toml"),
        package,
        prune_crates_toml,
    )?;
    push_metadata_update(
        &mut updates,
        cargo_home.join(".crates2.json"),
        package,
        prune_crates2_json,
    )?;
    Ok(updates)
}

fn write_metadata(path: &Path, contents: &str) -> Result<()> {
    match fs::write(path, contents) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let temp =
                std::env::temp_dir().join(format!(".cargo-metadata-{}.tmp", std::process::id()));
            fs::write(&temp, contents).map_err(|error| {
                CarchError::Command(format!("failed to write {}: {error}", temp.display()))
            })?;
            let result = (|| -> Result<()> {
                let mut command = privilege_command("cp").ok_or_else(|| {
                    CarchError::Command("permission denied and no sudo or doas is available".into())
                })?;
                command.arg(&temp).arg(path);
                let status = command
                    .status()
                    .map_err(|error| CarchError::Command(format!("failed to run cp: {error}")))?;
                if !status.success() {
                    return Err(CarchError::Command(format!(
                        "failed to update {} ({status})",
                        path.display()
                    )));
                }
                Ok(())
            })();
            let _ = fs::remove_file(&temp);
            result
        }
        Err(error) => {
            Err(CarchError::Command(format!("failed to write {}: {error}", path.display())))
        }
    }
}

pub fn uninstall(dry_run: bool, yes: bool, keep_config: bool) -> Result<()> {
    let entries = uninstall_entries(keep_config);
    let metadata_updates = cargo_metadata_updates(PACKAGE)?;
    if entries.is_empty() && metadata_updates.is_empty() {
        println!("no installed carch files found in known locations");
        return Ok(());
    }

    if dry_run {
        println!("dry run: no files removed");
    }
    for entry in &entries {
        let verb = if dry_run { "would remove" } else { "will remove" };
        println!("{verb} {}: {}", entry.label, entry.path.display());
    }
    for (path, _) in &metadata_updates {
        let verb = if dry_run { "would clean" } else { "will clean" };
        println!("{verb} cargo metadata: {}", path.display());
    }
    if dry_run {
        return Ok(());
    }

    if !yes {
        print!("Type 'yes' to uninstall carch: ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            println!("aborted");
            return Ok(());
        }
    }

    for entry in &entries {
        remove_entry(&entry.path)?;
        println!("removed {}: {}", entry.label, entry.path.display());
    }
    for (path, contents) in &metadata_updates {
        write_metadata(path, contents)?;
        println!("cleaned cargo metadata: {}", path.display());
    }
    println!("carch uninstalled");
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
    fn removes_files_and_directories() {
        let base =
            std::env::temp_dir().join(format!("carch-uninstall-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("nested")).unwrap();
        fs::write(base.join("file"), b"x").unwrap();
        fs::write(base.join("nested/file"), b"y").unwrap();

        remove_entry(&base.join("file")).unwrap();
        assert!(!base.join("file").exists());
        remove_entry(&base).unwrap();
        assert!(!base.exists());
        remove_entry(&base).unwrap();
    }

    #[test]
    fn prunes_cargo_install_metadata() {
        let toml = concat!(
            "[v1]\n",
            "\"carch-cli 6.4.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"carch\"]\n",
            "\"other 0.1.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"other\"]\n",
        );
        let updated = prune_crates_toml(toml, "carch-cli").unwrap().unwrap();
        assert!(!updated.contains("carch-cli 6.4.0"));
        assert!(updated.contains("other 0.1.0"));
        assert!(prune_crates_toml(&updated, "carch-cli").unwrap().is_none());

        let json = concat!(
            "{\"installs\":{",
            "\"carch-cli 6.4.0 (registry+https://github.com/rust-lang/crates.io-index)\":{\"bins\":[\"carch\"]},",
            "\"other 0.1.0 (registry+https://github.com/rust-lang/crates.io-index)\":{\"bins\":[\"other\"]}",
            "}}",
        );
        let updated = prune_crates2_json(json, "carch-cli").unwrap().unwrap();
        let value: serde_json::Value = serde_json::from_str(&updated).unwrap();
        let installs = value["installs"].as_object().unwrap();
        assert_eq!(installs.len(), 1);
        assert!(
            installs.contains_key(
                "other 0.1.0 (registry+https://github.com/rust-lang/crates.io-index)"
            )
        );
        assert!(prune_crates2_json(&updated, "carch-cli").unwrap().is_none());
    }

    #[test]
    fn only_matches_exact_cargo_package_names() {
        assert!(package_matches_key(
            "carch-cli",
            "carch-cli 6.4.0 (registry+https://github.com/rust-lang/crates.io-index)"
        ));
        assert!(!package_matches_key(
            "carch",
            "carch-cli 6.4.0 (registry+https://github.com/rust-lang/crates.io-index)"
        ));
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
