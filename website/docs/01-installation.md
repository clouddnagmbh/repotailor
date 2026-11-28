# Installation

RepoTailor runs on macOS 11 or later (Apple silicon and Intel, one universal app) and on Windows 10 or 11 (x64 and ARM64). You need no account and no other Git installation: RepoTailor has its own Git engine.

## macOS

Download `RepoTailor_<version>_macos_universal.dmg` from the [download page](../download.html), open it and drag RepoTailor to Applications. The app is signed with a Developer ID and notarized by Apple, so it opens without a warning.

With Homebrew:

```
brew install --cask clouddnagmbh/tap/repotailor
```

The cask also links the `repotailor` command into your PATH. Without Homebrew, the command lives inside the app. Link it yourself once:

```
ln -s /Applications/RepoTailor.app/Contents/MacOS/repotailor /usr/local/bin/repotailor
```

## Windows

Run `RepoTailor_<version>_windows_x64-setup.exe` (or `arm64` on ARM devices). It installs for the current user, needs no administrator rights, and adds the install folder with `repotailor.exe` to your user PATH. Open a new terminal afterwards.

With winget:

```
winget install CloudDNA.RepoTailor
```

SmartScreen can show a warning for a new certificate until it has built up a reputation. The installer is signed; check it with the SHA-256 in `SHA256SUMS` on the release page.

## Updating

RepoTailor never checks for updates, because it never contacts a server of ours. Update with `brew upgrade --cask repotailor`, `winget upgrade CloudDNA.RepoTailor`, or by downloading the new version. Your settings and your repositories are untouched by an update.

## Uninstalling

Drag the app to the trash (macOS) or use Apps and Features (Windows). `brew uninstall --cask --zap repotailor` also removes the settings. Your repositories keep their data under `refs/repotailor/` and `.git/repotailor/`; `git` ignores it, and you can delete those refs if you want to.

## Credentials

RepoTailor uses your SSH keys and agent from `~/.ssh` (see [Hosts and SSH](hosts-and-ssh.md)). HTTPS passwords and tokens go into the system keychain: the macOS Keychain or the Windows Credential Manager.
