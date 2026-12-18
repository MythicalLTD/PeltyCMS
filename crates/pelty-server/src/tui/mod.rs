//! `pelty tui`: full-screen manager for users, addons, backups, the audit
//! log and system settings. Same database operations as the one-shot `pelty user …` commands.
mod app;
mod data;
mod view;

use app::{Action, App, Load, Modal, Pending, Tab};
use data::Errors;
use pelty_core::config::Config;
use pelty_core::i18n::I18n;
use pelty_database::Pool;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;
use std::io::IsTerminal;

type BoxErr = Box<dyn std::error::Error + Send + Sync>;

pub async fn run(mut cfg: Config) -> Result<(), BoxErr> {
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        return Err(
            "`pelty tui` needs an interactive terminal; use the `pelty user …` commands in scripts"
                .into(),
        );
    }
    let pool = crate::setup_db(&mut cfg).await?;
    let i18n = I18n::load(&cfg.locales_dir, &cfg.default_locale)?;
    // Log lines would draw over the screen; the log file still gets them.
    crate::logging::set_printer(Some(Box::new(|_| {})));
    let mut terminal = ratatui::init();
    let out = Session {
        pool: &pool,
        err: Errors(&i18n),
        database_url: &cfg.database_url,
    }
    .run(&mut terminal)
    .await;
    ratatui::restore();
    crate::logging::set_printer(None);
    out
}

struct Session<'a> {
    pool: &'a Pool,
    err: Errors<'a>,
    database_url: &'a str,
}

