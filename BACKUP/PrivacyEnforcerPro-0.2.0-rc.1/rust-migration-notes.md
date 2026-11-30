# PrivacyEnforcerPro for Rust

This workspace is a preview of the Rust migration. The GPUI desktop app and the command-line app share the policy catalog and Windows registry implementation. The previous .NET version is preserved in `../BACKUP/PrivacyEnforcerPro-0.2.0-rc.1/`.

## Build and run

Use a Rust MSVC toolchain, the Visual Studio C++ build tools and the Windows SDK. From this directory:

```powershell
cargo gc build --workspace --locked
cargo gc run -p privacy-gui
cargo gc run -p privacy-enforcer -- list
cargo gc run -p privacy-enforcer -- audit
```

If `cargo-gc` is not installed, use the equivalent `cargo build` and `cargo run` commands. GPUI Community Edition is pinned to 0.3.0 and the dependency graph is locked in `Cargo.lock`.

The GUI provides policy selection, read-only auditing, previews, apply and restore. Policy access requires Windows 10 version 2004 (build 19041) or newer, or Windows 11, on native x64 and a supported Pro, Enterprise, Education or IoT Enterprise edition. The command-line catalog and help commands do not require Windows. Windows 10 servicing depends on the edition and release; the app does not check servicing status.

## Apply and restore

Audit and review the impact of each policy first. Enforcement requires an explicit selection, administrator privileges, confirmation and a new backup file inside an existing private local folder. The command line requires an elevated terminal and a typed confirmation. The GUI must be started as administrator for writes; it does not request elevation. The application does not change the folder's permissions. Backups contain the computer name and prior registry values and are not signed or encrypted.

```powershell
cargo gc run -p privacy-enforcer -- enforce --select advertising-id,clipboard-sync
cargo gc run -p privacy-enforcer -- enforce --select advertising-id,clipboard-sync --apply --backup C:\PrivateBackups\privacy-before.json
cargo gc run -p privacy-enforcer -- restore --backup C:\PrivateBackups\privacy-before.json
cargo gc run -p privacy-enforcer -- restore --backup C:\PrivateBackups\privacy-before.json --apply
```

The first and third commands preview only. Apply and restore are not atomic: a failure or concurrent writer can leave partial changes. Keep the backup and audit before retrying. Restore validates the backup against the current machine and catalog, refuses conflicts, and does not accept registry paths from the file. Only restore a trusted backup. The Rust app can restore existing version 1 .NET backups. Backups containing only the original seven policies remain version 1; backups containing newer policy IDs use version 2 and require the Rust app to restore.

The catalog contains 29 opt-in controls, including app permissions, clipboard history and required diagnostic data. Policy mappings and availability come from Microsoft's [Privacy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy), [Experience](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-experience) and [System](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-system) references and the Windows administrative templates. App policies affect covered Windows apps; per-app overrides and desktop apps can behave differently.

A configured registry value is not proof of effective enforcement. MDM and Group Policy can override or reapply settings. The app does not disable services, security controls, updates, logs or network connectivity. Montserrat is bundled under the [SIL Open Font License](crates/privacy-gui/assets/OFL.txt).

The Rust implementation has not been validated for native writes or policy propagation in disposable Windows 10 and Windows 11 VMs. Do not treat it as a production release until the checks in `../docs/WINDOWS-VALIDATION.md` are completed on both. The existing Windows release artifact workflow still builds the .NET executable; the Rust workflow builds and checks the preview without publishing it.
