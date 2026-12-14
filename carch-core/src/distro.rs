use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

const OS_RELEASE_PATH: &str = "/etc/os-release";

pub const SUPPORTED: &[&str] = &["Arch", "Fedora", "openSUSE"];

const PACKAGE_MANAGERS: &[(&str, &str)] = &[
    ("pacman", "Arch"),
    ("dnf", "Fedora"),
    ("zypper", "openSUSE"),
    ("apt", "Debian"),
    ("apk", "Alpine"),
    ("xbps-install", "Void"),
    ("emerge", "Gentoo"),
    ("nix", "NixOS"),
    ("pkg", "Termux"),
];

#[derive(Deserialize)]
struct Manifest {
    default: Vec<String>,
    #[serde(default)]
    modules: HashMap<String, Vec<String>>,
}

static MANIFEST: LazyLock<Manifest> = LazyLock::new(|| {
    toml::from_str(include_str!("modules/distros.toml"))
        .expect("modules/distros.toml should be valid TOML")
});

#[must_use]
pub fn is_supported(distro: &str) -> bool {
    SUPPORTED.iter().any(|supported| supported.eq_ignore_ascii_case(distro))
}

/// modules missing from distros.toml are assumed to support its default list.
#[must_use]
pub fn supports(category: &str, module: &str, distro: &str) -> bool {
    let module = module.strip_suffix(".sh").unwrap_or(module);
    let key = format!("{category}/{module}");
    let manifest = &*MANIFEST;
    let distros = manifest.modules.get(&key).unwrap_or(&manifest.default);

    distros.iter().any(|supported| supported.eq_ignore_ascii_case(distro))
}

fn os_release_field<'a>(content: &'a str, key: &str) -> Option<&'a str> {
    content.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches(['"', '\'']))
    })
}

fn distro_family(id: &str, id_like: &str) -> Option<&'static str> {
    let id = id.trim().to_ascii_lowercase();
    let id_like = id_like.to_ascii_lowercase();

    match id.as_str() {
        "arch" | "manjaro" | "endeavouros" | "garuda" | "artix" | "cachyos" => return Some("Arch"),
        "fedora" => return Some("Fedora"),
        "opensuse-tumbleweed" | "opensuse-leap" | "opensuse" => return Some("openSUSE"),
        "alpine" => return Some("Alpine"),
        "void" => return Some("Void"),
        "gentoo" => return Some("Gentoo"),
        "nixos" => return Some("NixOS"),
        "termux" => return Some("Termux"),
        _ => {}
    }

    let has = |token: &str| id == token || id_like.split_whitespace().any(|t| t == token);

    // ubuntu before debian: ubuntu reports ID_LIKE="debian".
    if has("arch") {
        return Some("Arch");
    }
    if has("fedora") {
        return Some("Fedora");
    }
    if has("opensuse") || has("suse") {
        return Some("openSUSE");
    }
    if has("ubuntu") {
        return Some("Ubuntu");
    }
    if has("debian") {
        return Some("Debian");
    }

    None
}

fn distro_from_os_release(content: &str) -> Option<String> {
    let id = os_release_field(content, "ID").unwrap_or_default();
    let id_like = os_release_field(content, "ID_LIKE").unwrap_or_default();

    if let Some(family) = distro_family(id, id_like) {
        return Some(family.to_string());
    }

    os_release_field(content, "PRETTY_NAME").filter(|name| !name.is_empty()).map(str::to_string)
}

#[cfg(unix)]
fn command_exists(cmd: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            std::fs::metadata(dir.join(cmd))
                .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        })
    })
}

#[cfg(not(unix))]
fn command_exists(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(cmd).is_file()))
}

fn distro_from_package_manager() -> Option<&'static str> {
    PACKAGE_MANAGERS.iter().find(|(cmd, _)| command_exists(cmd)).map(|(_, name)| *name)
}

