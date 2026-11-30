# Windows validation

The Rust preview has not yet been validated for native registry writes or policy propagation. Use disposable, snapshotted Windows 10 and Windows 11 VMs with explicit authorization. Record the edition, build, app version, selected policies, observed behavior and remaining limitations. Do not publish machine identifiers or backup files.

1. As a standard user, open the desktop app and run `privacy-enforcer.exe list`, `audit`, and a selected `enforce` preview. Confirm no files or registry values change and no elevation prompt appears.
2. Record the selected registry values and types independently. Include an absent value, an explicit DWORD zero and an unexpected non-DWORD value.
3. In an administrator session, preview a policy and cancel. Confirm no change. For the CLI, confirm redirected input cannot approve a write.
4. Apply one selected policy with a new backup in a private local directory. Verify the backup, desired DWORD, read-back and unchanged unrelated settings independently.
5. Repeat the same apply and confirm no new write or backup. Preview and restore the backup; verify the original presence, type and value. Repeat the restore.
6. Check an unwritable backup folder, an existing filename, malformed or oversized backup and unsupported registry type. Each must stop before the first write.
7. Exercise partial recovery and an independently changed value. Restore must report a conflict instead of automatically overwriting it. Do not simulate failures on a production machine.
8. Validate each high-impact policy separately, including camera, microphone, location, speech, app access and background activity. Check app exceptions, desktop apps, policy refresh and restart behavior.
9. Verify Windows Update, Defender, event logging, authentication and connectivity remain functional.
10. Check the custom window frame, resizing, maximize, restore and high-contrast fallback on both Windows versions. Confirm unsupported editions and builds are rejected without writes.

Policy status reports the stored registry value, not effective enforcement. A successful check on one edition does not establish behavior on another.
