//! TUI state and key handling. Keys only change state or return an [`Action`];
//! `mod.rs` runs the action against the database and feeds the result back.
use super::data::{setting_fields, SettingField, UserRow};
use pelty_database::addon_registry::InstalledAddon;
use pelty_database::admin_ops::Backup;
use pelty_database::audit::AuditEntry;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::TableState;
use uuid::Uuid;

pub const ROLES: [&str; 3] = ["customer", "staff", "admin"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Users,
    Addons,
    Backups,
    Audit,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Users,
        Tab::Addons,
        Tab::Backups,
        Tab::Audit,
        Tab::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Users => "Users",
            Tab::Addons => "Addons",
            Tab::Backups => "Backups",
            Tab::Audit => "Audit log",
            Tab::Settings => "Settings",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlashKind {
    Ok,
    Err,
}

pub struct Field {
    pub label: &'static str,
    pub value: String,
    pub secret: bool,
    /// Picked with ←/→ instead of typed.
    pub choices: Option<&'static [&'static str]>,
    pub hint: &'static str,
}

impl Field {
    fn text(label: &'static str, value: &str, hint: &'static str) -> Self {
        Field {
            label,
            value: value.into(),
            secret: false,
            choices: None,
            hint,
        }
    }
    fn secret(label: &'static str, hint: &'static str) -> Self {
        Field {
            secret: true,
            ..Field::text(label, "", hint)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormKind {
    Create,
    Rename(Uuid),
    Password(Uuid, String),
    /// Edit one setting leaf; `json` = the value is typed as JSON.
    Setting {
        key: String,
        pointer: String,
        label: String,
        kind: ValueKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Text,
    Number,
    Json,
}

pub struct Form {
    pub kind: FormKind,
    pub fields: Vec<Field>,
    pub focus: usize,
    pub error: Option<String>,
}

impl Form {
    pub fn title(&self) -> String {
        match &self.kind {
            FormKind::Create => "New user".into(),
            FormKind::Rename(_) => "Change name".into(),
            FormKind::Password(_, email) => format!("New password for {email}"),
            FormKind::Setting { key, label, .. } => format!("{key}: {label}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Disable(Uuid),
    Erase(Uuid),
    DeleteBackup(Uuid),
}

pub enum Modal {
    Form(Form),
    Roles {
        id: Uuid,
        email: String,
        picks: [bool; 3],
        focus: usize,
    },
    Confirm {
        title: String,
        body: Vec<String>,
        /// Destructive enough that the email must be typed back.
        typed: Option<(String, String)>,
        pending: Pending,
    },
    /// Read-only text: a one-time password, audit details, a refusal.
    Notice {
        title: String,
        lines: Vec<String>,
    },
}

/// Work for the async side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Load(Tab),
    CreateUser {
        email: String,
        name: String,
        role: String,
        password: Option<String>,
    },
    Rename(Uuid, String),
    SetRoles(Uuid, Vec<String>),
    SetActive(Uuid, bool),
    Verify(Uuid),
    Unlock(Uuid),
    Password(Uuid, Option<String>),
    /// Check whether deletion is allowed, then ask for confirmation.
    AskErase(Uuid),
    Run(Pending),
    ToggleAddon(String, bool),
    CreateBackup,
    SetSetting {
        key: String,
        pointer: String,
        value: serde_json::Value,
    },
}

impl Action {
    /// Text for the status line while a slow action runs.
    pub fn busy_label(&self) -> Option<&'static str> {
        match self {
            Action::CreateBackup => {
                Some("Creating backup (pg_dump and files), this can take a while")
            }
            Action::Run(Pending::Erase(_)) => Some("Deleting account"),
            Action::CreateUser { .. } => Some("Creating user"),
            Action::Password(..) => Some("Saving password"),
            Action::SetSetting { .. } => Some("Saving setting"),
            _ => None,
        }
    }
}

pub struct App {
    pub tab: Tab,
    pub users: Load<Vec<UserRow>>,
    pub users_total: i64,
    pub user_sel: TableState,
    pub search: String,
    pub searching: bool,
    pub addons: Load<Vec<InstalledAddon>>,
    pub addon_sel: TableState,
    pub backups: Load<Vec<Backup>>,
    pub backup_sel: TableState,
    pub audit: Load<Vec<AuditEntry>>,
    pub audit_total: i64,
    pub audit_sel: TableState,
    pub settings: Load<Vec<(String, serde_json::Value)>>,
    pub setting_sel: TableState,
    pub field_sel: TableState,
    /// Focus is on the fields of the selected setting, not the key list.
    pub in_fields: bool,
    pub modal: Option<Modal>,
    pub flash: Option<(FlashKind, String)>,
    pub busy: Option<&'static str>,
    pub quit: bool,
    pub version: &'static str,
}

impl App {
    pub fn new() -> Self {
        App {
            tab: Tab::Users,
            users: Load::Loading,
            users_total: 0,
            user_sel: TableState::default(),
            search: String::new(),
            searching: false,
            addons: Load::Loading,
            addon_sel: TableState::default(),
            backups: Load::Loading,
            backup_sel: TableState::default(),
            audit: Load::Loading,
            audit_total: 0,
            audit_sel: TableState::default(),
            settings: Load::Loading,
            setting_sel: TableState::default(),
            field_sel: TableState::default(),
            in_fields: false,
            modal: None,
            flash: None,
            busy: None,
            quit: false,
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    pub fn ok(&mut self, msg: impl Into<String>) {
        self.flash = Some((FlashKind::Ok, msg.into()));
    }

    pub fn err(&mut self, msg: impl Into<String>) {
        self.flash = Some((FlashKind::Err, msg.into()));
    }

    pub fn selected_user(&self) -> Option<&UserRow> {
        let i = self.user_sel.selected()?;
        self.users.ready()?.get(i)
    }

    pub fn setting_fields(&self) -> Vec<SettingField> {
        self.setting_sel
            .selected()
            .and_then(|i| self.settings.ready()?.get(i))
            .map(|(_, v)| setting_fields(v))
            .unwrap_or_default()
    }

    fn selected_setting_key(&self) -> Option<String> {
        let i = self.setting_sel.selected()?;
        self.settings.ready()?.get(i).map(|(k, _)| k.clone())
    }

    fn rows_len(&self) -> usize {
        match self.tab {
            Tab::Settings if self.in_fields => self.setting_fields().len(),
            Tab::Settings => self.settings.ready().map_or(0, Vec::len),
            Tab::Users => self.users.ready().map_or(0, Vec::len),
            Tab::Addons => self.addons.ready().map_or(0, Vec::len),
            Tab::Backups => self.backups.ready().map_or(0, Vec::len),
            Tab::Audit => self.audit.ready().map_or(0, Vec::len),
        }
    }

    fn sel_mut(&mut self) -> &mut TableState {
        match self.tab {
            Tab::Users => &mut self.user_sel,
            Tab::Addons => &mut self.addon_sel,
            Tab::Backups => &mut self.backup_sel,
            Tab::Audit => &mut self.audit_sel,
            Tab::Settings if self.in_fields => &mut self.field_sel,
            Tab::Settings => &mut self.setting_sel,
        }
    }

    /// Keep the selection inside the list after a reload.
    pub fn clamp(&mut self, tab: Tab) {
        let prev = self.tab;
        self.tab = tab;
        let n = self.rows_len();
        let sel = self.sel_mut();
        match (n, sel.selected()) {
            (0, _) => sel.select(None),
            (_, None) => sel.select(Some(0)),
            (n, Some(i)) if i >= n => sel.select(Some(n - 1)),
            _ => {}
        }
        if tab == Tab::Settings {
            let n = self.setting_fields().len();
            match (n, self.field_sel.selected()) {
                (0, _) => self.field_sel.select(None),
                (_, None) => self.field_sel.select(Some(0)),
                (n, Some(i)) if i >= n => self.field_sel.select(Some(n - 1)),
                _ => {}
            }
        }
        self.tab = prev;
    }

    fn switch(&mut self, tab: Tab) -> Action {
        self.tab = tab;
        self.searching = false;
        Action::Load(tab)
    }

    pub fn on_key(&mut self, k: KeyEvent) -> Action {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && k.code == KeyCode::Char('c') {
            self.quit = true;
            return Action::None;
        }
        if self.modal.is_some() {
            return self.on_modal_key(k);
        }
        if self.searching {
            return self.on_search_key(k);
        }
        if ctrl && k.code == KeyCode::Char('r') {
            return Action::Load(self.tab);
        }
        if self.tab == Tab::Settings {
            if let Some(a) = self.on_settings_key(k.code) {
                return a;
            }
        }
        match k.code {
            KeyCode::Char('q') => {
                self.quit = true;
                return Action::None;
            }
            KeyCode::Tab | KeyCode::Right => {
                let next = Tab::ALL[(self.tab.index() + 1) % Tab::ALL.len()];
                return self.switch(next);
            }
            KeyCode::BackTab | KeyCode::Left => {
                let n = Tab::ALL.len();
                let prev = Tab::ALL[(self.tab.index() + n - 1) % n];
                return self.switch(prev);
            }
            KeyCode::Char(c @ '1'..='5') => {
                let tab = Tab::ALL[c as usize - '1' as usize];
                return self.switch(tab);
            }
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::PageUp => self.step(-10),
            KeyCode::PageDown => self.step(10),
            KeyCode::Home | KeyCode::Char('g') => self.step(isize::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.step(isize::MAX / 2),
            _ => {
                return match self.tab {
                    Tab::Users => self.on_users_key(k.code),
                    Tab::Addons => self.on_addons_key(k.code),
                    Tab::Backups => self.on_backups_key(k.code),
                    Tab::Audit => self.on_audit_key(k.code),
                    Tab::Settings => Action::None,
                }
            }
        }
        Action::None
    }

    fn step(&mut self, by: isize) {
        let n = self.rows_len();
        if n == 0 {
            return;
        }
        let sel = self.sel_mut();
        let cur = sel.selected().unwrap_or(0) as isize;
        let next = cur.saturating_add(by).clamp(0, n as isize - 1);
        sel.select(Some(next as usize));
    }

    fn on_search_key(&mut self, k: KeyEvent) -> Action {
        match k.code {
            KeyCode::Esc => {
                self.searching = false;
                if self.search.is_empty() {
                    return Action::None;
                }
                self.search.clear();
            }
            KeyCode::Enter | KeyCode::Down => {
                self.searching = false;
                return Action::None;
            }
            KeyCode::Backspace => {
                self.search.pop();
            }
            KeyCode::Char(c) => self.search.push(c),
            _ => return Action::None,
        }
        self.user_sel.select(Some(0));
        Action::Load(Tab::Users)
    }

    fn on_users_key(&mut self, code: KeyCode) -> Action {
        if code == KeyCode::Char('/') {
            self.searching = true;
            return Action::None;
        }
        if code == KeyCode::Esc && !self.search.is_empty() {
            self.search.clear();
            return Action::Load(Tab::Users);
        }
        if code == KeyCode::Char('n') {
            self.modal = Some(Modal::Form(Form {
                kind: FormKind::Create,
                fields: vec![
                    Field::text("Email", "", ""),
                    Field::text("Name", "", "empty: the part of the email before @"),
                    Field {
                        choices: Some(&ROLES),
                        ..Field::text("Role", "customer", "←/→ to change")
                    },
                    Field::secret("Password", "empty: generate one and show it once"),
                    Field::secret("Repeat", ""),
                ],
                focus: 0,
                error: None,
            }));
            return Action::None;
        }
        let Some(u) = self.selected_user().cloned() else {
            return Action::None;
        };
        let erased_refusal = || Modal::Notice {
            title: "Deleted account".into(),
            lines: vec![format!(
                "{} was deleted (anonymised) and can no longer be changed.",
                u.email
            )],
        };
        let editing = matches!(code, KeyCode::Char('e' | 'r' | 'a' | 'v' | 'u' | 'p' | 'd'));
        if editing && u.erased() {
            self.modal = Some(erased_refusal());
            return Action::None;
        }
        match code {
            KeyCode::Char('e') => {
                self.modal = Some(Modal::Form(Form {
                    kind: FormKind::Rename(u.id),
                    fields: vec![Field::text("Name", &u.name, "")],
                    focus: 0,
                    error: None,
                }));
                Action::None
            }
            KeyCode::Char('r') => {
                let picks = ROLES.map(|r| u.roles.iter().any(|x| x == r));
                self.modal = Some(Modal::Roles {
                    id: u.id,
                    email: u.email,
                    picks,
                    focus: 0,
                });
                Action::None
            }
            KeyCode::Char('a') if u.active => {
                self.modal = Some(Modal::Confirm {
                    title: format!("Disable {}?", u.email),
                    body: vec![
                        "They are signed out everywhere and cannot sign in until enabled again."
                            .into(),
                    ],
                    typed: None,
                    pending: Pending::Disable(u.id),
                });
                Action::None
            }
            KeyCode::Char('a') => Action::SetActive(u.id, true),
            KeyCode::Char('v') if u.verified => {
                self.ok(format!("{} is already verified", u.email));
                Action::None
            }
            KeyCode::Char('v') => Action::Verify(u.id),
            KeyCode::Char('u') => Action::Unlock(u.id),
            KeyCode::Char('p') => {
                self.modal = Some(Modal::Form(Form {
                    kind: FormKind::Password(u.id, u.email),
                    fields: vec![
                        Field::secret("Password", "empty: generate one and show it once"),
                        Field::secret("Repeat", ""),
                    ],
                    focus: 0,
                    error: None,
                }));
                Action::None
            }
            KeyCode::Char('d') => Action::AskErase(u.id),
            _ => Action::None,
        }
    }

    fn on_addons_key(&mut self, code: KeyCode) -> Action {
        if !matches!(code, KeyCode::Enter | KeyCode::Char(' ')) {
            return Action::None;
        }
        let Some(i) = self.addon_sel.selected() else {
            return Action::None;
        };
        match self.addons.ready().and_then(|a| a.get(i)) {
            Some(a) => Action::ToggleAddon(a.id.clone(), !a.enabled),
            None => Action::None,
        }
    }

    /// Settings has two panes, so ←/→ and Enter move between them.
    /// `None` falls through to the shared keys (tabs, scrolling, quit).
    fn on_settings_key(&mut self, code: KeyCode) -> Option<Action> {
        let before = self.setting_sel.selected();
        match code {
            KeyCode::Right | KeyCode::Enter if !self.in_fields => {
                if !self.setting_fields().is_empty() {
                    self.in_fields = true;
                    self.field_sel.select(Some(0));
                }
                Some(Action::None)
            }
            // Stay in the fields pane; Tab still changes view.
            KeyCode::Right if self.in_fields => Some(Action::None),
            KeyCode::Left | KeyCode::Esc if self.in_fields => {
                self.in_fields = false;
                Some(Action::None)
            }
            KeyCode::Enter => Some(self.edit_setting_field()),
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Char('j' | 'k')
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::Char('g' | 'G')
                if !self.in_fields =>
            {
                // Let the shared scrolling run, then reset the fields pane.
                let by = match code {
                    KeyCode::Up | KeyCode::Char('k') => -1,
                    KeyCode::Down | KeyCode::Char('j') => 1,
                    KeyCode::PageUp => -10,
                    KeyCode::PageDown => 10,
                    KeyCode::Home | KeyCode::Char('g') => isize::MIN / 2,
                    _ => isize::MAX / 2,
                };
                self.step(by);
                if self.setting_sel.selected() != before {
                    self.field_sel.select(Some(0));
                }
                Some(Action::None)
            }
            _ => None,
        }
    }

    fn edit_setting_field(&mut self) -> Action {
        let Some(key) = self.selected_setting_key() else {
            return Action::None;
        };
        let fields = self.setting_fields();
        let Some(field) = self
            .field_sel
            .selected()
            .and_then(|i| fields.get(i))
            .cloned()
        else {
            return Action::None;
        };
        let label = field.label();
        if field.secret() {
            self.modal = Some(Modal::Notice {
                title: format!("{key}: {label}"),
                lines: vec![
                    "This is a credential. It is stored encrypted with the server's key, so it is not shown here.".into(),
                    String::new(),
                    "Change it in the admin panel, which encrypts the new value.".into(),
                ],
            });
            return Action::None;
        }
        let (kind, value, hint) = match &field.value {
            serde_json::Value::Bool(b) => {
                return Action::SetSetting {
                    key,
                    pointer: field.pointer,
                    value: serde_json::Value::Bool(!b),
                }
            }
            serde_json::Value::String(t) => (ValueKind::Text, t.clone(), ""),
            serde_json::Value::Number(n) => (ValueKind::Number, n.to_string(), "a number"),
            other => (
                ValueKind::Json,
                other.to_string(),
                "JSON, e.g. [\"a\", \"b\"], 42, \"text\" or null",
            ),
        };
        self.modal = Some(Modal::Form(Form {
            kind: FormKind::Setting {
                key,
                pointer: field.pointer,
                label,
                kind,
            },
            fields: vec![Field::text("Value", &value, hint)],
            focus: 0,
            error: None,
        }));
        Action::None
    }

    fn on_backups_key(&mut self, code: KeyCode) -> Action {
        match code {
            KeyCode::Char('n') => Action::CreateBackup,
            KeyCode::Char('d') => {
                let Some(b) = self
                    .backup_sel
                    .selected()
                    .and_then(|i| self.backups.ready()?.get(i))
                else {
                    return Action::None;
                };
                self.modal = Some(Modal::Confirm {
                    title: format!("Delete backup {}?", b.file_name),
                    body: vec![
                        "The archive file and its record are removed. This cannot be undone."
                            .into(),
                    ],
                    typed: None,
                    pending: Pending::DeleteBackup(b.id),
                });
                Action::None
            }
            _ => Action::None,
        }
    }

    fn on_audit_key(&mut self, code: KeyCode) -> Action {
        if code != KeyCode::Enter {
            return Action::None;
        }
        let Some(e) = self
            .audit_sel
            .selected()
            .and_then(|i| self.audit.ready()?.get(i))
        else {
            return Action::None;
        };
        let mut lines = vec![
            format!("When    {}", super::view::when(e.created_at)),
            format!("Actor   {}", e.actor_email.as_deref().unwrap_or("system")),
            format!("Target  {}", e.target.as_deref().unwrap_or("none")),
            format!("IP      {}", e.ip.as_deref().unwrap_or("none")),
            String::new(),
        ];
        let meta = serde_json::to_string_pretty(&e.metadata).unwrap_or_default();
        lines.extend(meta.lines().map(String::from));
        self.modal = Some(Modal::Notice {
            title: e.action.clone(),
            lines,
        });
        Action::None
    }

    fn on_modal_key(&mut self, k: KeyEvent) -> Action {
        let Some(modal) = self.modal.as_mut() else {
            return Action::None;
        };
        match modal {
            Modal::Notice { .. } => {
                if matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                    self.modal = None;
                }
                Action::None
            }
            Modal::Confirm { typed, pending, .. } => match (k.code, typed.as_mut()) {
                (KeyCode::Esc, _) => {
                    self.modal = None;
                    Action::None
                }
                (KeyCode::Enter, Some((want, got))) => {
                    if got.trim() == want.as_str() {
                        let p = pending.clone();
                        self.modal = None;
                        Action::Run(p)
                    } else {
                        Action::None
                    }
                }
                (KeyCode::Backspace, Some((_, got))) => {
                    got.pop();
                    Action::None
                }
                (KeyCode::Char(c), Some((_, got))) => {
                    got.push(c);
                    Action::None
                }
                (KeyCode::Enter | KeyCode::Char('y'), None) => {
                    let p = pending.clone();
                    self.modal = None;
                    Action::Run(p)
                }
                (KeyCode::Char('n'), None) => {
                    self.modal = None;
                    Action::None
                }
                _ => Action::None,
            },
            Modal::Roles {
                id, picks, focus, ..
            } => match k.code {
                KeyCode::Esc => {
                    self.modal = None;
                    Action::None
                }
                KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                    *focus = (*focus + ROLES.len() - 1) % ROLES.len();
                    Action::None
                }
                KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                    *focus = (*focus + 1) % ROLES.len();
                    Action::None
                }
                KeyCode::Char(' ') => {
                    picks[*focus] = !picks[*focus];
                    Action::None
                }
                KeyCode::Enter => {
                    let roles: Vec<String> = ROLES
                        .iter()
                        .zip(picks.iter())
                        .filter(|(_, on)| **on)
                        .map(|(r, _)| (*r).to_string())
                        .collect();
                    let id = *id;
                    self.modal = None;
                    Action::SetRoles(id, roles)
                }
                _ => Action::None,
            },
            Modal::Form(form) => {
                let n = form.fields.len();
                let field = &mut form.fields[form.focus];
                match k.code {
                    KeyCode::Esc => {
                        self.modal = None;
                        return Action::None;
                    }
                    KeyCode::Tab | KeyCode::Down => form.focus = (form.focus + 1) % n,
                    KeyCode::BackTab | KeyCode::Up => form.focus = (form.focus + n - 1) % n,
                    KeyCode::Left | KeyCode::Right if field.choices.is_some() => {
                        let choices = field.choices.unwrap_or(&[]);
                        let i = choices.iter().position(|c| *c == field.value).unwrap_or(0);
                        let len = choices.len();
                        let next = if k.code == KeyCode::Right {
                            (i + 1) % len
                        } else {
                            (i + len - 1) % len
                        };
                        field.value = choices[next].to_string();
                    }
                    KeyCode::Backspace if field.choices.is_none() => {
                        field.value.pop();
                    }
                    KeyCode::Char(c) if field.choices.is_none() => field.value.push(c),
                    KeyCode::Enter => return self.submit_form(),
                    _ => {}
                }
                Action::None
            }
        }
    }

    fn submit_form(&mut self) -> Action {
        let Some(Modal::Form(form)) = self.modal.as_mut() else {
            return Action::None;
        };
        let val = |label: &str| {
            form.fields
                .iter()
                .find(|f| f.label == label)
                .map(|f| f.value.trim().to_string())
                .unwrap_or_default()
        };
        let password = || -> Result<Option<String>, &'static str> {
            let p = form
                .fields
                .iter()
                .find(|f| f.label == "Password")
                .map(|f| f.value.clone())
                .unwrap_or_default();
            let r = form
                .fields
                .iter()
                .find(|f| f.label == "Repeat")
                .map(|f| f.value.clone())
                .unwrap_or_default();
            match (p.is_empty(), p == r) {
                (true, _) if r.is_empty() => Ok(None),
                (_, false) => Err("The two passwords differ."),
                _ => Ok(Some(p)),
            }
        };
        let result: Result<Action, &'static str> = match form.kind.clone() {
            FormKind::Create => {
                let email = val("Email");
                if !email.contains('@') {
                    Err("Enter an email address.")
                } else {
                    let name = match val("Name") {
                        n if n.is_empty() => email.split('@').next().unwrap_or("User").to_string(),
                        n => n,
                    };
                    password().map(|password| Action::CreateUser {
                        email,
                        name,
                        role: val("Role"),
                        password,
                    })
                }
            }
            FormKind::Rename(id) => match val("Name") {
                n if n.is_empty() => Err("The name cannot be empty."),
                n => Ok(Action::Rename(id, n)),
            },
            FormKind::Password(id, _) => password().map(|p| Action::Password(id, p)),
            FormKind::Setting {
                key, pointer, kind, ..
            } => {
                // Untrimmed: leading/trailing spaces can matter in text settings.
                let raw = form.fields[0].value.clone();
                let value = match kind {
                    ValueKind::Text => Ok(serde_json::Value::String(raw)),
                    ValueKind::Number => match raw.trim().parse::<serde_json::Number>() {
                        Ok(n) => Ok(serde_json::Value::Number(n)),
                        Err(_) => Err("Enter a number, like 30 or 2.5."),
                    },
                    ValueKind::Json => {
                        serde_json::from_str(raw.trim()).map_err(|_| "That is not valid JSON.")
                    }
                };
                value.map(|value| Action::SetSetting {
                    key,
                    pointer,
                    value,
                })
            }
        };
        match result {
            Ok(a) => {
                self.modal = None;
                a
            }
            Err(e) => {
                form.error = Some(e.into());
                Action::None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEvent;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn type_str(app: &mut App, s: &str) {
        for c in s.chars() {
            app.on_key(key(KeyCode::Char(c)));
        }
    }

    fn with_user(active: bool, email: &str) -> App {
        let mut app = App::new();
        app.users = Load::Ready(vec![UserRow {
            id: Uuid::from_u128(7),
            email: email.into(),
            name: "Ana".into(),
            active,
            verified: false,
            locked: false,
            roles: vec!["customer".into()],
            created: time::OffsetDateTime::UNIX_EPOCH,
        }]);
        app.clamp(Tab::Users);
        app
    }

    #[test]
    fn tabs_cycle_and_load() {
        let mut app = App::new();
        assert_eq!(app.on_key(key(KeyCode::Tab)), Action::Load(Tab::Addons));
        assert_eq!(
            app.on_key(key(KeyCode::Char('4'))),
            Action::Load(Tab::Audit)
        );
        assert_eq!(app.on_key(key(KeyCode::Tab)), Action::Load(Tab::Settings));
        assert_eq!(app.on_key(key(KeyCode::Tab)), Action::Load(Tab::Users));
        assert_eq!(
            app.on_key(key(KeyCode::BackTab)),
            Action::Load(Tab::Settings)
        );
        app.on_key(key(KeyCode::Char('q')));
        assert!(app.quit);
    }

    #[test]
    fn create_form_validates_then_submits() {
        let mut app = with_user(true, "a@b.co");
        app.on_key(key(KeyCode::Char('n')));
        // q inside a form is text, not quit.
        type_str(&mut app, "q");
        assert!(!app.quit);
        app.on_key(key(KeyCode::Backspace));
        assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
        let Some(Modal::Form(f)) = &app.modal else {
            panic!("form closed")
        };
        assert!(f.error.is_some());
        type_str(&mut app, "new@b.co");
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Tab));
        app.on_key(key(KeyCode::Right));
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::CreateUser {
                email: "new@b.co".into(),
                name: "new".into(),
                role: "staff".into(),
                password: None,
            }
        );
        assert!(app.modal.is_none());
    }

    #[test]
    fn password_mismatch_is_refused() {
        let mut app = with_user(true, "a@b.co");
        app.on_key(key(KeyCode::Char('p')));
        type_str(&mut app, "secret-one");
        app.on_key(key(KeyCode::Tab));
        type_str(&mut app, "secret-two");
        assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
        app.on_key(key(KeyCode::Backspace));
        app.on_key(key(KeyCode::Backspace));
        app.on_key(key(KeyCode::Backspace));
        type_str(&mut app, "one");
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::Password(Uuid::from_u128(7), Some("secret-one".into()))
        );
    }

    #[test]
    fn disable_needs_confirmation_enable_does_not() {
        let mut app = with_user(true, "a@b.co");
        assert_eq!(app.on_key(key(KeyCode::Char('a'))), Action::None);
        assert_eq!(
            app.on_key(key(KeyCode::Char('y'))),
            Action::Run(Pending::Disable(Uuid::from_u128(7)))
        );
        let mut app = with_user(false, "a@b.co");
        assert_eq!(
            app.on_key(key(KeyCode::Char('a'))),
            Action::SetActive(Uuid::from_u128(7), true)
        );
    }

    #[test]
    fn erase_requires_typed_email() {
        let mut app = with_user(true, "a@b.co");
        assert_eq!(
            app.on_key(key(KeyCode::Char('d'))),
            Action::AskErase(Uuid::from_u128(7))
        );
        app.modal = Some(Modal::Confirm {
            title: String::new(),
            body: vec![],
            typed: Some(("a@b.co".into(), String::new())),
            pending: Pending::Erase(Uuid::from_u128(7)),
        });
        // `y` is text here, not a yes.
        assert_eq!(app.on_key(key(KeyCode::Char('y'))), Action::None);
        assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
        app.on_key(key(KeyCode::Backspace));
        type_str(&mut app, "a@b.co");
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::Run(Pending::Erase(Uuid::from_u128(7)))
        );
    }

    #[test]
    fn erased_accounts_are_read_only() {
        let mut app = with_user(false, "erased-1@erased.invalid");
        assert_eq!(app.on_key(key(KeyCode::Char('d'))), Action::None);
        assert!(matches!(app.modal, Some(Modal::Notice { .. })));
    }

    #[test]
    fn roles_toggle_and_save() {
        let mut app = with_user(true, "a@b.co");
        app.on_key(key(KeyCode::Char('r')));
        app.on_key(key(KeyCode::Down));
        app.on_key(key(KeyCode::Char(' ')));
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::SetRoles(Uuid::from_u128(7), vec!["customer".into(), "staff".into()])
        );
    }

