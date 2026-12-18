//! Drawing. Colors are the terminal's named colors so the TUI follows the
//! user's own theme (light or dark); green is the one accent, as in the CLI
//! banner. Selection is reverse video, readable in every theme.
use super::app::{App, FlashKind, Load, Modal, Tab, ROLES};
use super::data::UserRow;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Clear, Paragraph, Row, Table, Wrap};
use ratatui::Frame;
use time::OffsetDateTime;

const MIN_W: u16 = 60;
const MIN_H: u16 = 14;
/// Wide enough for the table plus the details pane.
const DETAIL_W: u16 = 110;

fn accent() -> Style {
    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
}
fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}
fn selected() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}
fn error() -> Style {
    Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)
}

pub fn date(t: OffsetDateTime) -> String {
    t.date().to_string()
}

pub fn when(t: OffsetDateTime) -> String {
    format!("{} {:02}:{:02} UTC", t.date(), t.hour(), t.minute())
}

fn bytes(n: Option<i64>) -> String {
    let Some(n) = n else { return "-".into() };
    let n = n as f64;
    match n {
        n if n >= 1e9 => format!("{:.1} GB", n / 1e9),
        n if n >= 1e6 => format!("{:.1} MB", n / 1e6),
        n if n >= 1e3 => format!("{:.0} KB", n / 1e3),
        n => format!("{n} B"),
    }
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    if area.width < MIN_W || area.height < MIN_H {
        let msg = format!(
            "The window is {}×{}. Make it at least {MIN_W}×{MIN_H}, or press q to quit.",
            area.width, area.height
        );
        f.render_widget(Paragraph::new(msg).wrap(Wrap { trim: true }), area);
        return;
    }
    let hints = key_hints(app);
    // Wrap the hints onto a second row rather than cut off the last keys.
    let hint_rows = if hints.width() as u16 > area.width {
        2
    } else {
        1
    };
    let [top, body, status, keys] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(hint_rows),
    ])
    .areas(area);
    draw_top(f, app, top);
    match app.tab {
        Tab::Users => draw_users(f, app, body),
        Tab::Addons => draw_addons(f, app, body),
        Tab::Backups => draw_backups(f, app, body),
        Tab::Audit => draw_audit(f, app, body),
        Tab::Settings => draw_settings(f, app, body),
    }
    draw_status(f, app, status);
    f.render_widget(Paragraph::new(hints).wrap(Wrap { trim: true }), keys);
    if app.modal.is_some() {
        draw_modal(f, app, area);
    }
}

fn draw_top(f: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![Span::styled(" ◆ PeltyCMS ", accent()), Span::raw("  ")];
    for (i, t) in Tab::ALL.iter().enumerate() {
        let label = format!("{} {}", i + 1, t.title());
        if *t == app.tab {
            spans.push(Span::styled(
                label,
                accent().add_modifier(Modifier::UNDERLINED),
            ));
        } else {
            spans.push(Span::raw(label));
        }
        spans.push(Span::raw("   "));
    }
    let [left, right] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(10)]).areas(area);
    f.render_widget(Paragraph::new(Line::from(spans)), left);
    f.render_widget(
        Paragraph::new(format!("v{} ", app.version)).right_aligned(),
        right,
    );
}

/// Loading / error / empty text in place of a table.
fn placeholder(f: &mut Frame, area: Rect, block: Block, lines: Vec<Line>) {
    f.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn failed(what: &str, e: &str) -> Vec<Line<'static>> {
    vec![
        Line::styled(format!("✘ Could not load {what}."), error()),
        Line::raw(e.to_string()),
        Line::raw(""),
        Line::raw("Press Ctrl+R to try again."),
    ]
}

