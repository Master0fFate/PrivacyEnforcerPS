//! Presentation logic only. A matching registry value is not proof of effective policy.
use privacy_core::{AuditFinding, AuditState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    All,
    Windows,
    Apps,
    Selected,
}

impl Filter {
    pub(super) fn matches(self, id: &str, selected: bool) -> bool {
        match self {
            Self::All => true,
            Self::Windows => !id.starts_with("app-"),
            Self::Apps => id.starts_with("app-"),
            Self::Selected => selected,
        }
    }
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Summary {
    pub(super) matching: usize,
    pub(super) different: usize,
    pub(super) unknown: usize,
}

impl Summary {
    pub(super) fn from_states(states: impl Iterator<Item = AuditState>) -> Self {
        let mut result = Self::default();
        for state in states {
            match state {
                AuditState::Configured => result.matching += 1,
                AuditState::DifferentOrNotConfigured => result.different += 1,
                AuditState::Unknown => result.unknown += 1,
            }
        }
        result
    }

    pub(super) fn describe(&self) -> String {
        if self.matching + self.different + self.unknown == 0 {
            return "No registry readings".into();
        }
        format!(
            "{} matching    /    {} different or absent    /    {} unreadable",
            self.matching, self.different, self.unknown
        )
    }
}

pub(super) fn value(finding: &AuditFinding) -> String {
    match &finding.current {
        Some(value) if value.exists => value.value.to_string(),
        Some(_) => "absent".into(),
        None => "unknown".into(),
    }
}

pub(super) fn reading(finding: Option<&AuditFinding>, desired: i32) -> String {
    match finding {
        Some(f) => match f.state {
            AuditState::Configured => format!("Matches target  ·  {}", value(f)),
            AuditState::DifferentOrNotConfigured => {
                format!("Current  {}    /    Target  {desired}", value(f))
            }
            AuditState::Unknown => format!(
                "Unreadable  ·  {}",
                f.error.as_deref().unwrap_or("read failed")
            ),
        },
        None => format!("Not audited    /    Target  {desired}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use privacy_core::{PolicyValue, POLICIES};

    #[test]
    fn selected_crosses_both_groups() {
        for p in POLICIES {
            assert_ne!(
                Filter::Windows.matches(p.id, true),
                Filter::Apps.matches(p.id, true)
            );
            assert!(Filter::Selected.matches(p.id, true));
            assert!(!Filter::Selected.matches(p.id, false));
        }
    }

    #[test]
    fn absence_is_not_zero() {
        let mut f = AuditFinding {
            id: "x",
            current: Some(PolicyValue {
                exists: false,
                value: 0,
            }),
            desired: 0,
            state: AuditState::DifferentOrNotConfigured,
            impact: "",
            error: None,
        };
        assert!(reading(Some(&f), 0).contains("absent"));
        f.current.as_mut().unwrap().exists = true;
        f.state = AuditState::Configured;
        assert!(reading(Some(&f), 0).contains("Matches target"));
        assert!(reading(None, 0).contains("Not audited"));
    }

    #[test]
    fn unreadable_values_count_separately() {
        let counts = Summary::from_states(
            [
                AuditState::Unknown,
                AuditState::Configured,
                AuditState::DifferentOrNotConfigured,
                AuditState::Unknown,
            ]
            .into_iter(),
        );
        assert_eq!(
            counts,
            Summary {
                matching: 1,
                different: 1,
                unknown: 2
            }
        );
        assert_eq!(Summary::default().describe(), "No registry readings");
    }
}
