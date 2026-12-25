#!/usr/bin/env bash
# Falco installer for Linux.
#
#   curl -fsSL https://falco.lothnic.dev/install.sh | bash
#
# Installs system dependencies, then Falco itself under the current user's
# account. See --help for options.
set -euo pipefail

REPO="Lothnic/falco"
REF="${FALCO_REF-}"
REF_IS_TAG=0
ASSUME_YES=0
SKIP_DEPS=0
WITH_UI=0
TMP_DIR=""

say() {
    printf '%s\n' "$*"
}

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

usage() {
    cat <<'EOF'
Install Falco for the current user.
Verified 0.1.0 installations are replaced by a clean install; settings and models stay.

Usage: install.sh [options]

Options:
  -y, --yes        Install required system packages without asking.
      --no-deps    Skip system packages; install them yourself first.
      --with-ui    Build the dashboard locally instead of using the matching release bundle.
      --ref REF    Install a branch, tag, or commit (default: latest release).
  -h, --help       Show this help.

Environment:
  FALCO_REF             Same as --ref.
  PHONON_INSTALL_BASE   Install root (default: ~/.local/share/falco-app).
  PHONON_BIN_DIR        Command directory (default: ~/.local/bin).
  PHONON_DESKTOP_DIR    Desktop-entry directory.

Examples:
  curl -fsSL https://falco.lothnic.dev/install.sh | bash
  curl -fsSL https://falco.lothnic.dev/install.sh | bash -s -- --with-ui
EOF
}

parse_args() {
    while (($#)); do
        case "$1" in
            -y | --yes) ASSUME_YES=1 ;;
            --no-deps) SKIP_DEPS=1 ;;
            --with-ui | --with-rune) WITH_UI=1 ;;
            --ref)
                (($# >= 2)) || die "--ref needs a value"
                [[ -n "$2" ]] || die "--ref needs a value"
                REF="$2"
                shift
                ;;
            --ref=*)
                REF="${1#*=}"
                [[ -n "$REF" ]] || die "--ref needs a value"
                ;;
            -h | --help)
                usage
                exit 0
                ;;
            *) die "unknown option: $1 (try --help)" ;;
        esac
        shift
    done

    if [[ -n "$REF" ]]; then
        validate_ref
    fi
}

validate_ref() {
    [[ "$REF" =~ ^[A-Za-z0-9][A-Za-z0-9._/~-]*$ && "$REF" != *..* ]] ||
        die "invalid ref: $REF"
}

require_user() {
    [[ "$(uname -s)" == "Linux" ]] || die "Falco is a Linux app."
    ((EUID != 0)) ||
        die "Run this as your normal user, not root; Falco installs into your home directory."
    for command in curl tar; do
        command -v "$command" >/dev/null 2>&1 ||
            die "$command is required but was not found."
    done
}

apt_missing_packages() {
    local package
    for package in \
        python3 python3-venv python3-pip python3-gi python3-gi-cairo \
        python3-dbus python3-evdev gir1.2-gtk-3.0 \
        gir1.2-ayatanaappindicator3-0.1 libportaudio2 wl-clipboard \
        libxkbcommon-x11-0; do
        if ! dpkg-query -W -f='${Status}' "$package" 2>/dev/null |
            grep -q 'ok installed'; then
            printf '%s\n' "$package"
        fi
    done
}

confirm_packages() {
    local manager="$1"
    shift

    if ((ASSUME_YES)); then
        return 0
    fi
    if [[ ! -r /dev/tty ]]; then
        die "No terminal is available to confirm package installation.
Re-run with --yes, or install the packages yourself and use --no-deps."
    fi

    printf 'Install system packages with %s?\n  %s\n[Y/n] ' \
        "$manager" "$*"
    local answer
    read -r answer < /dev/tty || answer=""
    case "$answer" in
        "" | y | Y | yes | YES | Yes) ;;
        *)
            die "Cancelled. Install the packages from linux/README.md and rerun with --no-deps."
            ;;
    esac
}

install_deps() {
    local manager=""
    if command -v apt-get >/dev/null 2>&1; then
        manager="apt"
    elif command -v dnf >/dev/null 2>&1; then
        manager="dnf"
    elif command -v pacman >/dev/null 2>&1; then
        manager="pacman"
    elif command -v zypper >/dev/null 2>&1; then
        manager="zypper"
    fi

    [[ -n "$manager" ]] ||
        die "No supported package manager found.
Install the dependencies from https://github.com/$REPO/blob/main/linux/README.md
and rerun with --no-deps."

    command -v sudo >/dev/null 2>&1 ||
        die "sudo is required to install system packages.
Install the dependencies yourself and rerun with --no-deps."

    local -a packages=()
    case "$manager" in
        apt)
            mapfile -t packages < <(apt_missing_packages)
            if ((${#packages[@]} == 0)); then
                say "System packages already present."
                return 0
            fi
            confirm_packages "apt" "${packages[@]}"
            sudo apt-get update </dev/null
            sudo env DEBIAN_FRONTEND=noninteractive \
                apt-get install -y "${packages[@]}" </dev/null
            ;;
        dnf)
            packages=(
                python3 python3-pip python3-gobject python3-cairo
                python3-dbus python3-evdev gtk3
                libayatana-appindicator-gtk3 portaudio wl-clipboard
                libxkbcommon-x11
            )
            confirm_packages "dnf" "${packages[@]}"
            sudo dnf install -y "${packages[@]}" </dev/null
            ;;
        pacman)
            packages=(
                python python-pip python-gobject python-cairo python-dbus
                python-evdev gtk3 libayatana-appindicator portaudio
                wl-clipboard libxkbcommon-x11
            )
            confirm_packages "pacman" "${packages[@]}"
            sudo pacman -S --needed --noconfirm "${packages[@]}" </dev/null
            ;;
        zypper)
            packages=(
                python3 python3-pip python3-gobject python3-cairo
                python3-dbus-python python3-evdev gtk3
                libayatana-appindicator3-1 portaudio wl-clipboard
                libxkbcommon-x11-0
            )
            confirm_packages "zypper" "${packages[@]}"
            sudo zypper --non-interactive install "${packages[@]}" </dev/null
            ;;
    esac
}

