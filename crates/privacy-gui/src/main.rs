#![windows_subsystem = "windows"]

#[cfg(windows)]
mod window_frame;

use gpui::{
    actions, div, point, prelude::*, px, rgb, size, svg, App, Bounds, Context, FocusHandle,
    KeyBinding, PathPromptOptions, QuitMode, Role, ScrollHandle, Toggled, Window, WindowBounds,
    WindowControlArea, WindowOptions,
};
use privacy_core::{
    AuditFinding, AuditState, Error, PrivacyBackup, PrivacyEngine, PrivacyPolicy, POLICIES,
};
use privacy_windows::{
    is_administrator, load_backup, machine_name, save_backup, WindowsPolicyStore,
    WindowsPolicyWriter,
};
use std::borrow::Cow;
use std::path::PathBuf;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[derive(Clone)]
enum Pending {
    Apply(PrivacyBackup),
    Restore(PrivacyBackup, PathBuf),
}

fn require_admin() -> Result<(), Error> {
    if is_administrator()? {
        Ok(())
    } else {
        Err(Error("Restart the app as administrator to apply or restore. No elevation is requested automatically.".into()))
    }
}

actions!(privacy, [Next, Previous, Activate]);

mod review;
use review::{reading, value, Filter as PolicyFilter, Summary};

struct PrivacyApp {
    selected: Vec<bool>,
    findings: Vec<AuditFinding>,
    preview: Option<Vec<AuditFinding>>,
    message: String,
    pending: Option<Pending>,
    busy: bool,
    filter: PolicyFilter,
    blur: bool,
    policy_scroll: ScrollHandle,
    review_scroll: ScrollHandle,
    focus: Vec<FocusHandle>,
}

impl PrivacyApp {
    fn new(cx: &mut Context<Self>, blur: bool) -> Self {
        let focus = (0..POLICIES.len() + 11)
            .map(|i| {
                let order = if i >= POLICIES.len() + 7 {
                    i - POLICIES.len() - 7
                } else if i == 0 {
                    4
                } else if i == 1 {
                    POLICIES.len() + 5
                } else if i < POLICIES.len() + 2 {
                    i + 3
                } else {
                    i + 4
                };
                cx.focus_handle().tab_stop(true).tab_index(order as isize)
            })
            .collect();
        let mut app = Self {
            selected: vec![false; POLICIES.len()],
            findings: Vec::new(),
            preview: None,
            message: String::new(),
            pending: None,
            busy: false,
            filter: PolicyFilter::All,
            blur,
            policy_scroll: ScrollHandle::new(),
            review_scroll: ScrollHandle::new(),
            focus,
        };
        app.audit(cx);
        app
    }

    fn read(policies: &[&PrivacyPolicy]) -> Result<Vec<AuditFinding>, String> {
        let store = WindowsPolicyStore::new().map_err(|error| error.to_string())?;
        Ok(PrivacyEngine::new(store).audit(policies))
    }

    fn ensure_preview_current(preview: &[AuditFinding]) -> Result<(), Error> {
        let store = WindowsPolicyStore::new()?;
        for finding in preview {
            let policy = privacy_core::policy(finding.id)?;
            if Some(store.read(policy)?) != finding.current {
                return Err(Error(format!(
                    "{} changed since preview. Preview again.",
                    finding.id
                )));
            }
        }
        Ok(())
    }

