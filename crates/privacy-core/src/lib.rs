use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::fmt;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivacyPolicy {
    pub id: &'static str,
    pub key: &'static str,
    pub name: &'static str,
    pub desired: i32,
    pub impact: &'static str,
    pub source: &'static str,
}

const fn app_policy(
    id: &'static str,
    name: &'static str,
    impact: &'static str,
    source: &'static str,
) -> PrivacyPolicy {
    PrivacyPolicy {
        id,
        key: r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy",
        name,
        desired: 2,
        impact,
        source,
    }
}

const LEGACY_POLICY_COUNT: usize = 7;

pub static POLICIES: [PrivacyPolicy; 29] = [
    PrivacyPolicy { id: "advertising-id", key: r"SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo", name: "DisabledByGroupPolicy", desired: 1, impact: "Stops apps using the Windows advertising ID; does not block all advertising or tracking.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#disableadvertisingid" },
    PrivacyPolicy { id: "clipboard-sync", key: r"SOFTWARE\Policies\Microsoft\Windows\System", name: "AllowCrossDeviceClipboard", desired: 0, impact: "Prevents clipboard synchronization to other devices; local copy/paste remains available.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#allowcrossdeviceclipboard" },
    PrivacyPolicy { id: "activity-feed", key: r"SOFTWARE\Policies\Microsoft\Windows\System", name: "EnableActivityFeed", desired: 0, impact: "Restricts activity feed publishing and roaming; does not erase previously collected data.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#enableactivityfeed" },
    PrivacyPolicy { id: "online-speech", key: r"SOFTWARE\Policies\Microsoft\InputPersonalization", name: "AllowInputPersonalization", desired: 0, impact: "Disables cloud speech recognition and may prevent voice dictation.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#allowinputpersonalization" },
    PrivacyPolicy { id: "app-camera", key: r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", name: "LetAppsAccessCamera", desired: 2, impact: "Denies camera access to covered Windows apps; video calls can break. Per-app policy overrides and desktop apps need separate review.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesscamera" },
    PrivacyPolicy { id: "app-microphone", key: r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", name: "LetAppsAccessMicrophone", desired: 2, impact: "Denies microphone access to covered Windows apps; calls and recording can break. Per-app policy overrides and desktop apps need separate review.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessmicrophone" },
    PrivacyPolicy { id: "app-location", key: r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", name: "LetAppsAccessLocation", desired: 2, impact: "Denies location access to covered Windows apps; maps and location features can break. Per-app policy overrides and desktop apps need separate review.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesslocation" },
    PrivacyPolicy { id: "required-diagnostics", key: r"SOFTWARE\Policies\Microsoft\Windows\DataCollection", name: "AllowTelemetry", desired: 1, impact: "Limits Windows diagnostic data to the required level. Required diagnostic data is still sent; other applications are not covered.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-system#allowtelemetry" },
    PrivacyPolicy { id: "clipboard-history", key: r"SOFTWARE\Policies\Microsoft\Windows\System", name: "AllowClipboardHistory", desired: 0, impact: "Disables clipboard history. Regular copy and paste continue to work.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-experience#allowclipboardhistory" },
    PrivacyPolicy { id: "feedback-prompts", key: r"SOFTWARE\Policies\Microsoft\Windows\DataCollection", name: "DoNotShowFeedbackNotifications", desired: 1, impact: "Stops Windows Feedback notifications. This does not disable diagnostic data.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-experience#donotshowfeedbacknotifications" },
    PrivacyPolicy { id: "browser-settings-sync", key: r"SOFTWARE\Policies\Microsoft\Windows\SettingSync", name: "DisableWebBrowserSettingSync", desired: 2, impact: "Turns off the Windows browser settings sync group, including history and favorites. Browser-specific sync may be separate.", source: "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-experience#donotsyncbrowsersettings" },
    app_policy("app-account-info", "LetAppsAccessAccountInfo", "Denies covered apps access to account name, picture and other account information.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessaccountinfo"),
    app_policy("app-calendar", "LetAppsAccessCalendar", "Denies covered apps access to calendar data; scheduling integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesscalendar"),
    app_policy("app-call-history", "LetAppsAccessCallHistory", "Denies covered apps access to call history; calling integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesscallhistory"),
    app_policy("app-contacts", "LetAppsAccessContacts", "Denies covered apps access to contacts; contacts and calling integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesscontacts"),
    app_policy("app-email", "LetAppsAccessEmail", "Denies covered apps access to email; mail integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessemail"),
    app_policy("app-messaging", "LetAppsAccessMessaging", "Denies covered apps access to messaging; messaging integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessmessaging"),
    app_policy("app-motion", "LetAppsAccessMotion", "Denies covered apps access to motion data; fitness and motion features may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessmotion"),
    app_policy("app-notifications", "LetAppsAccessNotifications", "Denies covered apps access to notifications; notification integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessnotifications"),
    app_policy("app-phone", "LetAppsAccessPhone", "Denies covered apps access to phone features; calling may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessphone"),
    app_policy("app-radios", "LetAppsAccessRadios", "Denies covered apps control over radios; wireless device controls may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessradios"),
    app_policy("app-tasks", "LetAppsAccessTasks", "Denies covered apps access to tasks; task integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesstasks"),
    app_policy("app-trusted-devices", "LetAppsAccessTrustedDevices", "Denies covered apps access to trusted devices; device integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccesstrusteddevices"),
    app_policy("app-device-sync", "LetAppsSyncWithDevices", "Denies covered apps synchronization with devices; device integrations may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappssyncwithdevices"),
    app_policy("app-diagnostics", "LetAppsGetDiagnosticInfo", "Denies covered apps access to diagnostic information about other apps.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsgetdiagnosticinfo"),
    app_policy("app-background", "LetAppsRunInBackground", "Stops covered apps running in the background; notifications, sync and background tasks may stop.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsruninbackground"),
    app_policy("app-voice-activation", "LetAppsActivateWithVoice", "Denies voice activation to covered apps; voice assistants may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsactivatewithvoice"),
    app_policy("app-voice-on-lock-screen", "LetAppsActivateWithVoiceAboveLock", "Denies covered apps voice activation above the lock screen.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsactivatewithvoiceabovelock"),
    app_policy("app-eye-tracking", "LetAppsAccessGazeInput", "Denies covered apps access to eye tracking; accessibility features may stop working.", "https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-privacy#letappsaccessgazeinput"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
pub struct PolicyValue {
    pub exists: bool,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
pub struct PolicyChange {
    pub id: String,
    pub before: PolicyValue,
    pub desired: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
pub struct PrivacyBackup {
    pub version: i32,
    pub machine: String,
    #[serde(deserialize_with = "deserialize_timestamp")]
    pub created: String,
    pub changes: Vec<PolicyChange>,
}

fn deserialize_timestamp<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = String::deserialize(deserializer)?;
    OffsetDateTime::parse(&value, &Rfc3339).map_err(serde::de::Error::custom)?;
    Ok(value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditFinding {
    pub id: &'static str,
    pub state: AuditState,
    pub current: Option<PolicyValue>,
    pub desired: i32,
    pub impact: &'static str,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditState {
    Configured,
    DifferentOrNotConfigured,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

pub trait PolicyStore {
    fn read(&self, policy: &PrivacyPolicy) -> Result<PolicyValue, Error>;
    fn write(&mut self, policy: &PrivacyPolicy, value: &PolicyValue) -> Result<(), Error>;
}

pub fn policy(id: &str) -> Result<&'static PrivacyPolicy, Error> {
    POLICIES
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| Error(format!("Unknown policy '{id}'. Run list for valid IDs.")))
}

pub fn select<'a>(
    ids: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<&'static PrivacyPolicy>, Error> {
    let mut result = Vec::new();
    for id in ids {
        let item = policy(id)?;
        if !result.contains(&item) {
            result.push(item);
        }
    }
    if result.is_empty() {
        return Err(Error("Select at least one explicit policy ID.".into()));
    }
    Ok(result)
}

pub fn parse_backup(bytes: &[u8]) -> Result<PrivacyBackup, Error> {
    if bytes.len() > 64 * 1024 {
        return Err(Error("Backup exceeds 64 KiB limit.".into()));
    }
    serde_json::from_slice(bytes).map_err(|e| Error(e.to_string()))
}

pub fn serialize_backup(backup: &PrivacyBackup) -> Result<Vec<u8>, Error> {
    serde_json::to_vec_pretty(backup).map_err(|e| Error(e.to_string()))
}

pub fn validate(backup: &PrivacyBackup, machine: &str) -> Result<(), Error> {
    if !matches!(backup.version, 1 | 2)
        || backup.machine != machine
        || backup.changes.len() > POLICIES.len()
    {
        return Err(Error(
            "Invalid backup version, machine identity or change count.".into(),
        ));
    }
    let created =
        OffsetDateTime::parse(&backup.created, &Rfc3339).map_err(|e| Error(e.to_string()))?;
    if created.offset().whole_seconds().abs() > 14 * 60 * 60
        || !(1..=9999).contains(&created.year())
        || !(1..=9999).contains(&created.to_offset(time::UtcOffset::UTC).year())
    {
        return Err(Error(
            "Backup timestamp is outside the .NET DateTimeOffset range.".into(),
        ));
    }
    let mut ids = HashSet::new();
    for change in &backup.changes {
        if !ids.insert(&change.id) {
            return Err(Error("Invalid or duplicate backup entry.".into()));
        }
        let item = policy(&change.id)?;
        if backup.version == 1 && !POLICIES[..LEGACY_POLICY_COUNT].contains(item) {
            return Err(Error(
                "Version 1 backups may contain only legacy policy IDs.".into(),
            ));
        }
        if change.desired != item.desired || (!change.before.exists && change.before.value != 0) {
            return Err(Error(
                "Backup entry does not match the policy catalog.".into(),
            ));
        }
    }
    Ok(())
}

pub struct PrivacyEngine<S> {
    pub store: S,
}

impl<S: PolicyStore> PrivacyEngine<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub fn audit(&self, policies: &[&PrivacyPolicy]) -> Vec<AuditFinding> {
        policies
            .iter()
            .map(|p| {
                let result = self.store.read(p);
                let state = match &result {
                    Ok(value) if value.exists && value.value == p.desired => AuditState::Configured,
                    Ok(_) => AuditState::DifferentOrNotConfigured,
                    Err(_) => AuditState::Unknown,
                };
                let (current, error) = match result {
                    Ok(value) => (Some(value), None),
                    Err(e) => (None, Some(e.to_string())),
                };
                AuditFinding {
                    id: p.id,
                    state,
                    current,
                    desired: p.desired,
                    impact: p.impact,
                    error,
                }
            })
            .collect()
    }

    pub fn plan(
        &self,
        policies: &[&PrivacyPolicy],
        machine: &str,
        created: &str,
    ) -> Result<PrivacyBackup, Error> {
        let mut changes = Vec::new();
        for p in policies {
            let before = self.store.read(p)?;
            if !before.exists || before.value != p.desired {
                changes.push(PolicyChange {
                    id: p.id.into(),
                    before,
                    desired: p.desired,
                });
            }
        }
        let version = if changes.iter().all(|change| {
            POLICIES[..LEGACY_POLICY_COUNT]
                .iter()
                .any(|policy| policy.id == change.id)
        }) {
            1
        } else {
            2
        };
        let backup = PrivacyBackup {
            version,
            machine: machine.into(),
            created: created.into(),
            changes,
        };
        validate(&backup, machine)?;
        Ok(backup)
    }

    fn ensure_unchanged(&self, changes: &[PolicyChange], restore: bool) -> Result<(), Error> {
        for change in changes {
            let current = self.store.read(policy(&change.id)?)?;
            if current != change.before
                && (!restore
                    || current
                        != (PolicyValue {
                            exists: true,
                            value: change.desired,
                        }))
            {
                return Err(Error(format!("Conflict for {}: current value changed outside this plan. No automatic overwrite; audit first.", change.id)));
            }
        }
        Ok(())
    }

    pub fn apply(
        &mut self,
        plan: &PrivacyBackup,
        machine: &str,
        persist_backup: impl FnOnce(&PrivacyBackup) -> Result<(), Error>,
    ) -> Result<(), Error> {
        validate(plan, machine)?;
        if plan.changes.is_empty() {
            return Ok(());
        }
        self.ensure_unchanged(&plan.changes, false)?;
        persist_backup(plan)?;
        for change in &plan.changes {
            let p = policy(&change.id)?;
            if self.store.read(p)? != change.before {
                return Err(Error(format!("{} changed during apply. Stop and audit; use the saved backup to recover earlier writes.", change.id)));
            }
            let desired = PolicyValue {
                exists: true,
                value: change.desired,
            };
            self.store.write(p, &desired)?;
            if self.store.read(p)? != desired {
                return Err(Error(format!(
                    "Read-back failed for {}. Use the saved backup to recover.",
                    change.id
                )));
            }
        }
        Ok(())
    }

    pub fn restore(
        &mut self,
        backup: &PrivacyBackup,
        machine: &str,
        dry_run: bool,
    ) -> Result<(), Error> {
        validate(backup, machine)?;
        self.ensure_unchanged(&backup.changes, true)?;
        if dry_run {
            return Ok(());
        }
        for change in backup.changes.iter().rev() {
            let p = policy(&change.id)?;
            let current = self.store.read(p)?;
            if current == change.before {
                continue;
            }
            if current
                != (PolicyValue {
                    exists: true,
                    value: change.desired,
                })
            {
                return Err(Error(format!(
                    "{} changed during restore. Stop and audit.",
                    change.id
                )));
            }
            self.store.write(p, &change.before)?;
            if self.store.read(p)? != change.before {
                return Err(Error(format!(
                    "Read-back failed restoring {}; retain the backup.",
                    change.id
                )));
            }
        }
        Ok(())
    }
}
