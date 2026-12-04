---
description: Download and install Axis Git client on Windows, macOS, or Linux. Stable and nightly release channels available.
---

# Installation

## Requirements

- **Git** must be installed on your system
- Supported platforms: macOS, Windows, Linux, and [Android](#android) (build from source)

## Release Channels

Axis offers two release channels to suit your needs:

### Stable

Stable releases are thoroughly tested and recommended for most users. They receive bug fixes and security updates.

- **Best for**: Daily use, production workflows
- **Updates**: Regular releases with tested features
- **Auto-update**: Enabled by default

### Nightly

Nightly builds include the latest features and improvements, built automatically from the main branch. These may contain experimental features or bugs.

- **Best for**: Testing new features, providing feedback
- **Updates**: Built daily when changes are made
- **Auto-update**: Nightly builds update to newer nightly builds

::: warning
Nightly builds may be unstable. Not recommended for critical workflows.
:::

## Download

Download from [GitHub Releases](https://github.com/Choochmeque/Axis/releases):

- **Stable**: Look for version numbers like `v1.0.0`
- **Nightly**: Look for tags ending with `-nightly`

| Platform | Format |
|----------|--------|
| macOS | `.dmg` |
| Windows | `.exe` (NSIS installer) |
| Linux | `.AppImage` |

## macOS

1. Download the `.dmg` file
2. Open the disk image
3. Drag Axis to your Applications folder
4. Launch Axis from Applications

::: tip
On first launch, you may need to right-click and select "Open" to bypass Gatekeeper.
:::

## Windows

1. Download the `.exe` installer
2. Run the installer
3. Follow the installation wizard
4. Launch Axis from the Start menu

## Linux

1. Download the `.AppImage` file
2. Make it executable: `chmod +x Axis-*.AppImage`
3. Run the AppImage

::: tip
You can use [AppImageLauncher](https://github.com/TheAssassin/AppImageLauncher) for better desktop integration.
:::

## Android

On Android, Axis runs its Git backend, `axis-agent`, inside [Termux](https://termux.dev/). There is no Android release yet, so build the APK from source.

### Requirements

- An arm64 device
- Termux from [F-Droid](https://f-droid.org/packages/com.termux/) (the Google Play version is not supported)
- Git in Termux: `pkg install git` (add `openssh` for SSH remotes)

### Build the APK

In a checkout where `pnpm install` has run, on Linux or macOS (on Windows, use WSL), with JDK 17, the Android SDK and the Android NDK installed:

```bash
ANDROID_HOME=/path/to/android-sdk NDK_HOME=/path/to/android-ndk scripts/build-android.sh
```

The script prints the path of the APK. The APK is signed with your machine's debug key, so an APK built on another machine can't update it: uninstall Axis first.

### Set Up

1. Install the APK and open Axis
2. Copy the script Axis shows, paste it into Termux, then return to Axis
3. Enter repository paths as Termux paths: `~` is the Termux home folder

The script installs the agent as `~/axis-agent` and adds a line to `~/.bashrc` that starts it in every new Termux session. After you install a newer APK, Axis shows an update script to run the same way.

::: tip
Axis can't ask for HTTPS credentials or GPG passphrases on Android. Set them up in Termux once, for example with `git config --global credential.helper store`.
:::

::: warning
Android 12 and later can stop the agent in the background. If it keeps stopping, follow the link on the Axis setup page to keep Android from killing Termux. The agent logs to `~/.axis-agent/agent.log`.
:::

Show in folder, the terminal, new windows and automatic updates are not available on Android.
