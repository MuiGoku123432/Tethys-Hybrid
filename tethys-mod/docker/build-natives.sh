#!/usr/bin/env bash
# Cross-builds the tethys-jni native for six targets and packs them into one LZ4-frame zip (PKG-01).
# Runs inside the tethys-natives image with the repository mounted at /io:
#   docker run --rm -v "$PWD":/io -w /io tethys-natives bash tethys-mod/docker/build-natives.sh
# Outputs: target/natives/stage/<six libraries>, target/natives/tethys_natives.zip.l4z, target/natives/SHA256SUMS
set -euo pipefail

cd /io

# Pitfall 2: only zig 0.16.0 links the macOS cdylib with the pinned cargo-zigbuild.
zig_version=$(zig version)
if [ "$zig_version" != "0.16.0" ]; then
    echo "zig version is '$zig_version', expected 0.16.0" >&2
    exit 1
fi
if ! rustc --version | grep -q '1\.98\.1'; then
    echo "rustc is '$(rustc --version)', expected 1.98.1" >&2
    exit 1
fi

# Pitfall 3: an abort panic strategy would turn a Rust panic into a dead JVM.
if grep -rEn --include=Cargo.toml '^[[:space:]]*panic[[:space:]]*=[[:space:]]*"abort"' . ; then
    echo "panic = \"abort\" found in a Cargo.toml (see lines above); the native must unwind" >&2
    exit 1
fi

export CARGO_TARGET_DIR=/io/target/docker
out=/io/target/natives
stage="$out/stage"
rm -rf "$out"
mkdir -p "$stage"

# Linux, glibc 2.17 floor.
cargo zigbuild --release --locked -p tethys-jni --target x86_64-unknown-linux-gnu.2.17
cargo zigbuild --release --locked -p tethys-jni --target aarch64-unknown-linux-gnu.2.17
# macOS, minos 13.0. No Apple SDK: zig links against its own bundled libc stubs.
MACOSX_DEPLOYMENT_TARGET=13.0 cargo zigbuild --release --locked -p tethys-jni --target x86_64-apple-darwin
MACOSX_DEPLOYMENT_TARGET=13.0 cargo zigbuild --release --locked -p tethys-jni --target aarch64-apple-darwin
# Windows, MSVC ABI against the cached CRT and SDK.
cargo xwin build --release --locked -p tethys-jni --target x86_64-pc-windows-msvc
cargo xwin build --release --locked -p tethys-jni --target aarch64-pc-windows-msvc

# Copied unchanged: no strip and no install_name_tool, either would invalidate the linker-applied
# ad-hoc signature of the macOS arm64 dylib (Pitfall 5).
cp "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/libtethys_jni.so"   "$stage/tethys_x86_64_linux.so"
cp "$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/libtethys_jni.so"  "$stage/tethys_aarch64_linux.so"
cp "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/libtethys_jni.dylib"     "$stage/tethys_x86_64_macos.dylib"
cp "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/libtethys_jni.dylib"    "$stage/tethys_aarch64_macos.dylib"
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/tethys_jni.dll"       "$stage/tethys_x86_64_windows.dll"
cp "$CARGO_TARGET_DIR/aarch64-pc-windows-msvc/release/tethys_jni.dll"      "$stage/tethys_aarch64_windows.dll"

check_format() {
    local name=$1 pattern=$2
    local described
    described=$(file -b "$stage/$name")
    if ! grep -qE "$pattern" <<<"$described"; then
        echo "FORMAT MISMATCH: $name is '$described', expected /$pattern/" >&2
        return 1
    fi
    echo "ok  $name: $described"
}

failed=0
check_format tethys_x86_64_linux.so      '^ELF 64-bit LSB shared object, x86-64'   || failed=1
check_format tethys_aarch64_linux.so     '^ELF 64-bit LSB shared object, ARM aarch64' || failed=1
check_format tethys_x86_64_macos.dylib   '^Mach-O 64-bit .*x86_64.* shared library' || failed=1
check_format tethys_aarch64_macos.dylib  '^Mach-O 64-bit .*arm64.* shared library' || failed=1
check_format tethys_x86_64_windows.dll   '^PE32\+ executable \(DLL\).* x86-64'     || failed=1
check_format tethys_aarch64_windows.dll  '^PE32\+ executable \(DLL\).* Aarch64'    || failed=1
[ "$failed" -eq 0 ] || exit 1

# One archive: zip stores the bytes unchanged, then an LZ4 frame around it (NativeLibrary reads it
# with LZ4FrameInputStream + ZipInputStream).
(cd "$stage" && zip -X -9 -j "$out/tethys_natives.zip" \
    tethys_x86_64_linux.so tethys_aarch64_linux.so \
    tethys_x86_64_macos.dylib tethys_aarch64_macos.dylib \
    tethys_x86_64_windows.dll tethys_aarch64_windows.dll)
lz4 -9 -q -f "$out/tethys_natives.zip" "$out/tethys_natives.zip.l4z"
rm "$out/tethys_natives.zip"

(cd "$out" && sha256sum stage/* tethys_natives.zip.l4z > SHA256SUMS)
cat "$out/SHA256SUMS"
