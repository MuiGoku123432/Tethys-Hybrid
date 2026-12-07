#!/usr/bin/env bash
# The project gate on the pinned toolchain (DEC-P25-24).
#
# Every cargo, clippy and rustfmt call goes to the toolchain named in rust-toolchain.toml,
# never to whatever `cargo` comes first on PATH (on this machine Homebrew's, whose clippy is
# newer and reports fewer lints). The script puts the pinned toolchain's own bin directory
# first on PATH, sets RUSTUP_TOOLCHAIN, and then checks `rustc`, `cargo`, `cargo clippy` and
# `rustfmt` against the pin; any other version or location stops it before it runs anything.
#
# usage: scripts/gate.sh <step> [args]
#   versions          print and check the toolchain (every step runs this first)
#   fmt               cargo fmt --all -- --check
#   clippy            cargo clippy --release --workspace --all-targets -- -D warnings
#   test              cargo test --release --workspace
#   pins              the byte pins: kinematic, per-tile, Physical legacy at N and 1 threads,
#                     per_tile_histories, kinematic_rules_match, kept uplift / classes / sheet
#   eng08 [BASE_REF]  ENG-08 fixed set with the working tree's binary; its 54 per-tile lines must
#                     equal 02.4-ENG08-BASE.txt; with BASE_REF, the whole manifest must also equal
#                     the one BASE_REF's tree gives (built from `git archive` in its own target dir)
#   all [BASE_REF]    versions, fmt, clippy, test, pins, eng08
#   cargo ARGS...     any cargo command on the checked toolchain (builds and ad-hoc runs)
#
# Scratch goes under target/tmp/gate/ (removed by `eng08` when it passes).
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

fail() {
    echo "gate: FAIL: $*" >&2
    exit 1
}

channel=$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)
[ -n "$channel" ] || fail "no channel in rust-toolchain.toml"
case "$channel" in
    [0-9]*.[0-9]*.[0-9]*) ;;
    *) fail "rust-toolchain.toml channel '$channel' is not an exact x.y.z version" ;;
esac
minor=$(echo "$channel" | cut -d. -f2)

# rustup itself: on PATH, or in the default cargo home.
rustup_bin=$(command -v rustup || true)
if [ -z "$rustup_bin" ] && [ -x "${CARGO_HOME:-$HOME/.cargo}/bin/rustup" ]; then
    rustup_bin="${CARGO_HOME:-$HOME/.cargo}/bin/rustup"
fi
[ -n "$rustup_bin" ] || fail "rustup not found (needed to locate toolchain $channel)"

# Never let a check download a toolchain: rustup would otherwise install a missing one.
export RUSTUP_AUTO_INSTALL=0
"$rustup_bin" toolchain list | grep -q "^$channel-" \
    || fail "toolchain $channel is not installed (run: rustup toolchain install $channel)"
rustc_path=$("$rustup_bin" which rustc --toolchain "$channel" 2>/dev/null) \
    || fail "rustup cannot locate rustc in toolchain $channel"
if command -v cygpath >/dev/null 2>&1; then
    rustc_path=$(cygpath -u "$rustc_path")
fi
toolchain_bin=$(dirname "$rustc_path")
export PATH="$toolchain_bin:$PATH"
export RUSTUP_TOOLCHAIN="$channel"
unset RUSTC RUSTDOC RUSTFMT CLIPPY_DRIVER 2>/dev/null || true
if [ -n "${CARGO:-}" ]; then
    unset CARGO
fi

# Where a command resolves, without the .exe suffix Windows adds.
resolved_dir() {
    local p
    p=$(command -v "$1" || true)
    [ -n "$p" ] || fail "$1 not found on PATH"
    dirname "$p"
}