    fn with_settings() -> App {
        let mut app = App::new();
        app.tab = Tab::Settings;
        app.settings = Load::Ready(vec![
            (
                "general_settings".into(),
                serde_json::json!({"general": {"company_name": "Pelty", "open": true, "days": 3},
                                   "smtp": {"password_enc": "x"}, "tags": ["a"]}),
            ),
            ("zeta".into(), serde_json::json!(5)),
        ]);
        app.clamp(Tab::Settings);
        app
    }

    #[test]
    fn settings_edit_by_type() {
        let mut app = with_settings();
        // Fields: general.company_name, general.days, general.open, smtp.password_enc, tags
        assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
        assert!(app.in_fields);
        app.on_key(key(KeyCode::Enter));
        let Some(Modal::Form(_)) = &app.modal else {
            panic!("no form")
        };
        type_str(&mut app, " Ltd");
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::SetSetting {
                key: "general_settings".into(),
                pointer: "/general/company_name".into(),
                value: serde_json::json!("Pelty Ltd"),
            }
        );
        // Number: rejects text, accepts a number.
        app.on_key(key(KeyCode::Down));
        app.on_key(key(KeyCode::Enter));
        type_str(&mut app, "x");
        assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
        app.on_key(key(KeyCode::Backspace));
        app.on_key(key(KeyCode::Backspace));
        type_str(&mut app, "7");
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::SetSetting {
                key: "general_settings".into(),
                pointer: "/general/days".into(),
                value: serde_json::json!(7),
            }
        );
        // Bool toggles at once.
        app.on_key(key(KeyCode::Down));
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Action::SetSetting {
                key: "general_settings".into(),
                pointer: "/general/open".into(),
                value: serde_json::json!(false),
            }
        );
        // Secrets are refused with an explanation.
        app.on_key(key(KeyCode::Down));
        assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
        assert!(matches!(app.modal, Some(Modal::Notice { .. })));
        app.on_key(key(KeyCode::Esc));
        // Back to the key list, then the next key resets the field cursor.
        app.on_key(key(KeyCode::Left));
        assert!(!app.in_fields);
        app.on_key(key(KeyCode::Down));
        assert_eq!(app.setting_sel.selected(), Some(1));
        assert_eq!(app.field_sel.selected(), Some(0));
    }

    #[test]
    fn search_reloads_and_escape_clears() {
        let mut app = with_user(true, "a@b.co");
        app.on_key(key(KeyCode::Char('/')));
        assert_eq!(
            app.on_key(key(KeyCode::Char('x'))),
            Action::Load(Tab::Users)
        );
        assert_eq!(app.search, "x");
        assert_eq!(app.on_key(key(KeyCode::Esc)), Action::Load(Tab::Users));
        assert!(app.search.is_empty() && !app.searching);
    }
}