fn draw_users(f: &mut Frame, app: &mut App, area: Rect) {
    let wide = area.width >= DETAIL_W;
    let (list_area, detail_area) = if wide {
        let [a, b] = Layout::horizontal([Constraint::Min(60), Constraint::Length(40)]).areas(area);
        (a, Some(b))
    } else {
        (area, None)
    };
    let shown = app.users.ready().map_or(0, Vec::len);
    let title = match (&app.users, app.search.is_empty()) {
        (Load::Ready(_), true) if (shown as i64) < app.users_total => {
            format!(" Users: newest {shown} of {} ", app.users_total)
        }
        (Load::Ready(_), true) => format!(" Users: {shown} "),
        (Load::Ready(_), false) => format!(" Users: {shown} match ",),
        _ => " Users ".into(),
    };
    let block = Block::bordered().title(Span::styled(title, bold()));
    let inner = block.inner(list_area);
    f.render_widget(block, list_area);

    let show_search = app.searching || !app.search.is_empty();
    let [search_area, table_area] = Layout::vertical([
        Constraint::Length(if show_search { 2 } else { 0 }),
        Constraint::Min(1),
    ])
    .areas(inner);
    if show_search {
        let style = if app.searching { bold() } else { Style::new() };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("Search: ", style),
                Span::raw(app.search.clone()),
            ])),
            search_area,
        );
        if app.searching {
            let x = search_area.x + 8 + app.search.chars().count() as u16;
            f.set_cursor_position((x.min(search_area.right() - 1), search_area.y));
        }
    }

    match &app.users {
        Load::Loading => placeholder(
            f,
            table_area,
            Block::new(),
            vec![Line::raw("Loading users…")],
        ),
        Load::Failed(e) => placeholder(f, table_area, Block::new(), failed("users", e)),
        Load::Ready(rows) if rows.is_empty() => {
            let msg = if app.search.is_empty() {
                "No users yet. Press n to create the first one.".to_string()
            } else {
                format!(
                    "No user matches \"{}\". Press Esc to clear the search.",
                    app.search
                )
            };
            placeholder(f, table_area, Block::new(), vec![Line::raw(msg)]);
        }
        Load::Ready(rows) => {
            let narrow = table_area.width < 90;
            let header: Vec<&str> = if narrow {
                vec!["Email", "Roles", "Status"]
            } else {
                vec!["Email", "Name", "Roles", "Status", "Created"]
            };
            let body = rows.iter().map(|u| {
                let status = Cell::from(u.status()).style(match u.status() {
                    "active" => Style::new().fg(Color::Green),
                    "deleted" => Style::new(),
                    _ => Style::new().fg(Color::Yellow),
                });
                let roles = u.roles.join(", ");
                if narrow {
                    Row::new(vec![Cell::from(u.email.clone()), Cell::from(roles), status])
                } else {
                    Row::new(vec![
                        Cell::from(u.email.clone()),
                        Cell::from(u.name.clone()),
                        Cell::from(roles),
                        status,
                        Cell::from(date(u.created)),
                    ])
                }
            });
            let widths: Vec<Constraint> = if narrow {
                vec![
                    Constraint::Fill(1),
                    Constraint::Length(20),
                    Constraint::Length(9),
                ]
            } else {
                vec![
                    Constraint::Fill(3),
                    Constraint::Fill(2),
                    Constraint::Length(20),
                    Constraint::Length(9),
                    Constraint::Length(10),
                ]
            };
            let table = Table::new(body, widths)
                .header(Row::new(header).style(bold()))
                .row_highlight_style(selected())
                .highlight_symbol("› ");
            f.render_stateful_widget(table, table_area, &mut app.user_sel);
        }
    }

    if let Some(d) = detail_area {
        draw_user_detail(f, app.selected_user(), d);
    }
}

