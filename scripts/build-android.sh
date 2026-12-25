#!/usr/bin/env bash
# Builds the debug-signed arm64 APK with the Termux agent embedded.
# Runs on Linux and macOS with JDK 17, the Android SDK and the NDK; on Windows, run it in WSL.
set -euo pipefail

: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}"
: "${NDK_HOME:?Set NDK_HOME to the Android NDK}"

case "$(uname -s)" in
  Linux) host=linux-x86_64 ;;
  # The macOS NDK keeps this name for its universal (Intel and Apple Silicon) binaries.
  Darwin) host=darwin-x86_64 ;;
  *) echo "Unsupported host $(uname -s); on Windows, run this script in WSL." >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."

# The agent is a plain Linux binary for Termux, built like CI's agent-android job.
bin="$NDK_HOME/toolchains/llvm/prebuilt/$host/bin"
export CC_aarch64_linux_android="$bin/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
# Vendored OpenSSL needs ranlib; NDK r23+ ships only the llvm- one.
export RANLIB_aarch64_linux_android="$bin/llvm-ranlib"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android24-clang"
rustup target add aarch64-linux-android
cargo build --release --target aarch64-linux-android --no-default-features --features agent \
  --bin axis-agent --manifest-path src-tauri/Cargo.toml

# The app embeds the agent with include_bytes!, which needs an absolute path.
target_dir=$(cd "${CARGO_TARGET_DIR:-src-tauri/target}" && pwd)
export AXIS_AGENT_PATH="$target_dir/aarch64-linux-android/release/axis-agent"

pnpm tauri android build --apk --target aarch64

apk="$PWD/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk"
test -f "$apk" || { echo "No APK at $apk" >&2; exit 1; }
echo "APK: $apk"