impl Session<'_> {
    async fn run(&self, terminal: &mut DefaultTerminal) -> Result<(), BoxErr> {
        let mut app = App::new();
        terminal.draw(|f| view::draw(f, &mut app))?;
        self.load(&mut app, Tab::Users).await;
        loop {
            terminal.draw(|f| view::draw(f, &mut app))?;
            if app.quit {
                return Ok(());
            }
            // Blocking read on a runtime worker; the pool's tasks run on the others.
            let ev = tokio::task::block_in_place(event::read)?;
            let Event::Key(k) = ev else { continue };
            if k.kind != KeyEventKind::Press {
                continue;
            }
            let action = app.on_key(k);
            if action == Action::None {
                continue;
            }
            if let Some(label) = action.busy_label() {
                app.busy = Some(label);
                terminal.draw(|f| view::draw(f, &mut app))?;
            }
            self.apply(&mut app, action).await;
            app.busy = None;
        }
    }

    async fn load(&self, app: &mut App, tab: Tab) {
        match tab {
            Tab::Users => {
                app.users = match data::users(self.pool, &app.search).await {
                    Ok((rows, total)) => {
                        app.users_total = total;
                        Load::Ready(rows)
                    }
                    Err(e) => Load::Failed(e),
                }
            }
            Tab::Addons => {
                app.addons = data::addons(self.pool)
                    .await
                    .map_or_else(Load::Failed, Load::Ready)
            }
            Tab::Backups => {
                app.backups = data::backups(self.pool)
                    .await
                    .map_or_else(Load::Failed, Load::Ready)
            }
            Tab::Settings => {
                app.settings = data::settings(self.pool)
                    .await
                    .map_or_else(Load::Failed, Load::Ready)
            }
            Tab::Audit => {
                app.audit = match data::audit(self.pool).await {
                    Ok((rows, total)) => {
                        app.audit_total = total;
                        Load::Ready(rows)
                    }
                    Err(e) => Load::Failed(e),
                }
            }
        }
        app.clamp(tab);
    }

    /// Run `action`, report the outcome on the status line, reload the view.
    async fn apply(&self, app: &mut App, action: Action) {
        let p = self.pool;
        let email = |app: &App| {
            app.selected_user()
                .map(|u| u.email.clone())
                .unwrap_or_default()
        };
        let outcome: Result<String, String> = match action {
            Action::None => return,
            Action::Load(tab) => {
                self.load(app, tab).await;
                return;
            }
            Action::CreateUser {
                email,
                name,
                role,
                password,
            } => {
                let generated = password.is_none();
                let password = password.unwrap_or_else(crate::console::generate_password);
                match data::create_user(p, &self.err, &email, &role, &name, &password).await {
                    Ok(email) => {
                        if generated {
                            app.modal = Some(Modal::Notice {
                                title: format!("{email} created"),
                                lines: one_time_password(&password),
                            });
                        }
                        Ok(format!("{email} created as {role}"))
                    }
                    Err(e) => Err(e),
                }
            }
            Action::Rename(id, name) => {
                let who = email(app);
                data::rename(p, id, &name)
                    .await
                    .map(|_| format!("{who} is now called {name}"))
            }
            Action::SetRoles(id, roles) => {
                let who = email(app);
                data::set_roles(p, &self.err, id, &roles)
                    .await
                    .map(|_| format!("{who} roles: {}", roles.join(", ")))
            }
            Action::SetActive(id, true) => {
                let who = email(app);
                data::set_active(p, id, true)
                    .await
                    .map(|_| format!("{who} enabled"))
            }
            Action::Run(Pending::Disable(id)) | Action::SetActive(id, false) => {
                let who = email(app);
                data::set_active(p, id, false)
                    .await
                    .map(|_| format!("{who} disabled and signed out everywhere"))
            }
            Action::Verify(id) => {
                let who = email(app);
                data::verify(p, id)
                    .await
                    .map(|_| format!("{who} marked as verified"))
            }
            Action::Unlock(id) => {
                let who = email(app);
                data::unlock(p, id)
                    .await
                    .map(|_| format!("{who} unlocked, failed sign-ins cleared"))
            }
            Action::Password(id, password) => {
                let who = email(app);
                let generated = password.is_none();
                let password = password.unwrap_or_else(crate::console::generate_password);
                match data::set_password(p, id, &password).await {
                    Ok(n) => {
                        if generated {
                            app.modal = Some(Modal::Notice {
                                title: format!("New password for {who}"),
                                lines: one_time_password(&password),
                            });
                        }
                        Ok(format!(
                            "{who} has a new password; {n} session(s) signed out"
                        ))
                    }
                    Err(e) => Err(e),
                }
            }
            Action::AskErase(id) => {
                let who = email(app);
                match data::erase_blocker(p, &self.err, id).await {
                    Ok(Some(reason)) => {
                        app.modal = Some(Modal::Notice {
                            title: format!("{who} cannot be deleted"),
                            lines: vec![
                                reason,
                                String::new(),
                                "For a staff or admin account, change its roles to customer first (r), or disable it instead (a).".into(),
                            ],
                        });
                    }
                    Ok(None) => {
                        app.modal = Some(Modal::Confirm {
                            title: format!("Delete {who}?"),
                            body: vec![
                                "The account and its customer details are anonymised, and its sign-ins, API keys, contacts and avatar are removed.".into(),
                                "Invoices, payments and orders are kept for bookkeeping. This cannot be undone.".into(),
                            ],
                            typed: Some((who, String::new())),
                            pending: Pending::Erase(id),
                        });
                    }
                    Err(e) => app.err(e),
                }
                return;
            }
            Action::Run(Pending::Erase(id)) => {
                let who = email(app);
                data::erase(p, &self.err, id)
                    .await
                    .map(|_| format!("{who} deleted (anonymised)"))
            }
            Action::ToggleAddon(id, on) => data::set_addon(p, &id, on).await.map(|_| {
                if on {
                    format!(
                        "{id} enabled; a running server picks this up after a restart or reload"
                    )
                } else {
                    format!("{id} disabled")
                }
            }),
            Action::CreateBackup => data::create_backup(p, self.database_url)
                .await
                .map(|path| format!("backup written to {path}")),
            Action::Run(Pending::DeleteBackup(id)) => data::delete_backup(p, id)
                .await
                .map(|name| format!("backup {name} deleted")),
            Action::SetSetting {
                key,
                pointer,
                value,
            } => {
                let label = data::SettingField {
                    pointer: pointer.clone(),
                    value: value.clone(),
                }
                .label();
                data::set_setting_field(p, &key, &pointer, value.clone())
                    .await
                    .map(|_| {
                        format!("{key}: {label} = {value}; a running server may need a restart to use it")
                    })
            }
        };
        match outcome {
            Ok(m) => app.ok(m),
            Err(e) => app.err(e),
        }
        let tab = app.tab;
        self.load(app, tab).await;
    }
}

fn one_time_password(password: &str) -> Vec<String> {
    vec![
        "Generated password, shown only this once:".into(),
        String::new(),
        format!("    {password}"),
        String::new(),
        "Copy it now and ask them to change it after signing in.".into(),
    ]
}