    fn audit(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.preview = None;
        self.pending = None;
        self.findings.clear();
        self.message = "Reading Windows policy values…".into();
        let task = cx.background_spawn(async { Self::read(&POLICIES.iter().collect::<Vec<_>>()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(findings) => {
                        this.findings = findings;
                        this.message.clear();
                    }
                    Err(error) => {
                        this.message = format!("Audit unavailable: {error} No changes made.")
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle(&mut self, index: usize) {
        if self.busy {
            return;
        }
        if self.pending.take().is_some() || self.preview.is_some() {
            self.message = "Selection changed. Preview again before applying.".into();
        }
        self.selected[index] = !self.selected[index];
        self.preview = None;
    }

    fn preview(&mut self) {
        if self.busy {
            return;
        }
        self.review_scroll.set_offset(point(px(0.), px(0.)));
        self.pending = None;
        let policies: Vec<_> = POLICIES
            .iter()
            .zip(&self.selected)
            .filter_map(|(policy, selected)| selected.then_some(policy))
            .collect();
        if policies.is_empty() {
            self.message = "Select at least one policy to preview.".into();
            self.preview = None;
            return;
        }
        match Self::read(&policies) {
            Ok(findings)
                if findings
                    .iter()
                    .any(|finding| finding.state == AuditState::Unknown) =>
            {
                let errors = findings
                    .iter()
                    .filter_map(|finding| finding.error.as_deref())
                    .collect::<Vec<_>>()
                    .join("; ");
                self.preview = None;
                self.message = format!("Preview unavailable: {errors} No changes made.");
            }
            Ok(findings) => {
                let plan = (|| -> Result<PrivacyBackup, Error> {
                    let machine = machine_name()?;
                    let engine = PrivacyEngine::new(WindowsPolicyStore::new()?);
                    let created = OffsetDateTime::now_utc()
                        .format(&Rfc3339)
                        .map_err(|error| Error(error.to_string()))?;
                    engine.plan(&policies, &machine, &created)
                })();
                match plan {
                    Ok(plan) => {
                        let consistent = findings.iter().all(|finding| {
                            let change = plan.changes.iter().find(|change| change.id == finding.id);
                            match change {
                                Some(change) => finding.current.as_ref() == Some(&change.before),
                                None => finding.state == AuditState::Configured,
                            }
                        });
                        if consistent {
                            self.message = "Preview only. No changes yet.".into();
                            if plan.changes.is_empty() {
                                self.message =
                                    "All selected values already match. No changes needed.".into();
                            } else {
                                self.pending = Some(Pending::Apply(plan));
                            }
                            self.preview = Some(findings);
                        } else {
                            self.preview = None;
                            self.message =
                                "Values changed during preview. Preview again; no changes made."
                                    .into();
                        }
                    }
                    Err(error) => {
                        self.preview = None;
                        self.message = format!("Preview unavailable: {error} No changes made.");
                    }
                }
            }
            Err(error) => {
                self.preview = None;
                self.message = format!("Preview unavailable: {error} No changes made.");
            }
        }
    }

    fn choose_restore(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.pending = None;
        self.preview = None;
        self.busy = true;
        self.review_scroll.set_offset(point(px(0.), px(0.)));
        self.message = "Choose a backup to preview.".into();
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a recovery file".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok(Some(paths))) if paths.len() == 1 => {
                        let path = paths.into_iter().next().unwrap();
                        let result = (|| -> Result<(PrivacyBackup, Vec<AuditFinding>), Error> {
                            let backup = load_backup(&path)?;
                            let machine = machine_name()?;
                            privacy_core::validate(&backup, &machine)?;
                            let mut engine = PrivacyEngine::new(WindowsPolicyStore::new()?);
                            engine.restore(&backup, &machine, true)?;
                            let policies = backup.changes.iter().map(|change| privacy_core::policy(&change.id)).collect::<Result<Vec<_>, _>>()?;
                            let findings = engine.audit(&policies);
                            if findings.iter().zip(&backup.changes).any(|(finding, change)| match &finding.current {
                                Some(current) => current != &change.before && !(current.exists && current.value == change.desired),
                                None => true,
                            }) {
                                return Err(Error("A recovery value changed or could not be read. Preview again.".into()));
                            }
                            Ok((backup, findings))
                        })();
                        match result {
                            Ok((backup, findings)) => {
                                this.message = "Review the restore plan and confirm. No changes have been made.".into();
                                this.preview = Some(findings);
                                this.pending = Some(Pending::Restore(backup, path));
                            }
                            Err(error) => this.message = format!("Restore preview unavailable: {error} No changes made."),
                        }
                    }
                    Ok(Ok(None)) => this.message = "Restore cancelled. No changes made.".into(),
                    Ok(Ok(Some(_))) => this.message = "Choose exactly one recovery file. No changes made.".into(),
                    Ok(Err(error)) => this.message = format!("File dialog failed: {error} No changes made."),
                    Err(error) => this.message = format!("File dialog failed: {error} No changes made."),
                }
                cx.notify();
            }).ok();
        }).detach();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(pending) = self.pending.take() else {
            return;
        };
        let preview = self.preview.take().unwrap_or_default();
        if let Err(error) = require_admin() {
            self.message = format!("{error} No changes made.");
            return;
        }
        match pending {
            Pending::Apply(plan) => {
                if let Err(error) = Self::ensure_preview_current(&preview) {
                    self.preview = None;
                    self.message = format!("{error} No changes made.");
                    return;
                }
                if plan.changes.is_empty() {
                    self.message = "Nothing to apply. No changes made.".into();
                    return;
                }
                self.busy = true;
                self.message = "Choose a new backup file in an existing private local directory. The app does not change its permissions.".into();
                let directory = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                let receiver = cx.prompt_for_new_path(&directory, Some("privacy-backup.json"));
                cx.spawn(async move |this, cx| {
                    let result = receiver.await;
                    this.update(cx, |this, cx| {
                        this.busy = false;
                        match result {
                            Ok(Ok(Some(path))) => {
                                let result = (|| -> Result<(), Error> {
                                    require_admin()?;
                                    let machine = machine_name()?;
                                    privacy_core::validate(&plan, &machine)?;
                                    Self::ensure_preview_current(&preview)?;
                                    let mut engine = PrivacyEngine::new(WindowsPolicyWriter::new_explicit()?);
                                    engine.apply(&plan, &machine, |backup| save_backup(&path, backup))
                                })();
                                this.preview = None;
                                if let Ok(findings) = Self::read(&POLICIES.iter().collect::<Vec<_>>()) {
                                    this.findings = findings;
                                } else {
                                    this.findings.clear();
                                }
                                this.message = match result {
                                    Ok(()) if preview.iter().all(|expected| this.findings.iter().any(|finding| finding.id == expected.id && finding.state == AuditState::Configured)) => format!("Applied and verified. Keep the recovery file private: {}. Audit effective behavior separately.", path.display()),
                                    Ok(()) => format!("Apply completed, but a selected policy is no longer configured or could not be read. Audit before retrying. Keep the recovery file private: {}.", path.display()),
                                    Err(error) => format!("Apply stopped: {error} Earlier writes may have completed. Retain any recovery file at {} and audit before retrying.", path.display()),
                                };
                            }
                            Ok(Ok(None)) => this.message = "Apply cancelled. No changes made.".into(),
                            Ok(Err(error)) => this.message = format!("File dialog failed: {error} No changes made."),
                            Err(error) => this.message = format!("File dialog failed: {error} No changes made."),
                        }
                        cx.notify();
                    }).ok();
                }).detach();
            }
            Pending::Restore(backup, path) => {
                let result = (|| -> Result<(), Error> {
                    require_admin()?;
                    let machine = machine_name()?;
                    privacy_core::validate(&backup, &machine)?;
                    Self::ensure_preview_current(&preview)?;
                    PrivacyEngine::new(WindowsPolicyWriter::new_explicit()?)
                        .restore(&backup, &machine, false)
                })();
                if let Ok(findings) = Self::read(&POLICIES.iter().collect::<Vec<_>>()) {
                    self.findings = findings;
                } else {
                    self.findings.clear();
                }
                self.message = match result {
                    Ok(()) => "Restore complete and registry values verified. Audit effective behavior separately.".into(),
                    Err(error) => format!("Restore stopped: {error} Earlier writes may have completed. Retain {} and audit before retrying.", path.display()),
                };
            }
        }
    }
}