check_versions() {
    local rustc_v cargo_v clippy_v fmt_v tool
    rustc_v=$(rustc --version)
    cargo_v=$(cargo --version)
    clippy_v=$(cargo clippy --version)
    fmt_v=$(rustfmt --version)
    echo "gate: rust-toolchain.toml channel $channel"
    echo "gate: $rustc_v"
    echo "gate: $cargo_v"
    echo "gate: $clippy_v"
    echo "gate: $fmt_v"
    case "$rustc_v" in "rustc $channel "*) ;; *) fail "rustc is '$rustc_v', the pin is $channel" ;; esac
    case "$cargo_v" in "cargo $channel "*) ;; *) fail "cargo is '$cargo_v', the pin is $channel" ;; esac
    case "$clippy_v" in "clippy 0.1.$minor "*) ;; *) fail "clippy is '$clippy_v', the pin $channel ships clippy 0.1.$minor" ;; esac
    for tool in rustc cargo cargo-clippy clippy-driver rustfmt; do
        [ "$(resolved_dir "$tool")" = "$toolchain_bin" ] \
            || fail "$tool resolves to $(command -v "$tool"), not the pinned toolchain's $toolchain_bin"
    done
    echo "gate: versions OK (all from $toolchain_bin)"
}

run() {
    echo "gate: \$ $*"
    "$@"
}

step_fmt() { run cargo fmt --all -- --check; }
step_clippy() { run cargo clippy --release --workspace --all-targets -- -D warnings; }
step_test() { run cargo test --release --workspace; }

step_pins() {
    run cargo test --release -p tethys-engine --test world -- --include-ignored \
        kinematic_ per_tile physical_legacy
    run env TETHYS_PIN_THREADS=1 cargo test --release -p tethys-engine --test world -- --ignored \
        physical_legacy
    run cargo test --release -p tethys-engine --test tectonics -- --include-ignored per_tile_histories
    run cargo test --release -p tethys-engine --lib -- --include-ignored kinematic_rules_match
    run cargo test --release -p tethys-engine --test world -- --ignored \
        kept_uplift the_classes_rule a_sheet_body
}

eng08_manifest() {
    # <binary> <scratch dir> <manifest>
    run bash .github/scripts/eng08-fixed-set.sh "$1" "$2" "$3"
}

step_eng08() {
    local base_ref=${1:-} scratch="$root/target/tmp/gate" baseline
    baseline=".planning/phases/02.4-physical-engine-layered-mantle-and-subduction/02.4-ENG08-BASE.txt"
    [ -f "$baseline" ] || fail "missing $baseline"
    mkdir -p "$scratch"
    run cargo build --release --locked -p tethys-cli
    eng08_manifest "$root/target/release/tethys" "$scratch/eng08-new" "$scratch/manifest-new.txt"
    if ! diff <(awk '$2 !~ /^world\//' "$baseline") <(awk '$2 !~ /^world\//' "$scratch/manifest-new.txt"); then
        fail "ENG-08 per-tile lines differ from $baseline"
    fi
    echo "gate: ENG-08 per-tile lines equal $baseline ($(awk '$2 !~ /^world\//' "$baseline" | wc -l | tr -d ' ') lines)"
    if [ -n "$base_ref" ]; then
        local src="$scratch/base-src"
        rm -rf "$src"
        mkdir -p "$src"
        git archive "$base_ref" | tar -x -C "$src"
        (cd "$src" && run cargo build --release --locked -p tethys-cli --target-dir "$scratch/base-target")
        eng08_manifest "$scratch/base-target/release/tethys" "$scratch/eng08-base" "$scratch/manifest-base.txt"
        if ! diff "$scratch/manifest-base.txt" "$scratch/manifest-new.txt"; then
            fail "ENG-08 manifest differs from $base_ref's"
        fi
        echo "gate: ENG-08 $(wc -l <"$scratch/manifest-new.txt" | tr -d ' ') of $(wc -l <"$scratch/manifest-base.txt" | tr -d ' ') lines equal $base_ref's manifest"
    fi
    cp "$scratch/manifest-new.txt" "$root/target/gate-eng08-manifest.txt"
    rm -rf "$scratch"
}

[ "$#" -ge 1 ] || { sed -n '2,24p' "$0" >&2; exit 2; }
step=$1
shift
check_versions
case "$step" in
    versions) ;;
    fmt) step_fmt ;;
    clippy) step_clippy ;;
    test) step_test ;;
    pins) step_pins ;;
    eng08) step_eng08 "${1:-}" ;;
    all)
        step_fmt
        step_clippy
        step_test
        step_pins
        step_eng08 "${1:-}"
        echo "gate: all steps passed"
        ;;
    cargo) run cargo "$@" ;;
    *) fail "unknown step '$step'" ;;
esac
