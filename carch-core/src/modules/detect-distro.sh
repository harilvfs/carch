#!/usr/bin/env bash
# shellcheck disable=SC2034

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
        DISTRO="Unknown"
        exit 1
    fi
}

detect_distro