fn draw_user_detail(f: &mut Frame, u: Option<&UserRow>, area: Rect) {
    let Some(u) = u else {
        f.render_widget(Block::bordered().title(" Details "), area);
        return;
    };
    let row = |k: &'static str, v: String| {
        Line::from(vec![Span::raw(format!("{k:<10}")), Span::styled(v, bold())])
    };
    let roles = if u.roles.is_empty() {
        "none".to_string()
    } else {
        u.roles.join(", ")
    };
    let lines = vec![
        row("Name", u.name.clone()),
        row("Roles", roles),
        row("Status", u.status().into()),
        row("Verified", if u.verified { "yes" } else { "no" }.into()),
        row("Created", date(u.created)),
        Line::raw(""),
        Line::raw("ID"),
        Line::styled(u.id.to_string(), bold()),
    ];
    f.render_widget(
        Paragraph::new(lines)
            .block(Block::bordered().title(Span::styled(format!(" {} ", u.email), bold())))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_addons(f: &mut Frame, app: &mut App, area: Rect) {
    let n = app.addons.ready().map_or(0, Vec::len);
    let block = Block::bordered().title(Span::styled(format!(" Installed addons: {n} "), bold()));
    match &app.addons {
        Load::Loading => placeholder(f, area, block, vec![Line::raw("Loading addons…")]),
        Load::Failed(e) => placeholder(f, area, block, failed("addons", e)),
        Load::Ready(rows) if rows.is_empty() => placeholder(
            f,
            area,
            block,
            vec![Line::raw(
                "No addons installed. Install one from the admin panel, or with `addons install` in the server console.",
            )],
        ),
        Load::Ready(rows) => {
            let body = rows.iter().map(|a| {
                Row::new(vec![
                    Cell::from(a.id.clone()),
                    Cell::from(a.kind.clone()),
                    Cell::from(a.engine.clone()),
                    Cell::from(a.version.clone()),
                    Cell::from(if a.enabled { "enabled" } else { "disabled" }).style(
                        if a.enabled {
                            Style::new().fg(Color::Green)
                        } else {
                            Style::new().fg(Color::Yellow)
                        },
                    ),
                ])
            });
            let table = Table::new(
                body,
                [
                    Constraint::Fill(2),
                    Constraint::Fill(1),
                    Constraint::Length(8),
                    Constraint::Length(10),
                    Constraint::Length(9),
                ],
            )
            .header(Row::new(["Addon", "Kind", "Engine", "Version", "Status"]).style(bold()))
            .row_highlight_style(selected())
            .highlight_symbol("› ")
            .block(block);
            f.render_stateful_widget(table, area, &mut app.addon_sel);
        }
    }
}

fn draw_backups(f: &mut Frame, app: &mut App, area: Rect) {
    let n = app.backups.ready().map_or(0, Vec::len);
    let block = Block::bordered().title(Span::styled(format!(" Backups: {n} "), bold()));
    match &app.backups {
        Load::Loading => placeholder(f, area, block, vec![Line::raw("Loading backups…")]),
        Load::Failed(e) => placeholder(f, area, block, failed("backups", e)),
        Load::Ready(rows) if rows.is_empty() => placeholder(
            f,
            area,
            block,
            vec![Line::raw("No backups yet. Press n to create one now.")],
        ),
        Load::Ready(rows) => {
            let body = rows.iter().map(|b| {
                let status = match b.error.as_deref().filter(|e| !e.is_empty()) {
                    Some(e) => Cell::from(format!("{}: {e}", b.status)).style(error()),
                    None => Cell::from(b.status.clone()),
                };
                Row::new(vec![
                    Cell::from(when(b.created_at)),
                    Cell::from(b.file_name.clone()),
                    Cell::from(bytes(b.size_bytes)),
                    status,
                ])
            });
            let table = Table::new(
                body,
                [
                    Constraint::Length(21),
                    Constraint::Fill(2),
                    Constraint::Length(9),
                    Constraint::Fill(1),
                ],
            )
            .header(Row::new(["Created", "File", "Size", "Status"]).style(bold()))
            .row_highlight_style(selected())
            .highlight_symbol("› ")
            .block(block);
            f.render_stateful_widget(table, area, &mut app.backup_sel);
        }
    }
}

fn draw_audit(f: &mut Frame, app: &mut App, area: Rect) {
    let n = app.audit.ready().map_or(0, Vec::len);
    let title = if (n as i64) < app.audit_total {
        format!(" Audit log: newest {n} of {} ", app.audit_total)
    } else {
        format!(" Audit log: {n} ")
    };
    let block = Block::bordered().title(Span::styled(title, bold()));
    match &app.audit {
        Load::Loading => placeholder(f, area, block, vec![Line::raw("Loading the audit log…")]),
        Load::Failed(e) => placeholder(f, area, block, failed("the audit log", e)),
        Load::Ready(rows) if rows.is_empty() => placeholder(
            f,
            area,
            block,
            vec![Line::raw("Nothing has been recorded yet.")],
        ),
        Load::Ready(rows) => {
            let body = rows.iter().map(|e| {
                Row::new(vec![
                    when(e.created_at),
                    e.actor_email.clone().unwrap_or_else(|| "system".into()),
                    e.action.clone(),
                    e.target.clone().unwrap_or_default(),
                ])
            });
            let table = Table::new(
                body,
                [
                    Constraint::Length(21),
                    Constraint::Fill(2),
                    Constraint::Fill(2),
                    Constraint::Fill(2),
                ],
            )
            .header(Row::new(["When", "Actor", "Action", "Target"]).style(bold()))
            .row_highlight_style(selected())
            .highlight_symbol("› ")
            .block(block);
            f.render_stateful_widget(table, area, &mut app.audit_sel);
        }
    }
}

fn draw_settings(f: &mut Frame, app: &mut App, area: Rect) {
    let n = app.settings.ready().map_or(0, Vec::len);
    let keys_block = Block::bordered()
        .title(Span::styled(format!(" Settings: {n} "), bold()))
        .border_style(if app.in_fields {
            Style::new()
        } else {
            Style::new().fg(Color::Green)
        });
    match &app.settings {
        Load::Loading => {
            return placeholder(f, area, keys_block, vec![Line::raw("Loading settings…")])
        }
        Load::Failed(e) => return placeholder(f, area, keys_block, failed("settings", e)),
        Load::Ready(rows) if rows.is_empty() => {
            return placeholder(
                f,
                area,
                keys_block,
                vec![Line::raw(
                    "No settings are stored yet. They appear here once saved in the admin panel or with `pelty settings set`.",
                )],
            )
        }
        Load::Ready(_) => {}
    }
    let keys_w = (area.width / 3).clamp(24, 40);
    let [left, right] =
        Layout::horizontal([Constraint::Length(keys_w), Constraint::Min(20)]).areas(area);
    let names: Vec<Row> = app
        .settings
        .ready()
        .map(|rows| rows.iter().map(|(k, _)| Row::new([k.clone()])).collect())
        .unwrap_or_default();
    let list = Table::new(names, [Constraint::Fill(1)])
        .row_highlight_style(if app.in_fields { bold() } else { selected() })
        .highlight_symbol("› ")
        .block(keys_block);
    f.render_stateful_widget(list, left, &mut app.setting_sel);

    let key = app
        .setting_sel
        .selected()
        .and_then(|i| app.settings.ready()?.get(i))
        .map(|(k, _)| k.clone())
        .unwrap_or_default();
    let fields = app.setting_fields();
    let fields_block = Block::bordered()
        .title(Span::styled(format!(" {key} "), bold()))
        .border_style(if app.in_fields {
            Style::new().fg(Color::Green)
        } else {
            Style::new()
        });
    if fields.is_empty() {
        return placeholder(
            f,
            right,
            fields_block,
            vec![Line::raw("This setting is empty.")],
        );
    }
    let body = fields.iter().map(|fld| {
        let value = if fld.secret() {
            Cell::from("hidden (credential)").style(Style::new().add_modifier(Modifier::ITALIC))
        } else {
            match &fld.value {
                serde_json::Value::String(t) if t.is_empty() => {
                    Cell::from("empty").style(Style::new().add_modifier(Modifier::ITALIC))
                }
                serde_json::Value::String(t) => Cell::from(t.clone()),
                serde_json::Value::Bool(true) => {
                    Cell::from("true").style(Style::new().fg(Color::Green))
                }
                serde_json::Value::Bool(false) => {
                    Cell::from("false").style(Style::new().fg(Color::Yellow))
                }
                other => Cell::from(other.to_string()),
            }
        };
        Row::new(vec![Cell::from(fld.label()), value])
    });
    let label_w = fields
        .iter()
        .map(|x| x.label().chars().count() as u16)
        .max()
        .unwrap_or(10)
        .clamp(10, right.width / 2);
    let table = Table::new(body, [Constraint::Length(label_w + 1), Constraint::Fill(1)])
        .header(Row::new(["Field", "Value"]).style(bold()))
        .row_highlight_style(if app.in_fields {
            selected()
        } else {
            Style::new()
        })
        .highlight_symbol(if app.in_fields { "› " } else { "  " })
        .block(fields_block);
    f.render_stateful_widget(table, right, &mut app.field_sel);
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let line = if let Some(b) = app.busy {
        Line::styled(format!(" … {b}"), bold())
    } else {
        match &app.flash {
            Some((FlashKind::Ok, m)) => {
                Line::from(vec![Span::styled(" ✔ ", accent()), Span::raw(m.clone())])
            }
            Some((FlashKind::Err, m)) => Line::styled(format!(" ✘ {m}"), error()),
            None => Line::raw(""),
        }
    };
    f.render_widget(Paragraph::new(line), area);
}

fn key_hints(app: &App) -> Line<'static> {
    let pairs: Vec<(&str, &str)> = match &app.modal {
        Some(Modal::Form(_)) => vec![("Tab", "next field"), ("Enter", "save"), ("Esc", "cancel")],
        Some(Modal::Roles { .. }) => vec![
            ("↑↓", "move"),
            ("Space", "toggle"),
            ("Enter", "save"),
            ("Esc", "cancel"),
        ],
        Some(Modal::Confirm { typed: Some(_), .. }) => {
            vec![("Enter", "confirm"), ("Esc", "cancel")]
        }
        Some(Modal::Confirm { .. }) => vec![("y", "yes"), ("n", "no")],
        Some(Modal::Notice { .. }) => vec![("Enter", "close")],
        None if app.searching => vec![("Enter", "done"), ("Esc", "clear")],
        None => {
            let mut v = match app.tab {
                Tab::Users => vec![
                    ("n", "new"),
                    ("e", "name"),
                    ("r", "roles"),
                    ("a", "enable/disable"),
                    ("p", "password"),
                    ("v", "verify"),
                    ("u", "unlock"),
                    ("d", "delete"),
                    ("/", "search"),
                ],
                Tab::Addons => vec![("Enter", "enable/disable")],
                Tab::Backups => vec![("n", "new backup"), ("d", "delete")],
                Tab::Audit => vec![("Enter", "details")],
                Tab::Settings if app.in_fields => vec![
                    ("Enter", "edit (true/false flips)"),
                    ("←/Esc", "back to keys"),
                ],
                Tab::Settings => vec![("Enter/→", "open")],
            };
            v.extend([("Tab", "next view"), ("Ctrl+R", "reload"), ("q", "quit")]);
            v
        }
    };
    let mut spans = vec![Span::raw(" ")];
    for (k, label) in pairs {
        spans.push(Span::styled(k.to_string(), bold()));
        spans.push(Span::raw(format!(" {label}   ")));
    }
    Line::from(spans)
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

/// Word wrap to `width` columns, keeping leading indentation and empty lines,
/// so popups know their exact height and where the input row lands.
fn wrap_text(s: &str, width: usize) -> Vec<String> {
    if s.trim().is_empty() {
        return vec![String::new()];
    }
    let indent: String = s.chars().take_while(|c| *c == ' ').collect();
    let mut out = Vec::new();
    let mut cur = indent.clone();
    for word in s.split_whitespace() {
        let len = cur.chars().count();
        let wl = word.chars().count();
        if len > indent.len() && len + 1 + wl > width {
            out.push(std::mem::replace(&mut cur, indent.clone()));
        }
        if cur.chars().count() > indent.len() {
            cur.push(' ');
        }
        // A word longer than the line is split hard.
        let mut rest: Vec<char> = word.chars().collect();
        while cur.chars().count() + rest.len() > width && width > indent.len() + 1 {
            let room = width - cur.chars().count();
            if room == 0 {
                out.push(std::mem::replace(&mut cur, indent.clone()));
                continue;
            }
            cur.extend(rest.drain(..room));
            out.push(std::mem::replace(&mut cur, indent.clone()));
        }
        cur.extend(rest);
    }
    if cur.chars().count() > indent.len() {
        out.push(cur);
    }
    out
}

fn modal_block(title: &str) -> Block<'_> {
    Block::bordered()
        .border_style(Style::new().fg(Color::Green))
        .title(Line::from(vec![
            Span::styled(" ◆ ", accent()),
            Span::styled(format!("{title} "), bold()),
        ]))
}

