#!/usr/bin/env bash

source "$(dirname "$0")/../colors.sh" > /dev/null 2>&1
source "$(dirname "$0")/../packages.sh" > /dev/null 2>&1

confirm_ladybird() {
    local answer
    while true; do
        read -rp "$(printf "%b%s%b" "$CYAN" "Do you want to continue? [y/N]: " "$NC")" answer
        case ${answer,,} in
            y | yes) return 0 ;;
            n | no | "") return 1 ;;
            *) print_message "$YELLOW" "Please answer with y/yes or n/no." ;;
        esac
    done
}

install_ladybird_nightly() {
    clear
    print_message "$YELLOW" "=== Ladybird Browser (Nightly) ==="
    echo
    print_message "$YELLOW" "This nightly build is NOT from the upstream Ladybird developers."
    print_message "$YELLOW" "It is built by me at https://github.com/harilvfs/ladybird-nightly"
    echo

    if ! confirm_ladybird; then
        print_message "$YELLOW" "Installation cancelled."
        return
    fi

    local temp_dir
    temp_dir=$(mktemp -d)
    local installer="$temp_dir/install.sh"

    if ! curl -fsSL "https://harilvfs.github.io/ladybird-nightly/nightly" -o "$installer"; then
        print_message "$RED" "Failed to download the installer."
        rm -rf "$temp_dir"
        return 1
    fi

    chmod +x "$installer"

    if "$installer" "$@"; then
        print_message "$GREEN" "Done"
    else
        print_message "$RED" "The installer failed. Check the output above for details."
    fi

    rm -rf "$temp_dir"
}

install_ladybird_nightly "$@"
