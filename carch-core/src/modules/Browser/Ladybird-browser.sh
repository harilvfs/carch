#!/usr/bin/env bash

source "$(dirname "$0")/../colors.sh" > /dev/null 2>&1
source "$(dirname "$0")/../detect-distro.sh" > /dev/null 2>&1
source "$(dirname "$0")/../packages.sh" > /dev/null 2>&1

show_ladybird_intro() {
    clear
    print_message "$YELLOW" "=== Ladybird Browser (Alpha) ==="
    echo
    print_message "$RED" "WARNING: Ladybird is alpha software, not a stable browser."
    print_message "$RED" "Some websites will not work and the browser may crash."
    echo
    print_message "$CYAN" "This installs the official Ladybird build from https://ladybird.org"
    print_message "$CYAN" "Arch Linux, Fedora and Ubuntu use the official Ladybird repositories."
    print_message "$CYAN" "openSUSE uses the official Ladybird Flatpak."
    echo
    print_message "$CYAN" "For more info: https://ladybird.org/download/"
    echo
}

install_ubuntu() {
    print_message "$CYAN" "Setting up the official Ladybird apt repository..."

    local codename
    codename=$(. /etc/os-release && echo "${UBUNTU_CODENAME:-$VERSION_CODENAME}")

    if [ -z "$codename" ]; then
        print_message "$RED" "Could not detect your Ubuntu release codename."
        return 1
    fi

    local key_file sources_file
    key_file=$(mktemp)
    sources_file=$(mktemp)

    if ! wget -qO "$key_file" "https://apt.ladybird.org/ladybird.asc"; then
        print_message "$RED" "Failed to download the Ladybird repository key."
        rm -f "$key_file" "$sources_file"
        return 1
    fi

    if ! wget -qO "$sources_file" "https://apt.ladybird.org/ladybird-${codename}.sources"; then
        print_message "$RED" "No Ladybird apt repository found for Ubuntu '${codename}'."
        print_message "$YELLOW" "Check https://ladybird.org/download/ for supported releases."
        rm -f "$key_file" "$sources_file"
        return 1
    fi

    sudo install -d -m 0755 /etc/apt/keyrings
    sudo install -m 0644 "$key_file" /etc/apt/keyrings/ladybird.asc
    sudo install -m 0644 "$sources_file" /etc/apt/sources.list.d/ladybird.sources
    rm -f "$key_file" "$sources_file"

    sudo apt update && sudo apt install -y ladybird
}

install_ladybird_browser() {
    show_ladybird_intro

    if ! confirm "Do you want to continue?"; then
        print_message "$YELLOW" "Installation cancelled."
        return
    fi

    echo
    print_message "$GREEN" "Installing Ladybird..."
    echo

    case "$DISTRO" in
        "Arch")
            install_arch
            ;;
        "Fedora")
            install_fedora
            ;;
        "openSUSE")
            install_opensuse
            ;;
        "Ubuntu")
            install_ubuntu
            ;;
        *)
            print_message "$RED" "Unsupported distribution: $DISTRO"
            return 1
            ;;
    esac
}

install_ladybird_browser
