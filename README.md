# Privacy Enforcer

A Windows privacy tool for reviewing and managing selected system policies. The desktop app is built with Rust and GPUI; a command-line interface is included for scripted audits and previews.

[Download the preview](https://github.com/Master0fFate/PrivacyEnforcerPS/releases) · [Windows validation checklist](docs/WINDOWS-VALIDATION.md)

> **Preview software:** Native policy writes and restoration have not yet been validated in disposable Windows 10 and Windows 11 VMs. Do not rely on this release for production or managed devices.

![Privacy Enforcer showing the audit and selection review with simulated values](docs/policy-audit.png)

*Interface example with simulated registry values.* Each segment represents a policy in catalog order. The totals cover the full audit, including policies hidden by a filter. Matching, different or absent, and unreadable values are counted separately.

Use **Selected** to review choices across Windows and app access. **Preview selection** reads the values again. Changing the selection invalidates the preview. If every selected value already matches, there is nothing to apply.

## What it does

Privacy Enforcer audits 29 opt-in registry policies, including app access to the camera, microphone, location and other data; clipboard history and synchronization; and Windows diagnostic data. Select individual policies to review their current and requested values before applying them.

Applying changes requires administrator privileges, explicit confirmation and a new backup. Restore previews the backup, checks for conflicting changes and restores the original values. Nothing is selected or changed automatically. The application does not request elevation itself.

A stored value is not proof that a policy is effective. Windows edition, app-specific exceptions, desktop apps, Group Policy and MDM can affect the result. These controls do not guarantee anonymity or stop all data collection.

## Requirements

- 64-bit Windows 10 version 2004 (build 19041) or newer, or Windows 11
- A supported Pro, Enterprise, Education or IoT Enterprise edition
- A currently serviced Windows installation; the app does not check servicing status
- The [Microsoft Visual C++ Redistributable for x64](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)
- Administrator privileges only when applying or restoring policies

Windows Home, Windows Server and non-x64 systems are not supported for policy access. The CLI's `list` and `help` commands work without accessing policies.

## Getting started

Download the Windows x64 preview archive from [Releases](https://github.com/Master0fFate/PrivacyEnforcerPS/releases), extract it, and open `PrivacyEnforcer.exe`. Review the audit, select only the policies you want, and choose **Preview selection**. Applying and restoring require an administrator session.

The release is unsigned. Windows may show a publisher warning. `SHA256SUMS.txt` contains the archive checksum. Install the x64 Visual C++ Redistributable if Windows reports a missing runtime DLL.

The optional `privacy-enforcer.exe` provides the same policy catalog and read-only previews in a terminal:

```powershell
.\privacy-enforcer.exe list
.\privacy-enforcer.exe audit --json
.\privacy-enforcer.exe enforce --select advertising-id,clipboard-sync
```

## Backups and restore

Before applying, choose a new backup file in an existing private local folder. Backups contain the computer name and previous registry values; they are not signed or encrypted. The app does not change folder permissions, so protect the folder yourself and restore only trusted files.

Apply and restore are not atomic. A failure or another policy manager can leave partial changes. Keep the backup, audit the current state, and preview recovery before retrying. Restore backups in reverse chronological order.

The Rust app can restore version 1 backups from the previous .NET release. Backups containing newer policy IDs use version 2 and require the Rust app to restore.

## Build from source

Install Rust 1.95 or newer, the Windows MSVC toolchain, Visual Studio C++ build tools and the Windows SDK. From the repository root:

```powershell
cargo build --workspace --locked
cargo run -p privacy-gui
cargo run -p privacy-enforcer -- list
```

GPUI Community Edition is pinned in `Cargo.lock`. The bundled Montserrat font is distributed under its [SIL Open Font License](crates/privacy-gui/assets/OFL.txt).

## Scope

The app does not disable Microsoft Defender, Windows Update, UAC, event logs, services, scheduled tasks or network connectivity. It does not delete logs or browser data, run scripts from the internet, or install persistence.

The previous .NET application and older PowerShell sources are retained in [`BACKUP/`](BACKUP/). They are historical material, not part of the current app. Do not run the archived scripts.

Policy references: [Privacy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy), [Experience](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-experience), and [System](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-system).
