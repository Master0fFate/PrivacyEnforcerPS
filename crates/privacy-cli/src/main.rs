use privacy_core::{policy, select, AuditState, Error, PrivacyEngine, PrivacyPolicy, POLICIES};
use privacy_windows::{
    is_administrator, load_backup, machine_name, save_backup, supported_edition,
    WindowsPolicyStore, WindowsPolicyWriter,
};
use serde_json::json;
use std::collections::HashSet;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

struct Options {
    command: String,
    ids: Vec<String>,
    backup: Option<PathBuf>,
    apply: bool,
    json: bool,
}

fn error(message: impl ToString) -> Error {
    Error(message.to_string())
}

fn options() -> Result<Options, Error> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "audit".into());
    if !matches!(
        command.as_str(),
        "audit" | "list" | "enforce" | "restore" | "help"
    ) {
        return Err(error("Unknown command. Run help."));
    }
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    let mut backup = None;
    let mut apply = false;
    let mut json = false;
    while let Some(key) = args.next() {
        if !matches!(key.as_str(), "--select" | "--backup" | "--apply" | "--json")
            || !seen.insert(key.clone())
        {
            return Err(error(format!("Unknown or repeated option: {key}")));
        }
        match key.as_str() {
            "--select" | "--backup" => {
                let value = args
                    .next()
                    .filter(|v| !v.starts_with("--") && !v.trim().is_empty())
                    .ok_or_else(|| error(format!("Missing value for {key}")))?;
                if key == "--select" {
                    ids = value.split(',').map(|id| id.trim().to_string()).collect();
                } else {
                    backup = Some(PathBuf::from(value));
                }
            }
            "--apply" => apply = true,
            "--json" => json = true,
            _ => unreachable!(),
        }
    }
    if matches!(command.as_str(), "audit" | "list" | "help") && (apply || backup.is_some()) {
        return Err(error(
            "Read-only commands do not accept --apply or --backup.",
        ));
    }
    if command == "restore" && !ids.is_empty() {
        return Err(error("Restore uses the backup's policy selection."));
    }
    if matches!(command.as_str(), "enforce" | "restore") && json {
        return Err(error("--json is only supported for read-only output."));
    }
    if command == "enforce" || !ids.is_empty() {
        select(ids.iter().map(String::as_str))?;
    }
    if (command == "restore" || command == "enforce" && apply) && backup.is_none() {
        return Err(error("This operation requires --backup PATH."));
    }
    Ok(Options {
        command,
        ids,
        backup,
        apply,
        json,
    })
}

fn print_policies(policies: &[&PrivacyPolicy], json_output: bool) -> Result<(), Error> {
    if json_output {
        let entries: Vec<_> = policies.iter().map(|p| json!({"Id": p.id, "Key": p.key, "Name": p.name, "Desired": p.desired, "Impact": p.impact, "Source": p.source})).collect();
        println!("{}", serde_json::to_string_pretty(&entries).map_err(error)?);
    } else {
        for p in policies {
            println!(
                "{}: HKLM\\{}\\{} = {}\n  Impact: {}\n  Source: {}",
                p.id, p.key, p.name, p.desired, p.impact, p.source
            );
        }
    }
    Ok(())
}