#[must_use]
pub fn detect() -> String {
    // override used by ci previews and manual distro testing.
    if let Some(distro) = std::env::var_os("CARCH_DISTRO") {
        return distro.to_string_lossy().into_owned();
    }

    if std::env::var_os("TERMUX_VERSION").is_some() {
        return "Termux".to_string();
    }

    if let Ok(content) = std::fs::read_to_string(OS_RELEASE_PATH)
        && let Some(distro) = distro_from_os_release(&content)
    {
        return distro;
    }

    if let Some(distro) = distro_from_package_manager() {
        return distro.to_string();
    }

    "Linux".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ubuntu_is_reported_as_ubuntu_not_debian() {
        let content = r#"
NAME="Ubuntu"
VERSION="24.04.1 LTS (Noble Numbat)"
ID=ubuntu
ID_LIKE=debian
PRETTY_NAME="Ubuntu 24.04.1 LTS"
"#;
        assert_eq!(distro_from_os_release(content).as_deref(), Some("Ubuntu"));
    }

    #[test]
    fn debian_is_reported_as_debian() {
        let content = r#"
ID=debian
PRETTY_NAME="Debian GNU/Linux 13 (trixie)"
"#;
        assert_eq!(distro_from_os_release(content).as_deref(), Some("Debian"));
    }

    #[test]
    fn ubuntu_derivatives_are_reported_as_ubuntu() {
        for (id, id_like) in
            [("linuxmint", "ubuntu debian"), ("pop", "ubuntu debian"), ("zorin", "ubuntu")]
        {
            let content =
                format!("ID={id}\nID_LIKE=\"{id_like}\"\nPRETTY_NAME=\"Some derivative\"\n");
            assert_eq!(
                distro_from_os_release(&content).as_deref(),
                Some("Ubuntu"),
                "{id} should follow ID_LIKE"
            );
        }
    }

    #[test]
    fn known_families_are_mapped() {
        let cases = [
            ("arch", "", "Arch"),
            ("cachyos", "arch", "Arch"),
            ("manjaro", "arch", "Arch"),
            ("artix", "arch", "Arch"),
            ("fedora", "", "Fedora"),
            ("nobara", "fedora", "Fedora"),
            ("opensuse-tumbleweed", "suse opensuse", "openSUSE"),
            ("alpine", "", "Alpine"),
        ];
        for (id, id_like, expected) in cases {
            let content = format!("ID={id}\nID_LIKE=\"{id_like}\"\n");
            assert_eq!(distro_from_os_release(&content).as_deref(), Some(expected), "{id}");
        }
    }

    #[test]
    fn ubuntu_like_beats_debian_like() {
        let content = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
        assert_eq!(distro_from_os_release(content).as_deref(), Some("Ubuntu"));
    }

    #[test]
    fn unknown_distro_falls_back_to_pretty_name() {
        let content = "ID=slackware\nPRETTY_NAME=\"Slackware 15.0\"\n";
        assert_eq!(distro_from_os_release(content).as_deref(), Some("Slackware 15.0"));
    }

    #[test]
    fn unknown_distro_without_pretty_name_is_none() {
        assert_eq!(distro_from_os_release("ID=slackware\n"), None);
        assert_eq!(distro_from_os_release(""), None);
    }

    #[test]
    fn os_release_fields_tolerate_quotes_and_spaces() {
        let content = " ID = \"ubuntu\" \nPRETTY_NAME='Ubuntu 25.04'\nID_LIKE=debian\n";
        assert_eq!(os_release_field(content, "ID"), Some("ubuntu"));
        assert_eq!(os_release_field(content, "PRETTY_NAME"), Some("Ubuntu 25.04"));
        assert_eq!(os_release_field(content, "NAME"), None);
    }

    #[cfg(unix)]
    #[test]
    fn command_exists_uses_path_lookup() {
        assert!(command_exists("sh"));
        assert!(command_exists("ls"));
        assert!(!command_exists("carch-this-command-does-not-exist"));
    }

    #[test]
    fn supported_families() {
        assert!(is_supported("Arch"));
        assert!(is_supported("fedora"));
        assert!(is_supported("openSUSE"));
        assert!(!is_supported("Ubuntu"));
        assert!(!is_supported("Debian"));
        assert!(!is_supported("Linux"));
    }

    #[test]
    fn manifest_default_applies_to_regular_modules() {
        assert!(supports("Terminal", "Kitty", "Arch"));
        assert!(supports("Terminal", "Kitty", "Fedora"));
        assert!(supports("Terminal", "Kitty", "openSUSE"));
        assert!(!supports("Terminal", "Kitty", "Ubuntu"));
    }

    #[test]
    fn manifest_overrides_are_respected() {
        assert!(supports("System", "Aur", "Arch"));
        assert!(!supports("System", "Aur", "Fedora"));

        assert!(supports("System", "Chaotic-Aur", "Arch"));
        assert!(!supports("System", "Chaotic-Aur", "openSUSE"));

        assert!(supports("Terminal", "Termux", "Termux"));
        assert!(!supports("Terminal", "Termux", "Arch"));

        assert!(supports("Browser", "Ladybird-Nightly", "Ubuntu"));
        assert!(supports("Browser", "Ladybird-Nightly", "Arch"));
        assert!(supports("Browser", "Ladybird-Nightly", "Fedora"));
        assert!(supports("Browser", "Ladybird-Nightly", "openSUSE"));
        assert!(!supports("Browser", "Ladybird-Nightly", "Debian"));

        assert!(supports("Browser", "Ladybird-browser", "Ubuntu"));
        assert!(supports("Browser", "Ladybird-browser", "openSUSE"));
    }

    #[test]
    fn manifest_accepts_script_suffix_and_unknown_modules() {
        assert!(supports("Terminal", "Kitty.sh", "Arch"));
        assert!(supports("Unknown", "Module", "Fedora"));
        assert!(!supports("Unknown", "Module", "Ubuntu"));
    }
}
