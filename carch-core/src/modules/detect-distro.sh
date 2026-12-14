#!/usr/bin/env bash
# shellcheck disable=SC2034

SUPPORTED_DISTROS="Arch, Fedora, openSUSE"

is_ubuntu_based() {
    [ -r /etc/os-release ] || return 1

    local id id_like
    id=$(. /etc/os-release && echo "${ID:-}")
    id_like=$(. /etc/os-release && echo "${ID_LIKE:-}")

    case " $id $id_like " in
        *" ubuntu "*) return 0 ;;
        *) return 1 ;;
    esac
}

is_supported_distro() {
    case "${DISTRO:-}" in
        "Arch" | "Fedora" | "openSUSE") return 0 ;;
        *) return 1 ;;
    esac
}

unsupported_distro() {
    local module="${1:-}"
    if [ -z "$module" ]; then
        module=$(basename "${0%.sh}")
    fi
    local distro="${DISTRO:-Unknown}"

    printf '\n:: %s is not supported on %s.\n' "$module" "$distro" >&2
    printf ':: Carch supports %s.\n' "$SUPPORTED_DISTROS" >&2
    printf ':: See https://carch.chalisehari.com.np for details.\n\n' >&2
    exit 1
}

detect_distro() {
    if [ -x "$(command -v pacman)" ]; then
        DISTRO="Arch"
    elif [ -x "$(command -v dnf)" ]; then
        DISTRO="Fedora"
    elif [ -x "$(command -v zypper)" ]; then
        DISTRO="openSUSE"
    elif [ -x "$(command -v apt)" ] && is_ubuntu_based; then
        DISTRO="Ubuntu"
    else
        # modules report unsupported distros themselves; a bare exit here would kill them first.
        DISTRO="Unknown"
    fi
}

detect_distro