fn title(id: &str) -> String {
    match id {
        "advertising-id" => "Advertising ID".into(),
        "required-diagnostics" => "Required diagnostic data".into(),
        _ => {
            let name = id
                .strip_prefix("app-")
                .map(|rest| format!("App {rest}"))
                .unwrap_or_else(|| id.to_owned());
            let name = name.replace('-', " ");
            let mut chars = name.chars();
            chars
                .next()
                .map(|first| format!("{}{}", first.to_uppercase(), chars.as_str()))
                .unwrap_or_default()
        }
    }
}

impl Render for PrivacyApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.selected.iter().filter(|selected| **selected).count();
        let summary = Summary::from_states(self.findings.iter().map(|f| f.state));
        let mut audit_strip = div().w_full().flex().gap(px(2.)).h(px(6.)).flex_shrink_0();
        for finding in &self.findings {
            let color = match finding.state {
                AuditState::Configured => 0x8ddbbf,
                AuditState::DifferentOrNotConfigured => 0x607172,
                AuditState::Unknown => 0xf3b786,
            };
            audit_strip = audit_strip.child(div().flex_1().h_full().rounded_sm().bg(rgb(color)));
        }
        let mut navigation = div().flex().items_center().gap_1();
        for (index, (filter, label)) in [
            (PolicyFilter::All, "All policies"),
            (PolicyFilter::Windows, "Windows"),
            (PolicyFilter::Apps, "App access"),
            (PolicyFilter::Selected, "Selected"),
        ]
        .into_iter()
        .enumerate()
        {
            navigation = navigation.child(
                div()
                    .id(("filter", index))
                    .role(Role::Tab)
                    .aria_selected(self.filter == filter)
                    .track_focus(&self.focus[POLICIES.len() + 7 + index])
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .bg(if self.filter == filter {
                        rgb(0x22483f)
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .text_color(if self.filter == filter {
                        rgb(0x9fe5ce)
                    } else {
                        rgb(0xc1cdca)
                    })
                    .hover(|style| style.bg(rgb(0x2a3b38)))
                    .focus_visible(|style| style.bg(rgb(0x50585e)))
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter = filter;
                        this.policy_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
                    .on_action(cx.listener(move |this, _: &Activate, _, cx| {
                        this.filter = filter;
                        this.policy_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        let mut list = div().flex().flex_col().gap_1();
        for (index, policy) in POLICIES.iter().enumerate() {
            let selected = self.selected[index];
            if !self.filter.matches(policy.id, selected) {
                continue;
            }
            // A full audit returns results in catalog order. Don't show a different policy's value.
            let finding = self.findings.get(index).filter(|f| f.id == policy.id);
            let status = reading(finding, policy.desired);
            let ink = match finding.map(|f| f.state) {
                Some(AuditState::Configured) => 0x8ddbbf,
                Some(AuditState::Unknown) => 0xf3b786,
                _ => 0xb6c4c0,
            };
            list = list.child(
                div()
                    .id(("policy", index))
                    .role(Role::Button)
                    .aria_label(format!(
                        "{}: {status}, {}. {}",
                        title(policy.id),
                        if selected { "selected" } else { "not selected" },
                        policy.impact
                    ))
                    .aria_toggled(if selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .track_focus(&self.focus[index + 2])
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|style| style.border_color(rgb(0x8fa8c0)))
                    .rounded_lg()
                    .bg(rgb(if selected { 0x1d3731 } else { 0x1c2223 }))
                    .px_3()
                    .py_3()
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(if selected { 0x25443d } else { 0x262f30 })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle(index);
                        cx.notify();
                    }))
                    .on_action(cx.listener(move |this, _: &Activate, _, cx| {
                        this.toggle(index);
                        cx.notify();
                    }))
                    .flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .w(px(72.))
                            .flex_shrink_0()
                            .py_2()
                            .rounded_md()
                            .text_sm()
                            .text_center()
                            .bg(if selected {
                                rgb(0x91e5c4)
                            } else {
                                rgb(0x303a3b)
                            })
                            .text_color(if selected {
                                rgb(0x161819)
                            } else {
                                rgb(0xededed)
                            })
                            .child(if selected { "Selected" } else { "Select" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .whitespace_normal()
                                    .text_color(rgb(0xf0f0f0))
                                    .child(title(policy.id)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_sm()
                                    .text_color(rgb(0xc0c2c3))
                                    .child(policy.impact),
                            )
                            .child(div().text_sm().text_color(rgb(ink)).child(status)),
                    ),
            );
        }
        if self.filter == PolicyFilter::Selected && count == 0 {
            list = list.child(div().p_4().text_color(rgb(0xb6c4c0)).child(
                "No selection yet. Choose a policy in All policies, Windows or App access.",
            ));
        }
        let mut detail = div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .flex()
            .flex_col()
            .gap_3();
        if let Some(Pending::Restore(backup, path)) = &self.pending {
            detail = detail
                .child(
                    div()
                        .text_lg()
                        .child(format!("{} restore entries", backup.changes.len())),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xa7a7a7))
                        .child(format!("Recovery file: {}", path.display())),
                );
            for change in backup.changes.iter().rev() {
                let before = if change.before.exists {
                    change.before.value.to_string()
                } else {
                    "absent".into()
                };
                let current = self
                    .preview
                    .as_ref()
                    .and_then(|findings| findings.iter().find(|finding| finding.id == change.id));
                let current_value = current.map(value).unwrap_or_else(|| "unknown".into());
                let skipped =
                    current.and_then(|finding| finding.current.as_ref()) == Some(&change.before);
                detail = detail
                    .child(div().text_color(rgb(0xe5e5e5)).child(title(&change.id)))
                    .child(div().text_sm().text_color(rgb(0xa7a7a7)).child(format!(
                        "Current: {} → Restore: {}{}",
                        current_value,
                        before,
                        if skipped { " (already restored)" } else { "" }
                    )));
            }
            detail = detail.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xa7a7a7))
                    .child("Machine-wide. Conflicts stop restore. Admin required."),
            );
        } else if let Some(findings) = &self.preview {
            let changes = findings
                .iter()
                .filter(|finding| finding.state != AuditState::Configured)
                .count();
            detail = detail.child(div().text_lg().child(format!("{changes} proposed changes")));
            for finding in findings {
                detail = detail.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_color(rgb(0xe5e5e5)).child(title(finding.id)))
                        .child(div().text_sm().text_color(rgb(0xa7a7a7)).child(format!(
                            "Current: {}  →  Desired: {}{}",
                            value(finding),
                            finding.desired,
                            if finding.state == AuditState::Configured {
                                " (already configured)"
                            } else {
                                ""
                            }
                        ))),
                );
            }
            detail = detail.child(div().text_sm().text_color(rgb(0xa7a7a7)).child("Machine-wide. Management policies and app exceptions can override these values."))
                .child(div().text_sm().text_color(rgb(0xa7a7a7)).child("Admin and a new backup in a private local folder required. Permissions aren't changed."));
        } else {
            detail = detail.child(div().text_lg().child(format!("{count} selected")))
                .child(div().text_sm().text_color(rgb(0xb6c4c0)).child(if count == 0 {
                    "Select policies to compare the values Windows stores with the proposed settings."
                } else {
                    "Preview reads the selected values again. Nothing is written during preview."
                }));
            for (p, selected) in POLICIES.iter().zip(&self.selected) {
                if *selected {
                    detail = detail.child(
                        div()
                            .text_sm()
                            .border_b_1()
                            .border_color(rgb(0x34413f))
                            .pb_2()
                            .child(title(p.id)),
                    );
                }
            }
            detail = detail.child(div().text_sm().text_color(rgb(0xb6c4c0)).child(
                "Changes require administrator access and a new backup. Only restore files you trust."
            ));
        }
        div()
            .size_full()
            .bg(if self.blur {
                gpui::rgba(0x111617f5)
            } else {
                gpui::rgba(0x111617ff)
            })
            .text_color(rgb(0xf0f0f0))
            .font_family("Montserrat")
            .whitespace_normal()
            .key_context("Privacy")
            .on_action(cx.listener(|_, _: &Next, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &Previous, window, cx| window.focus_prev(cx)))
            .flex()
            .flex_col()
            .px_6()
            .py_2()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .id("title-drag")
                            .window_control_area(WindowControlArea::Drag)
                            .flex_shrink_0()
                            .mr_4()
                            .py_2()
                            .text_sm()
                            .text_color(rgb(0xbfc2c3))
                            .child("Privacy Enforcer"),
                    )
                    .child(navigation)
                    .child(
                        div()
                            .id("title-drag-space")
                            .window_control_area(WindowControlArea::Drag)
                            .flex_1()
                            .h(px(44.)),
                    )
                    .child(
                        div()
                            .id("window-minimize")
                            .role(Role::Button)
                            .aria_label("Minimize")
                            .track_focus(&self.focus[POLICIES.len() + 4])
                            .window_control_area(WindowControlArea::Min)
                            .w(px(44.))
                            .h(px(44.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_lg()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x3a3d3f)))
                            .focus_visible(|style| style.bg(rgb(0x50585e)))
                            .bg(gpui::rgba(0x77777730))
                            .child(
                                svg()
                                    .data(include_bytes!("../assets/minimize.svg"))
                                    .size(px(16.))
                                    .text_color(rgb(0x9caeb9)),
                            )
                            .on_action(
                                cx.listener(|_, _: &Activate, window, _| window.minimize_window()),
                            ),
                    )
                    .child(
                        div()
                            .id("window-maximize")
                            .role(Role::Button)
                            .aria_label("Maximize or restore")
                            .track_focus(&self.focus[POLICIES.len() + 5])
                            .window_control_area(WindowControlArea::Max)
                            .w(px(44.))
                            .h(px(44.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_lg()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x3a3d3f)))
                            .focus_visible(|style| style.bg(rgb(0x50585e)))
                            .bg(gpui::rgba(0x77777730))
                            .child(
                                svg()
                                    .data(include_bytes!("../assets/maximize.svg"))
                                    .size(px(16.))
                                    .text_color(rgb(0x9caeb9)),
                            )
                            .on_action(
                                cx.listener(|_, _: &Activate, window, _| window.zoom_window()),
                            ),
                    )
                    .child(
                        div()
                            .id("window-close")
                            .role(Role::Button)
                            .aria_label("Close")
                            .track_focus(&self.focus[POLICIES.len() + 6])
                            .window_control_area(WindowControlArea::Close)
                            .w(px(44.))
                            .h(px(44.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_lg()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x754343)))
                            .focus_visible(|style| style.bg(rgb(0x50585e)))
                            .bg(gpui::rgba(0x77777730))
                            .child(
                                svg()
                                    .data(include_bytes!("../assets/close.svg"))
                                    .size(px(16.))
                                    .text_color(rgb(0x9caeb9)),
                            )
                            .on_action(
                                cx.listener(|_, _: &Activate, window, _| window.remove_window()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap_4()
                    .child(div().text_2xl().child("Policy audit"))
                    .child(
                        div()
                            .id("audit")
                            .role(Role::Button)
                            .track_focus(&self.focus[0])
                            .border_2()
                            .border_color(gpui::transparent_black())
                            .focus_visible(|style| style.border_color(rgb(0x8fa8c0)))
                            .rounded_lg()
                            .px_3()
                            .py_2()
                            .hover(|style| style.bg(rgb(0x292929)))
                            .cursor_pointer()
                            .child(if self.busy {
                                "Working…"
                            } else {
                                "Refresh audit"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.audit(cx);
                                cx.notify();
                            }))
                            .on_action(cx.listener(|this, _: &Activate, _, cx| {
                                this.audit(cx);
                                cx.notify();
                            })),
                    ),
            )
            .when(!self.message.is_empty(), |root| {
                root.child(
                    div()
                        .id("audit-status")
                        .max_h(px(68.))
                        .overflow_y_scroll()
                        .text_sm()
                        .text_color(rgb(0xbdbdbd))
                        .child(self.message.clone()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0xb0b3b4))
                                    .child(summary.describe()),
                            )
                            .when(!self.findings.is_empty(), |col| col.child(audit_strip))
                            .child(
                                div()
                                    .id("policy-scroll")
                                    .track_scroll(&self.policy_scroll)
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .child(list),
                            ),
                    )
                    .child(
                        div()
                            .w(px(304.))
                            .bg(rgb(0x1c2424))
                            .rounded_lg()
                            .p_4()
                            .min_w(px(260.))
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(div().text_sm().text_color(rgb(0x91e5c4)).child(
                                match &self.pending {
                                    Some(Pending::Restore(_, _)) => "Recovery preview",
                                    Some(Pending::Apply(_)) => "Change preview",
                                    None if self.preview.is_some() => "Change preview",
                                    None => "Selection review",
                                },
                            ))
                            .child(
                                div()
                                    .id("preview-scroll")
                                    .track_scroll(&self.review_scroll)
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .child(detail),
                            )
                            .child(
                                div()
                                    .id("preview")
                                    .role(Role::Button)
                                    .track_focus(&self.focus[1])
                                    .border_2()
                                    .border_color(gpui::transparent_black())
                                    .focus_visible(|style| style.border_color(rgb(0x6887a8)))
                                    .rounded_lg()
                                    .px_4()
                                    .py_3()
                                    .bg(rgb(if count > 0 { 0x91e5c4 } else { 0x303a3b }))
                                    .text_color(rgb(if count > 0 { 0x11251e } else { 0xc5d2cd }))
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style.bg(rgb(if count > 0 { 0xabf0d7 } else { 0x404f50 }))
                                    })
                                    .child(if self.preview.is_some() {
                                        "Update preview"
                                    } else {
                                        "Preview selection"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.preview();
                                        cx.notify();
                                    }))
                                    .on_action(cx.listener(|this, _: &Activate, _, cx| {
                                        this.preview();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("restore")
                                    .role(Role::Button)
                                    .track_focus(&self.focus[POLICIES.len() + 2])
                                    .border_2()
                                    .border_color(gpui::transparent_black())
                                    .focus_visible(|style| style.border_color(rgb(0x6887a8)))
                                    .rounded_lg()
                                    .px_4()
                                    .py_2()
                                    .bg(gpui::rgba(0x3a3c3eaa))
                                    .cursor_pointer()
                                    .hover(|style| style.bg(gpui::rgba(0x515456cc)))
                                    .child("Open recovery file")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.choose_restore(cx);
                                        cx.notify();
                                    }))
                                    .on_action(cx.listener(|this, _: &Activate, _, cx| {
                                        this.choose_restore(cx);
                                        cx.notify();
                                    })),
                            )
                            .when(self.pending.is_some(), |element| {
                                element.child(
                                    div()
                                        .id("confirm")
                                        .role(Role::Button)
                                        .track_focus(&self.focus[POLICIES.len() + 3])
                                        .border_2()
                                        .border_color(gpui::transparent_black())
                                        .focus_visible(|style| style.border_color(rgb(0x6887a8)))
                                        .rounded_lg()
                                        .px_4()
                                        .py_2()
                                        .bg(rgb(0xf6c48f))
                                        .text_color(rgb(0x291e11))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(rgb(0xffdbac)))
                                        .child(match &self.pending {
                                            Some(Pending::Restore(_, _)) => "Confirm restore",
                                            _ => "Confirm apply",
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm(cx);
                                            cx.notify();
                                        }))
                                        .on_action(cx.listener(|this, _: &Activate, _, cx| {
                                            this.confirm(cx);
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            )
    }
}

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let blur = privacy_windows::transparency_enabled();
            let _ = cx.text_system().add_fonts(vec![Cow::Borrowed(
                include_bytes!("../assets/Montserrat.ttf").as_slice(),
            )]);
            cx.bind_keys([
                KeyBinding::new("tab", Next, Some("Privacy")),
                KeyBinding::new("shift-tab", Previous, Some("Privacy")),
                KeyBinding::new("enter", Activate, Some("Privacy")),
                KeyBinding::new("space", Activate, Some("Privacy")),
            ]);
            let bounds = Bounds::centered(None, size(px(1104.), px(756.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(820.), px(600.))),
                    #[cfg(windows)]
                    windows_window_background: if blur {
                        gpui::WindowsWindowBackground::Blurred
                    } else {
                        gpui::WindowsWindowBackground::Opaque
                    },
                    titlebar: Some(
                        gpui::TitlebarOptions::default()
                            .title(Some("Privacy Enforcer".into()))
                            .appears_transparent(true),
                    ),
                    ..Default::default()
                },
                |_window, cx| {
                    #[cfg(windows)]
                    let blur = if blur && !window_frame::configure(_window) {
                        _window.set_background_appearance(gpui::WindowBackgroundAppearance::Opaque);
                        false
                    } else {
                        blur
                    };
                    cx.new(|cx| PrivacyApp::new(cx, blur))
                },
            )
            .unwrap();
            cx.activate(true);
        });
}