fn run() -> Result<i32, Error> {
    let options = options()?;
    if options.command == "help" {
        println!("PrivacyEnforcerPro: audit-first Windows privacy policies\n  list [--json]\n  audit [--select ID,ID] [--json] (default)\n  enforce --select ID,ID [--apply --backup NEW_FILE.json]\n  restore --backup FILE.json [--apply]\nWithout --apply, enforce and restore only preview. Apply requires administrator privileges and a typed confirmation.\nUse a private local backup path. Review each policy's impact with list. No blanket/all profile.");
        return Ok(0);
    }
    let policies: Vec<&PrivacyPolicy> = if options.ids.is_empty() {
        POLICIES.iter().collect()
    } else {
        select(options.ids.iter().map(String::as_str))?
    };
    if options.command == "list" {
        print_policies(&policies, options.json)?;
        return Ok(0);
    }
    let edition = supported_edition()?;
    let mut engine = PrivacyEngine::new(WindowsPolicyStore::new()?);
    if options.command == "audit" {
        let findings = engine.audit(&policies);
        if options.json {
            let entries: Vec<_> = findings.iter().map(|f| json!({"Id": f.id, "State": format!("{:?}", f.state), "Current": f.current, "Desired": f.desired, "Impact": f.impact, "Error": f.error})).collect();
            println!("{}", serde_json::to_string_pretty(&entries).map_err(error)?);
        } else {
            println!("Read-only policy registry audit: {edition}. Configured is not proof of effective enforcement. MDM/GPO, per-app overrides and desktop apps need separate review.");
            for f in &findings {
                let current = f
                    .current
                    .as_ref()
                    .filter(|v| v.exists)
                    .map(|v| v.value.to_string())
                    .unwrap_or_else(|| "not configured/unknown".into());
                println!(
                    "{}: {:?}; current={}, desired={}\n  {}{}",
                    f.id,
                    f.state,
                    current,
                    f.desired,
                    f.impact,
                    f.error
                        .as_ref()
                        .map(|e| format!("\n  Error: {e}"))
                        .unwrap_or_default()
                );
            }
        }
        return Ok(if findings.iter().any(|f| f.state == AuditState::Unknown) {
            2
        } else {
            0
        });
    }
    let machine = machine_name()?;
    let backup = if options.command == "restore" {
        load_backup(options.backup.as_ref().unwrap())?
    } else {
        let created = OffsetDateTime::now_utc().format(&Rfc3339).map_err(error)?;
        engine.plan(&policies, &machine, &created)?
    };
    privacy_core::validate(&backup, &machine)?;
    println!(
        "{}: {}; {} selected changes",
        if options.apply {
            "Requested operation"
        } else {
            "DRY RUN"
        },
        options.command,
        backup.changes.len()
    );
    for change in &backup.changes {
        let before = if change.before.exists {
            change.before.value.to_string()
        } else {
            "absent".into()
        };
        println!(
            "{}: before={}, enforced={}\n  {}",
            change.id,
            before,
            change.desired,
            policy(&change.id)?.impact
        );
    }
    if options.command == "restore" {
        engine.restore(&backup, &machine, true)?;
    }
    if !options.apply || backup.changes.is_empty() {
        return Ok(0);
    }
    if !is_administrator()? {
        return Err(error(
            "Apply/restore requires an elevated terminal. Audit and dry-run do not.",
        ));
    }
    if !io::stdin().is_terminal() {
        return Err(error("Interactive confirmation required. Re-run in a terminal; redirected input cannot approve changes."));
    }
    println!("These are machine-wide policies. On organization-managed devices, consult your administrator first. No guarantee of anonymity or zero telemetry. Restart affected apps; some policies may need sign-out/restart.");
    let confirmation = options.command.to_ascii_uppercase();
    print!("Type {confirmation} to confirm only these policies: ");
    io::stdout().flush().map_err(error)?;
    let mut input = String::new();
    io::stdin().read_line(&mut input).map_err(error)?;
    if input.trim_end_matches(['\r', '\n']) != confirmation {
        println!("Cancelled. No policy writes.");
        return Ok(0);
    }
    let mut writer = PrivacyEngine::new(WindowsPolicyWriter::new_explicit()?);
    if options.command == "enforce" {
        let path = options.backup.as_ref().unwrap();
        println!(
            "Recovery file: {}. Keep it private and retain it if anything fails.",
            path.display()
        );
        writer.apply(&backup, &machine, |b| save_backup(path, b))?;
    } else {
        writer.restore(&backup, &machine, false)?;
    }
    println!("Registry values verified. Audit effective behavior separately; no services, security controls, tasks or network settings were changed.");
    Ok(0)
}

fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Stopped: {e}\nIf an apply/restore began, retain its backup and audit before retrying. Earlier writes may have completed.");
            1
        }
    };
    std::process::exit(code);
}