check_python() {
    [[ -x /usr/bin/python3 ]] ||
        die "/usr/bin/python3 was not found; Falco needs Python 3.10-3.14."

    local version
    version="$(/usr/bin/python3 -c \
        'import sys; print("%d.%d" % sys.version_info[:2])')" ||
        die "Could not run /usr/bin/python3."

    case "$version" in
        3.10 | 3.11 | 3.12 | 3.13 | 3.14) ;;
        *) die "Python $version is not supported; Falco needs Python 3.10-3.14." ;;
    esac

    if ! /usr/bin/python3 -c 'import gi, dbus' 2>/dev/null; then
        die "Python modules gi and dbus are missing.
Install the dependencies from https://github.com/$REPO/blob/main/linux/README.md
and try again."
    fi
}

# The newest version tag in a list of releases, or nothing. GitHub's "latest"
# may be an older one, kept there for the updater of Falco 0.3.0 and before.
# The order is update_checker.py's: 2.0-2.8 come before every other number.
newest_tag() {
    /usr/bin/python3 -c '
import json, re, sys

def order(tag):
    numbers = tuple(int(part) for part in tag.lstrip("v").split("."))
    return (not (2, 0) <= numbers[:2] <= (2, 8), numbers)

tags = [release["tag_name"] for release in json.load(sys.stdin)
        if not release.get("draft") and not release.get("prerelease")
        and re.fullmatch(r"v?\d+(\.\d+)*", release["tag_name"])]
print(max(tags, key=order, default=""))'
}

resolve_ref() {
    [[ -z "$REF" ]] || return 0
    local status metadata="$TMP_DIR/releases.json"
    status="$(curl -sSL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 \
        -o "$metadata" -w '%{http_code}' "https://api.github.com/repos/$REPO/releases?per_page=30")" ||
        die "Could not look up the latest Falco release. Use --ref to select a version."
    case "$status" in
        200)
            REF="$(newest_tag < "$metadata")" ||
                die "Could not read the latest Falco release tag. Use --ref to select a version."
            if [[ -z "$REF" ]]; then
                REF="main"
                say "Falco has no published release yet. Installing the preview from main."
                return 0
            fi
            validate_ref
            REF_IS_TAG=1
            ;;
        *)
            die "Could not look up the latest Falco release (HTTP $status). Use --ref to select a version."
            ;;
    esac
}

download_source() {
    local archive="$TMP_DIR/source.tar.gz"
    local url="https://github.com/$REPO/archive/$REF.tar.gz"
    if ((REF_IS_TAG)); then
        url="https://github.com/$REPO/archive/refs/tags/$REF.tar.gz"
    fi

    say "Downloading Falco ($REF)…"
    curl -fL --proto '=https' --tlsv1.2 --retry 3 --connect-timeout 15 \
        --silent --show-error -o "$archive" "$url" ||
        die "Could not download $url"

    tar -xzf "$archive" -C "$TMP_DIR" ||
        die "Could not extract the source archive."

    SOURCE_DIR="$(find "$TMP_DIR" -mindepth 1 -maxdepth 1 -type d -print -quit)"
    [[ -n "$SOURCE_DIR" && -x "$SOURCE_DIR/linux/install.sh" ]] ||
        die "The downloaded archive did not contain linux/install.sh."
}

build_ui() {
    ((WITH_UI)) || return 0

    command -v cargo >/dev/null 2>&1 ||
        die "--with-ui needs Rust 1.100.1 or newer.
Install Rust from https://rustup.rs, or rerun without --with-ui."

    say "Building the dashboard and overlay (this can take a while)…"
    (
        # Older releases keep the dashboard in linux/rune-overlay.
        cd "$SOURCE_DIR/linux/falco-ui" 2>/dev/null || cd "$SOURCE_DIR/linux/rune-overlay"
        cargo build --release --locked --target-dir target
        sed -n 's/^version = "\([0-9.]*\)"$/\1/p' ../pyproject.toml > target/release/VERSION
    ) </dev/null || die "The dashboard build failed. Rerun without --with-ui for the GTK tray."
}

run_installer() {
    say "Installing Falco…"
    (cd "$SOURCE_DIR" && bash linux/install.sh) </dev/null
}

main() {
    parse_args "$@"
    require_user
    if ((SKIP_DEPS)); then
        say "Skipping system packages (--no-deps)."
    else
        install_deps
    fi
    check_python
    TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/falco-install.XXXXXX")"
    trap 'rm -rf -- "$TMP_DIR"' EXIT
    resolve_ref
    download_source
    build_ui
    run_installer
}

main "$@"
