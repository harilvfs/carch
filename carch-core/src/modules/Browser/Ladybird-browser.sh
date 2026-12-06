#!/usr/bin/env bash

source "$(dirname "$0")/../colors.sh" > /dev/null 2>&1
source "$(dirname "$0")/../detect-distro.sh" > /dev/null 2>&1
source "$(dirname "$0")/../packages.sh" > /dev/null 2>&1

pick_distro_flag() {
    DISTRO_FLAG=""
    local options=("Fedora 44" "openSUSE Tumbleweed" "Arch Linux" "Back")
    show_menu "Distro package" "${options[@]}"
    local index
    get_choice "${#options[@]}"
    index=$?
    case "${options[$((index - 1))]}" in
        "Fedora 44") DISTRO_FLAG="--fedora" ;;
        "openSUSE Tumbleweed") DISTRO_FLAG="--opensuse" ;;
        "Arch Linux") DISTRO_FLAG="--archlinux" ;;
    esac
}

show_ladybird_intro() {
    clear
    print_message "$YELLOW" "=== Ladybird Browser (Nightly) ==="
    echo
    print_message "$RED" "WARNING: Ladybird is pre-alpha software, not a released browser."
    print_message "$RED" "It is only suitable for developer use and may be unstable."
    echo
    print_message "$YELLOW" "This nightly build is NOT from the upstream Ladybird developers."
    print_message "$YELLOW" "It is built by me at https://github.com/harilvfs/ladybird-nightly"
    echo
    print_message "$CYAN" "Native packages exist for Fedora 44, openSUSE Tumbleweed, and Arch Linux."
    print_message "$CYAN" "The installer uses the native package first, then the AppImage, then the Flatpak."
    print_message "$CYAN" "The AppImage installs to your home directory. Flatpak needs Flathub for the KDE runtime."
    echo
    print_message "$CYAN" "For more info: https://github.com/LadybirdBrowser/ladybird"
    echo
}

install_ladybird_browser() {
    local install_flag=""
    local cancelled=0
    local options=("Automatic (recommended)" "AppImage" "Flatpak" "Force a distro package" "Uninstall" "Exit")

    while true; do
        show_ladybird_intro
        show_menu "Install method" "${options[@]}"
        local choice_index
        get_choice "${#options[@]}"
        choice_index=$?
        local choice="${options[$((choice_index - 1))]}"

        case "$choice" in
            "Automatic (recommended)")
                break
                ;;
            "AppImage")
                install_flag="--appimage"
                break
                ;;
            "Flatpak")
                install_flag="--flatpak"
                break
                ;;
            "Force a distro package")
                pick_distro_flag
                if [[ -n "$DISTRO_FLAG" ]]; then
                    install_flag="$DISTRO_FLAG"
                    break
            fi
                ;;
            "Uninstall")
                install_flag="--uninstall"
                break
                ;;
            *)
                cancelled=1
                break
                ;;
        esac
    done

    if [[ "$cancelled" -eq 1 ]]; then
        print_message "$YELLOW" "Installation cancelled."
        return
    fi

    if ! confirm "Do you want to continue?"; then
        print_message "$YELLOW" "Installation cancelled."
        return
    fi

    echo
    print_message "$CYAN" "Downloading the installer..."

    local temp_dir
    temp_dir=$(mktemp -d)
    local installer="$temp_dir/install.sh"

    if ! curl -fsSL "https://raw.githubusercontent.com/harilvfs/ladybird-nightly/main/install.sh" -o "$installer"; then
        print_message "$RED" "Failed to download the installer."
        rm -rf "$temp_dir"
        return 1
    fi

    chmod +x "$installer"

    local install_args=()
    if [[ -n "$install_flag" ]]; then
        install_args=("$install_flag")
    fi

    print_message "$CYAN" "Running the installer..."
    if "$installer" "${install_args[@]}"; then
        print_message "$GREEN" "Done."
    else
        print_message "$RED" "The installer failed. Check the output above for details."
    fi

    rm -rf "$temp_dir"
}

install_ladybird_browser