fn draw_modal(f: &mut Frame, app: &App, area: Rect) {
    let Some(modal) = &app.modal else { return };
    match modal {
        Modal::Form(form) => {
            let label_w = form.fields.iter().map(|x| x.label.len()).max().unwrap_or(0) + 3;
            let mut lines = Vec::new();
            let mut cursor = None;
            for (i, fld) in form.fields.iter().enumerate() {
                let focused = i == form.focus;
                let shown = if fld.choices.is_some() {
                    format!("‹ {} ›", fld.value)
                } else if fld.secret {
                    "•".repeat(fld.value.chars().count())
                } else {
                    fld.value.clone()
                };
                let marker = if focused { "› " } else { "  " };
                let label = format!("{marker}{:<w$}", fld.label, w = label_w - 2);
                if focused && fld.choices.is_none() {
                    cursor = Some(((label_w + shown.chars().count()) as u16, lines.len() as u16));
                }
                let style = if focused { bold() } else { Style::new() };
                lines.push(Line::from(vec![
                    Span::styled(label, style),
                    Span::styled(shown, style),
                ]));
                if focused && !fld.hint.is_empty() {
                    lines.push(Line::styled(
                        format!("{:w$}{}", "", fld.hint, w = label_w),
                        Style::new().add_modifier(Modifier::ITALIC),
                    ));
                }
            }
            if let Some(e) = &form.error {
                lines.push(Line::raw(""));
                lines.push(Line::styled(format!("✘ {e}"), error()));
            }
            let r = centered(area, 68, lines.len() as u16 + 4);
            f.render_widget(Clear, r);
            let title = form.title();
            let block = modal_block(&title).padding(ratatui::widgets::Padding::top(1));
            let inner = block.inner(r);
            f.render_widget(Paragraph::new(lines).block(block), r);
            if let Some((x, y)) = cursor {
                f.set_cursor_position((
                    (inner.x + x).min(inner.right().saturating_sub(1)),
                    inner.y + y,
                ));
            }
        }
        Modal::Roles {
            email,
            picks,
            focus,
            ..
        } => {
            let mut lines = vec![
                Line::raw("Space ticks a role. A user needs at least one."),
                Line::raw(""),
            ];
            for (i, r) in ROLES.iter().enumerate() {
                let mark = if picks[i] { "[x]" } else { "[ ]" };
                let marker = if i == *focus { "› " } else { "  " };
                let style = if i == *focus { bold() } else { Style::new() };
                lines.push(Line::styled(format!("{marker}{mark} {r}"), style));
            }
            let r = centered(area, 60, lines.len() as u16 + 2);
            f.render_widget(Clear, r);
            f.render_widget(
                Paragraph::new(lines).block(modal_block(&format!("Roles for {email}"))),
                r,
            );
        }
        Modal::Confirm {
            title, body, typed, ..
        } => {
            let w = 72u16.min(area.width.saturating_sub(2));
            let text_w = usize::from(w.saturating_sub(2)).max(10);
            let mut lines: Vec<Line> = body
                .iter()
                .flat_map(|l| wrap_text(l, text_w))
                .map(Line::raw)
                .collect();
            let mut cursor = None;
            if let Some((want, got)) = typed {
                lines.push(Line::raw(""));
                lines.extend(
                    wrap_text(&format!("Type {want} to confirm:"), text_w)
                        .into_iter()
                        .map(Line::raw),
                );
                cursor = Some((got.chars().count() as u16 + 2, lines.len() as u16));
                lines.push(Line::from(vec![
                    Span::raw("› "),
                    Span::styled(got.clone(), bold()),
                ]));
                if !got.is_empty() && got.trim() != want.as_str() {
                    lines.push(Line::raw("Does not match yet."));
                }
            }
            let r = centered(area, w, lines.len() as u16 + 2);
            f.render_widget(Clear, r);
            let block = modal_block(title);
            let inner = block.inner(r);
            f.render_widget(Paragraph::new(lines).block(block), r);
            if let Some((x, y)) = cursor {
                f.set_cursor_position((
                    (inner.x + x).min(inner.right().saturating_sub(1)),
                    inner.y + y,
                ));
            }
        }
        Modal::Notice { title, lines } => {
            let w = 76u16.min(area.width.saturating_sub(2));
            let text_w = usize::from(w.saturating_sub(2)).max(10);
            let text: Vec<Line> = lines
                .iter()
                .flat_map(|l| wrap_text(l, text_w))
                .map(Line::raw)
                .collect();
            let r = centered(area, w, text.len() as u16 + 2);
            f.render_widget(Clear, r);
            f.render_widget(Paragraph::new(text).block(modal_block(title)), r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{App, Load, Tab};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use uuid::Uuid;

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, app)).unwrap();
        let buf = t.backend().buffer().clone();
        let mut s = String::new();
        for y in 0..h {
            for x in 0..w {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    fn user() -> UserRow {
        UserRow {
            id: Uuid::nil(),
            email: "ana@example.test".into(),
            name: "Ana".into(),
            active: true,
            verified: true,
            locked: false,
            roles: vec!["admin".into()],
            created: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn states_render() {
        let mut app = App::new();
        assert!(screen(&mut app, 120, 30).contains("Loading users"));
        app.users = Load::Failed("connection refused".into());
        let s = screen(&mut app, 120, 30);
        assert!(s.contains("Could not load users") && s.contains("Ctrl+R"));
        app.users = Load::Ready(vec![]);
        assert!(screen(&mut app, 120, 30).contains("No users yet"));
        app.users = Load::Ready(vec![user()]);
        app.users_total = 1;
        app.clamp(Tab::Users);
        let s = screen(&mut app, 120, 30);
        assert!(s.contains("ana@example.test") && s.contains("Verified"));
        // Narrow: no details pane, still the email.
        let s = screen(&mut app, 70, 20);
        assert!(s.contains("ana@example.test") && !s.contains("Verified"));
        assert!(screen(&mut app, 40, 10).contains("at least"));
        let s = screen(&mut app, 100, 24);
        assert!(s.contains("q quit") && s.contains("n new"), "{s}");
    }

    #[test]
    fn other_tabs_render_empty_states() {
        let mut app = App::new();
        for (tab, text) in [
            (Tab::Addons, "No addons installed"),
            (Tab::Backups, "No backups yet"),
            (Tab::Audit, "Nothing has been recorded"),
            (Tab::Settings, "No settings are stored yet"),
        ] {
            app.tab = tab;
            app.addons = Load::Ready(vec![]);
            app.backups = Load::Ready(vec![]);
            app.audit = Load::Ready(vec![]);
            app.settings = Load::Ready(vec![]);
            assert!(screen(&mut app, 120, 30).contains(text), "{tab:?}");
        }
    }

    #[test]
    fn wrap_text_is_exact() {
        assert_eq!(wrap_text("", 10), vec![""]);
        assert_eq!(wrap_text("aa bb cc", 5), vec!["aa bb", "cc"]);
        assert_eq!(wrap_text("    {\"a\": 1}", 40), vec!["    {\"a\": 1}"]);
        assert_eq!(wrap_text("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        for l in wrap_text(
            "The account and its customer details are anonymised, and its sign-ins are removed.",
            30,
        ) {
            assert!(l.chars().count() <= 30, "{l}");
        }
    }

    #[test]
    fn modal_renders_over_list() {
        let mut app = App::new();
        app.users = Load::Ready(vec![user()]);
        app.clamp(Tab::Users);
        app.on_key(ratatui::crossterm::event::KeyEvent::new(
            ratatui::crossterm::event::KeyCode::Char('n'),
            ratatui::crossterm::event::KeyModifiers::NONE,
        ));
        let s = screen(&mut app, 120, 30);
        assert!(s.contains("New user") && s.contains("Password") && s.contains("Esc cancel"));
    }
}
