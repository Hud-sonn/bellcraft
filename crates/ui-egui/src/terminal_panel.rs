//! The Terminal panel: an embedded pseudo-terminal running the person's shell or a
//! command-line AI agent (Claude Code, Codex, OpenCode, Antigravity) inside the app (desktop builds).
//!
//! The programs run in a real PTY from `bellcraft_agent::terminal`; the screen is read from the
//! parsed `vt100` grid and painted cell by cell with the theme's monospace font, and keystrokes
//! are encoded back as terminal input. When the window's agent link is listening and Claude Code
//! is started, BellCraft's own MCP server is registered for that session.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bellcraft_agent::terminal::{self, SpawnOptions, Terminal, TerminalKind};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::a11y::Tip;
use crate::i18n::tr;
use crate::theme::{Tokens, regular, semibold};
use crate::{FigApp, widgets};

/// The tab strip's height.
const HEADER: f32 = 40.0;
/// The terminal's monospace size.
const FONT_SIZE: f32 = 12.5;
/// Padding between the panel's edge and the first cell.
const PAD: f32 = 6.0;
/// The terminal's own background and default foreground, on every theme.
const TERM_BG: Color32 = Color32::from_rgb(0x10, 0x13, 0x18);
const TERM_FG: Color32 = Color32::from_rgb(0xd8, 0xde, 0xe9);

/// The program's name in the UI language.
fn kind_name(kind: TerminalKind) -> &'static str {
    match kind {
        TerminalKind::Shell => tr("Shell"),
        TerminalKind::Claude => tr("Claude Code"),
        TerminalKind::Codex => tr("Codex"),
        TerminalKind::OpenCode => tr("OpenCode"),
        TerminalKind::Antigravity => tr("Antigravity"),
    }
}

/// One open terminal tab.
pub struct Tab {
    pub term: Terminal,
    pub title: String,
    id: u64,
    focus: bool,
    /// The "connect this terminal to BellCraft" hint shows until closed.
    hint: bool,
}

/// The Terminal panel's state, kept on [`FigApp`].
#[derive(Default)]
pub struct State {
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u64,
    /// The "+" program menu is open under this button.
    menu: Option<Rect>,
    /// Why the last terminal could not start.
    error: Option<String>,
}

/// Draw the Terminal panel (the whole left panel while the Terminal tab is chosen).
pub fn panel(app: &mut FigApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let full = ui.max_rect();

    let (head, _) = ui.allocate_exact_size(vec2(full.width(), HEADER), Sense::hover());
    ui.painter().line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0, t.border));

    let plus = Rect::from_center_size(pos2(head.max.x - 20.0, head.center().y), vec2(26.0, 26.0));
    let mut select: Option<usize> = None;
    let mut close: Option<usize> = None;

    if app.terminal.tabs.is_empty() {
        ui.painter().text(pos2(head.min.x + 14.0, head.center().y), Align2::LEFT_CENTER, tr("Terminal"), semibold(13.0), t.text);
    } else {
        let n = app.terminal.tabs.len();
        let avail = (plus.left() - head.left() - 8.0).max(40.0);
        let gap = 2.0;
        let tw = ((avail - gap * (n.saturating_sub(1)) as f32) / n as f32).clamp(52.0, 150.0);
        let mirrored = app.ui.mirrored;
        let mut x = if mirrored { plus.right() } else { head.min.x + 4.0 };
        for i in 0..n {
            let tr_rect = if mirrored {
                x -= tw;
                let r = Rect::from_min_size(pos2(x, head.min.y + 6.0), vec2(tw, HEADER - 12.0));
                x -= gap;
                r
            } else {
                let r = Rect::from_min_size(pos2(x, head.min.y + 6.0), vec2(tw, HEADER - 12.0));
                x += tw + gap;
                r
            };
            let tab = &app.terminal.tabs[i];
            let active = i == app.terminal.active;
            let resp = ui.interact(tr_rect, ui.id().with(("term_tab", tab.id)), Sense::click());
            crate::a11y::tab(&resp, &tab.title, active);
            if active {
                ui.painter().rect_filled(tr_rect, CornerRadius::same(5), t.selected_row);
            } else if resp.hovered() {
                ui.painter().rect_filled(tr_rect, CornerRadius::same(5), t.hover);
            }
            let label = widgets::elide_font(ui, &tab.title, (tr_rect.width() - 30.0).max(0.0), regular(11.5));
            ui.painter().text(
                pos2(tr_rect.min.x + 8.0, tr_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                regular(11.5),
                if active { t.text } else { t.text_secondary },
            );
            let xr = Rect::from_center_size(pos2(tr_rect.max.x - 12.0, tr_rect.center().y), vec2(16.0, 16.0));
            let xresp = ui
                .interact(xr, ui.id().with(("term_close", tab.id)), Sense::click())
                .tip(tr("Close"));
            crate::a11y::button(&xresp, tr("Close"));
            if xresp.hovered() {
                ui.painter().rect_filled(xr, CornerRadius::same(4), t.hover);
            }
            crate::icons::paint(ui.painter(), xr.shrink(4.0), crate::icons::Icon::Close, t.icon_secondary);
            if xresp.clicked() {
                close = Some(i);
            } else if resp.clicked() {
                select = Some(i);
            }
        }
    }

    let presp = ui
        .interact(plus, ui.id().with("term_plus"), Sense::click())
        .tip(tr("New terminal"));
    crate::a11y::menu_button(&presp, tr("New terminal"), app.terminal.menu.is_some());
    if presp.hovered() || app.terminal.menu.is_some() {
        ui.painter().rect_filled(plus, CornerRadius::same(5), t.hover);
    }
    crate::icons::paint(ui.painter(), plus.shrink(5.0), crate::icons::Icon::Plus, t.icon);
    if presp.clicked() {
        app.terminal.menu = if app.terminal.menu.is_some() { None } else { Some(plus) };
    }
    if let Some(i) = select {
        app.terminal.active = i;
        app.terminal.menu = None;
        if let Some(tab) = app.terminal.tabs.get_mut(i) {
            tab.focus = true;
        }
    }
    if let Some(i) = close {
        close_tab(app, i);
    }

    let picked = kind_menu(app, &ctx, &t);
    if let Some(kind) = picked {
        app.terminal.menu = None;
        spawn_tab(app, &ctx, kind);
    }

    let mut rect = ui.available_rect_before_wrap();
    if let Some(msg) = app.terminal.error.clone() {
        let (bar, _) = ui.allocate_exact_size(vec2(rect.width(), 34.0), Sense::hover());
        rect.min.y = bar.max.y;
        ui.painter().rect_filled(bar, 0.0, Color32::from_rgb(0x4a, 0x1d, 0x1d));
        let shown = widgets::elide_font(ui, &msg, (bar.width() - 44.0).max(0.0), regular(11.0));
        ui.painter().text(pos2(bar.min.x + 10.0, bar.center().y), Align2::LEFT_CENTER, shown, regular(11.0), Color32::from_rgb(0xff, 0xd7, 0xd7));
        let xr = Rect::from_center_size(pos2(bar.max.x - 16.0, bar.center().y), vec2(20.0, 20.0));
        let xr_resp = ui.interact(xr, ui.id().with("term_err_close"), Sense::click()).tip(tr("Close"));
        crate::a11y::button(&xr_resp, tr("Close"));
        crate::icons::paint(ui.painter(), xr.shrink(5.0), crate::icons::Icon::Close, Color32::from_rgb(0xff, 0xd7, 0xd7));
        if xr_resp.clicked() {
            app.terminal.error = None;
        }
    }

    if app.terminal.tabs.is_empty() {
        welcome(app, ui, rect, &t, &ctx);
        return;
    }
    if app.terminal.active >= app.terminal.tabs.len() {
        app.terminal.active = app.terminal.tabs.len().saturating_sub(1);
    }
    let active = app.terminal.active;
    if app.terminal.tabs.get(active).is_some_and(|tab| tab.hint) {
        if let Some(dismissed) = connect_hint(app, ui, rect, &t) {
            if let Some(tab) = app.terminal.tabs.get_mut(active) {
                tab.hint = !dismissed;
            }
        }
        rect.min.y = (rect.min.y + HINT_HEIGHT).min(rect.max.y);
    }
    if let Some(tab) = app.terminal.tabs.get_mut(app.terminal.active) {
        draw_terminal(tab, ui, rect);
    }
}

/// Height of the connect hint above a terminal.
const HINT_HEIGHT: f32 = 76.0;

/// The connect hint above a terminal: how to give the shell or agent running in it BellCraft's
/// MCP server, with a Copy button for the command. Returns `Some(true)` when closed, `Some(false)`
/// otherwise (so the caller clears nothing but the hint's own flag).
fn connect_hint(app: &FigApp, ui: &mut egui::Ui, rect: Rect, t: &Tokens) -> Option<bool> {
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), HINT_HEIGHT));
    let ctx = ui.ctx().clone();
    let link_on = app.agents.as_ref().is_some_and(|a| a.status().port.is_some());
    let cmd = mcp_command(app);
    let id = ui.scope_id().with("term_connect_hint");
    ui.painter().rect_filled(bar, 0.0, t.field);
    ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, t.border));

    let close_r = Rect::from_center_size(pos2(bar.max.x - 16.0, bar.min.y + 17.0), vec2(20.0, 20.0));
    let close = ui.interact(close_r, id.with("close"), Sense::click()).tip(tr("Close"));
    crate::a11y::button(&close, tr("Close"));
    if close.hovered() {
        ui.painter().rect_filled(close_r, CornerRadius::same(4), t.hover);
    }
    crate::icons::paint(ui.painter(), close_r.shrink(5.0), crate::icons::Icon::Close, t.icon_secondary);
    if close.clicked() {
        return Some(true);
    }

    ui.painter().text(
        pos2(bar.min.x + 10.0, bar.min.y + 17.0),
        Align2::LEFT_CENTER,
        tr("Connect this terminal to BellCraft"),
        semibold(11.5),
        t.text,
    );
    let body = if link_on {
        tr("Add BellCraft's MCP server to the agent running here so it can see and change your design:")
    } else {
        tr("Turn on “Let AI agents use this window” in Preferences › AI agents, then add BellCraft's MCP server:")
    };
    let bw = widgets::elide_font(ui, body, (bar.width() - 20.0).max(0.0), regular(10.5));
    ui.painter().text(pos2(bar.min.x + 10.0, bar.min.y + 35.0), Align2::LEFT_CENTER, bw, regular(10.5), t.text_secondary);

    let copy_r = Rect::from_min_size(pos2(bar.max.x - 54.0, bar.min.y + 47.0), vec2(44.0, 20.0));
    let copy = ui.interact(copy_r, id.with("copy"), Sense::click()).tip(tr("Copy"));
    crate::a11y::button(&copy, &format!("{} {}", tr("Copy"), tr("MCP command")));
    ui.painter().rect_filled(copy_r, CornerRadius::same(4), if copy.hovered() { t.hover } else { t.selected_row });
    ui.painter().text(copy_r.center(), Align2::CENTER_CENTER, tr("Copy"), regular(10.5), t.text);
    if copy.clicked()
        && let Some(cmd) = cmd.as_deref()
    {
        ctx.copy_text(cmd.to_string());
    }
    if let Some(cmd) = cmd.as_deref() {
        let mono = FontId::new(10.0, egui::FontFamily::Monospace);
        let shown = widgets::elide_font(ui, cmd, (copy_r.left() - bar.min.x - 18.0).max(0.0), mono.clone());
        ui.painter().text(pos2(bar.min.x + 10.0, bar.min.y + 57.0), Align2::LEFT_CENTER, shown, mono, t.accent_text);
    } else {
        let none = tr("BellCraft's CLI or agent folder is not available.");
        let shown = widgets::elide_font(ui, none, (bar.width() - 20.0).max(0.0), regular(10.5));
        ui.painter().text(pos2(bar.min.x + 10.0, bar.min.y + 57.0), Align2::LEFT_CENTER, shown, regular(10.5), t.text_tertiary);
    }
    None
}

/// The "+" menu: one row per program, with the install command when its program is missing.
fn kind_menu(app: &mut FigApp, ctx: &egui::Context, t: &Tokens) -> Option<TerminalKind> {
    let anchor = app.terminal.menu?;
    let kinds = TerminalKind::ALL;
    let flags: Vec<bool> = kinds.iter().map(|k| terminal::available(*k)).collect();
    let w = 236.0;
    let row_h = 34.0;
    let hint_h = 18.0;
    let h = 8.0 + kinds.iter().zip(&flags).map(|(_, ok)| if *ok { row_h } else { row_h + hint_h }).sum::<f32>();
    let screen = ctx.content_rect();
    let x = anchor.left().min(screen.right() - w - 8.0).max(screen.left() + 8.0);
    let y = (anchor.bottom() + 4.0).min(screen.bottom() - h - 8.0);
    let mut chosen = None;
    let mut copy: Option<String> = None;
    let area = egui::Area::new(egui::Id::new("bellcraft_terminal_kinds"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(x, y))
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(crate::theme::MENU_RADIUS), t.menu);
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(crate::theme::MENU_RADIUS),
                Stroke::new(1.0, t.border),
                StrokeKind::Inside,
            );
            let mut yy = rect.min.y + 6.0;
            for (kind, ok) in kinds.iter().zip(&flags) {
                let rh = if *ok { row_h } else { row_h + hint_h };
                let row = Rect::from_min_size(pos2(rect.min.x + 4.0, yy), vec2(w - 8.0, rh - 2.0));
                let resp = ui.interact(row, ui.id().with(("term_kind", kind.label())), Sense::click());
                crate::a11y::menu_item(&resp, kind_name(*kind), "", None);
                crate::a11y::own_focus(&resp);
                if resp.hovered() && *ok {
                    ui.painter().rect_filled(row, CornerRadius::same(5), t.menu_hover);
                }
                let name_color = if *ok { t.menu_text } else { t.text_tertiary };
                ui.painter().text(pos2(row.min.x + 8.0, row.min.y + 13.0), Align2::LEFT_CENTER, kind_name(*kind), regular(12.0), name_color);
                if *ok {
                    if resp.clicked() {
                        chosen = Some(*kind);
                    }
                } else {
                    let cmd = kind.install_command(cfg!(windows));
                    let mono = FontId::new(9.5, egui::FontFamily::Monospace);
                    let shown = widgets::elide_font(ui, cmd, (row.width() - 16.0).max(0.0), mono.clone());
                    ui.painter().text(pos2(row.min.x + 8.0, row.min.y + 29.0), Align2::LEFT_CENTER, shown, mono, t.text_secondary);
                    if resp.clicked() {
                        copy = Some(cmd.to_string());
                    }
                }
                yy += rh;
            }
        });
    let copied = copy.is_some();
    if let Some(cmd) = copy {
        ctx.copy_text(cmd);
    }
    if area.response.clicked_elsewhere() && chosen.is_none() && !copied {
        app.terminal.menu = None;
    }
    chosen
}

/// The panel's empty state: what the terminal is and buttons for the programs installed.
fn welcome(app: &mut FigApp, ui: &mut egui::Ui, rect: Rect, t: &Tokens, ctx: &egui::Context) {
    let rtl = app.ui.mirrored;
    let w = rect.width().min(300.0).max(120.0);
    let x = if rtl { rect.max.x - w - 8.0 } else { rect.min.x + 8.0 };
    let child = Rect::from_min_size(pos2(x, rect.min.y + 12.0), vec2(w, (rect.height() - 24.0).max(0.0)));
    let mut start: Option<TerminalKind> = None;
    let mut copy: Option<String> = None;
    let clip = rect;
    ui.scope_builder(egui::UiBuilder::new().max_rect(child), |ui| {
        ui.set_width(w);
        ui.set_clip_rect(clip);
        ui.vertical(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Terminal")).font(semibold(16.0)).color(t.text));
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr("Run your shell or a command-line AI agent right inside BellCraft."))
                    .font(regular(12.0))
                    .color(t.text_secondary),
            );
            ui.add_space(12.0);
            for kind in TerminalKind::ALL {
                let ok = terminal::available(kind);
                let button = egui::Button::new(RichText::new(kind_name(kind)).font(semibold(12.0)))
                    .fill(t.field)
                    .stroke(Stroke::new(1.0, t.border))
                    .min_size(vec2(w, 32.0));
                if ui.add_enabled(ok, button).clicked() {
                    start = Some(kind);
                }
                if !ok {
                    let cmd = kind.install_command(cfg!(windows));
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(tr("Not installed. Install it with:")).font(regular(10.5)).color(t.text_tertiary));
                        let link = ui.add(
                            egui::Label::new(RichText::new(cmd).font(FontId::new(10.0, egui::FontFamily::Monospace)).color(t.accent_text))
                                .sense(Sense::click()),
                        );
                        let link = link.tip(tr("Copy"));
                        crate::a11y::link(&link, &format!("{} {cmd}", tr("Copy")));
                        if link.clicked() {
                            copy = Some(cmd.to_string());
                        }
                    });
                }
                ui.add_space(8.0);
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr("Terminals start in the open file's folder. AI agents see the same BellCraft tools as the Agent tab when its connection is on."))
                    .font(regular(10.5))
                    .color(t.text_tertiary),
            );
        });
    });
    if let Some(cmd) = copy {
        ctx.copy_text(cmd);
    }
    if let Some(kind) = start {
        spawn_tab(app, ctx, kind);
    }
}

/// Close one tab, killing its program.
fn close_tab(app: &mut FigApp, i: usize) {
    if i >= app.terminal.tabs.len() {
        return;
    }
    app.terminal.tabs.remove(i);
    if app.terminal.active > i || app.terminal.active >= app.terminal.tabs.len() {
        app.terminal.active = app.terminal.active.saturating_sub(1);
    }
    if let Some(tab) = app.terminal.tabs.get_mut(app.terminal.active) {
        tab.focus = true;
    }
}

/// Start a program in a new tab.
fn spawn_tab(app: &mut FigApp, ctx: &egui::Context, kind: TerminalKind) {
    app.terminal.error = None;
    let file = app.session.ds().ok().and_then(|ds| ds.path.clone());
    let args = mcp_args(app, kind);
    let hint = args.is_empty();
    let cwd = file.as_deref().and_then(|f| Path::new(f).parent()).map(Path::to_path_buf);
    let file = file.map(PathBuf::from);
    let wake: Arc<dyn Fn() + Send + Sync> = {
        let ctx = ctx.clone();
        Arc::new(move || ctx.request_repaint())
    };
    let opts = SpawnOptions { kind, args, cwd, file, rows: 24, cols: 80, wake };
    match Terminal::spawn(opts) {
        Ok(term) => {
            app.terminal.next_id = app.terminal.next_id.wrapping_add(1);
            let id = app.terminal.next_id;
            app.terminal.tabs.push(Tab { term, title: kind_name(kind).to_string(), id, focus: true, hint });
            app.terminal.active = app.terminal.tabs.len() - 1;
        }
        Err(e) => app.terminal.error = Some(e),
    }
}

/// The command that registers BellCraft's MCP server for an agent started by hand, shell-quoted.
fn mcp_command(app: &FigApp) -> Option<String> {
    let cli = terminal::cli_binary()?;
    let root = app.agents.as_ref()?.default_folder()?;
    let quote = |s: &str| {
        if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:+@%=".contains(c)) {
            s.to_string()
        } else {
            format!("'{}'", s.replace('\'', "'\\''"))
        }
    };
    let root = quote(&root.to_string_lossy());
    Some(format!("{} mcp --automation-read-root {root} --automation-write-root {root}", quote(&cli.to_string_lossy())))
}

/// The arguments that point Claude Code at BellCraft's own MCP server while the agent link
/// listens for this window. Other programs get the CLI through `BELLCRAFT_CLI` and can register
/// it themselves; the connect hint above the terminal shows the command.
fn mcp_args(app: &FigApp, kind: TerminalKind) -> Vec<String> {
    if kind != TerminalKind::Claude {
        return Vec::new();
    }
    let Some(agents) = app.agents.as_ref() else {
        return Vec::new();
    };
    if agents.status().port.is_none() {
        return Vec::new();
    }
    let Some(cli) = terminal::cli_binary() else {
        return Vec::new();
    };
    let Some(root) = agents.default_folder() else {
        return Vec::new();
    };
    let root_str = root.to_string_lossy().into_owned();
    let cfg = serde_json::json!({
        "mcpServers": {
            "bellcraft": {
                "command": cli.to_string_lossy(),
                "args": ["mcp", "--automation-read-root", root_str, "--automation-write-root", root_str],
            }
        }
    });
    let path: PathBuf = std::env::temp_dir().join(format!("bellcraft-terminal-mcp-{}.json", std::process::id()));
    if std::fs::write(&path, cfg.to_string()).is_err() {
        return Vec::new();
    }
    vec!["--mcp-config".into(), path.to_string_lossy().into_owned()]
}

/// Draw the terminal grid and handle its keyboard and wheel input.
fn draw_terminal(tab: &mut Tab, ui: &mut egui::Ui, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, TERM_BG);
    let font = FontId::new(FONT_SIZE, egui::FontFamily::Monospace);
    let (cw, rh) = ui.ctx().fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    if cw <= 0.5 || rh <= 4.0 {
        return;
    }
    let cols = (((rect.width() - 2.0 * PAD) / cw).floor() as i64).clamp(8, 500) as u16;
    let rows = (((rect.height() - 2.0 * PAD) / rh).floor() as i64).clamp(2, 400) as u16;
    tab.term.resize(rows, cols);

    let id = egui::Id::unique(("bellcraft_terminal", tab.id));
    let response = ui.interact(rect, id, Sense::click());
    if tab.focus {
        ui.memory_mut(|m| m.request_focus(id));
        tab.focus = false;
    }
    if response.clicked() {
        response.request_focus();
    }
    // The grid keeps Tab, Escape and the arrows: egui must not move focus away, and the app's
    // region navigation skips the keys while this widget has the keyboard.
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true },
        );
    });
    crate::a11y::terminal(ui.ctx(), id);
    let focused = response.has_focus();

    if focused {
        let mut out: Vec<u8> = Vec::new();
        let mut copy = false;
        let mut paste = false;
        let app_cursor = tab.term.with_screen(|s| s.application_cursor());
        ui.input_mut(|i| {
            let evs = std::mem::take(&mut i.events);
            let mut keep = Vec::with_capacity(evs.len());
            for ev in evs {
                match &ev {
                    egui::Event::Text(text) => {
                        if i.modifiers.command || (i.modifiers.ctrl && !i.modifiers.alt) {
                            keep.push(ev);
                        } else {
                            out.extend_from_slice(text.as_bytes());
                        }
                    }
                    egui::Event::Paste(text) => out.extend_from_slice(text.as_bytes()),
                    egui::Event::Key { key, pressed: true, modifiers, .. } => {
                        if *key == egui::Key::C && (modifiers.command || (modifiers.ctrl && modifiers.shift)) {
                            copy = true;
                        } else if (*key == egui::Key::V && (modifiers.command || (modifiers.ctrl && modifiers.shift)))
                            || (*key == egui::Key::Insert && modifiers.shift && !modifiers.ctrl && !modifiers.command)
                        {
                            paste = true;
                        } else if let Some(bytes) = key_bytes(*key, *modifiers, app_cursor) {
                            out.extend_from_slice(&bytes);
                        } else {
                            keep.push(ev);
                        }
                    }
                    _ => keep.push(ev),
                }
            }
            i.events = keep;
        });
        if copy {
            ui.ctx().copy_text(tab.term.text());
        }
        if paste {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if !out.is_empty() {
            let _ = tab.term.write(&out);
        }
    }

    if response.hovered() {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy.abs() > 0.5 {
            let lines = (dy / rh).round() as i32;
            if lines != 0 {
                tab.term.scroll(lines);
            }
        }
    }

    let left = rect.min.x + PAD;
    let top = rect.min.y + PAD;
    let mut bgs: Vec<(Rect, Color32)> = Vec::new();
    let mut jobs: Vec<(Pos2, LayoutJob)> = Vec::new();
    let mut cursor: Option<Rect> = None;
    tab.term.with_screen(|s| {
        for row in 0..rows {
            let y = top + row as f32 * rh;
            let mut col = 0u16;
            let mut job = LayoutJob::default();
            while col < cols {
                let Some(first) = s.cell(row, col) else {
                    break;
                };
                if first.is_wide_continuation() {
                    col = col.saturating_add(1);
                    continue;
                }
                let style = cell_style(first);
                let mut text = String::new();
                let start_col = col;
                let mut width_cells = 0u16;
                while col < cols {
                    let Some(cell) = s.cell(row, col) else {
                        col = col.saturating_add(1);
                        continue;
                    };
                    if cell.is_wide_continuation() {
                        col = col.saturating_add(1);
                        continue;
                    }
                    if width_cells > 0 && cell_style(cell) != style {
                        break;
                    }
                    let c = cell.contents();
                    if c.is_empty() {
                        text.push(' ');
                    } else {
                        text.push_str(c);
                    }
                    let w = if cell.is_wide() { 2 } else { 1 };
                    col = col.saturating_add(w);
                    width_cells = width_cells.saturating_add(w);
                }
                if width_cells == 0 {
                    break;
                }
                if let Some(bg) = style.bg {
                    let run = Rect::from_min_size(pos2(left + start_col as f32 * cw, y), vec2(width_cells as f32 * cw, rh));
                    bgs.push((run, bg));
                }
                job.append(
                    &text,
                    0.0,
                    TextFormat {
                        font_id: font.clone(),
                        color: style.fg,
                        italics: style.italic,
                        underline: if style.underline { Stroke::new(1.0, style.fg) } else { Stroke::NONE },
                        ..Default::default()
                    },
                );
            }
            if !job.sections.is_empty() {
                jobs.push((pos2(left, y), job));
            }
        }
        let (cy, cx) = s.cursor_position();
        if !s.hide_cursor() && s.scrollback() == 0 && cy < rows && cx < cols {
            cursor = Some(Rect::from_min_size(pos2(left + cx as f32 * cw, top + cy as f32 * rh), vec2(cw, rh)));
        }
    });

    for (r, c) in bgs {
        painter.rect_filled(r, 0.0, c);
    }
    if let Some(c) = cursor {
        painter.rect_filled(c, 0.0, Color32::from_rgba_unmultiplied(0xd8, 0xde, 0xe9, 140));
    }
    for (p, job) in jobs {
        let galley = painter.layout_job(job);
        painter.galley(p, galley, TERM_FG);
    }
    if let Some(note) = tab.term.exit_note() {
        let r = Rect::from_min_size(pos2(rect.min.x + PAD, rect.max.y - rh - 3.0), vec2((rect.width() - 2.0 * PAD).max(0.0), rh));
        painter.rect_filled(r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(0, 0, 0, 160));
        painter.text(pos2(r.min.x + 6.0, r.center().y), Align2::LEFT_CENTER, note, regular(11.0), TERM_FG);
    }
}

/// A cell's drawing style, compared to group runs of the same look.
#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: Color32,
    bg: Option<Color32>,
    italic: bool,
    underline: bool,
}

fn cell_style(cell: &terminal::vt100::Cell) -> Style {
    let default_fg = TERM_FG;
    let mut fg = ansi(cell.fgcolor()).unwrap_or(default_fg);
    let mut bg = ansi(cell.bgcolor());
    if cell.inverse() {
        let new_fg = bg.unwrap_or(TERM_BG);
        let new_bg = fg;
        fg = new_fg;
        bg = Some(new_bg);
    } else if cell.bold() && matches!(cell.fgcolor(), terminal::vt100::Color::Default) {
        fg = Color32::from_rgb(0xf2, 0xf5, 0xfa);
    }
    Style { fg, bg, italic: cell.italic(), underline: cell.underline() }
}

fn ansi(c: terminal::vt100::Color) -> Option<Color32> {
    match c {
        terminal::vt100::Color::Default => None,
        terminal::vt100::Color::Idx(i) => Some(palette(i)),
        terminal::vt100::Color::Rgb(r, g, b) => Some(Color32::from_rgb(r, g, b)),
    }
}

/// The 256-colour xterm palette.
fn palette(i: u8) -> Color32 {
    const BASE: [u32; 16] = [
        0x1e1e1e, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x8a8a8a, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea,
        0xd670d6, 0x29b8db, 0xffffff,
    ];
    match i {
        0..=15 => {
            let v = BASE[i as usize];
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        16..=231 => {
            let i = i - 16;
            let steps = [0u8, 95, 135, 175, 215, 255];
            Color32::from_rgb(
                steps[(i / 36) as usize],
                steps[((i / 6) % 6) as usize],
                steps[(i % 6) as usize],
            )
        }
        232..=255 => {
            let v = 8 + (i - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

/// Encode a key press as the bytes a terminal program expects, or `None` when the key is not
/// terminal input (so the app's own shortcuts still see it).
fn key_bytes(key: egui::Key, mods: egui::Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    use egui::Key;
    // xterm's modifier parameter: 1 + Shift + 2·Alt + 4·Ctrl.
    let m = 1 + u8::from(mods.shift) + 2 * u8::from(mods.alt) + 4 * u8::from(mods.ctrl);
    let arrow = |final_byte: u8| {
        if m == 1 {
            let mut v = if app_cursor { b"\x1bO".to_vec() } else { b"\x1b[".to_vec() };
            v.push(final_byte);
            v
        } else {
            format!("\x1b[1;{m}{}", final_byte as char).into_bytes()
        }
    };
    let tilde = |n: u8| {
        if m == 1 {
            format!("\x1b[{n}~").into_bytes()
        } else {
            format!("\x1b[{n};{m}~").into_bytes()
        }
    };
    let function = |letter: char| {
        if m == 1 {
            format!("\x1bO{letter}").into_bytes()
        } else {
            format!("\x1b[1;{m}{letter}").into_bytes()
        }
    };
    let mut out: Vec<u8> = match key {
        Key::Enter => vec![b'\r'],
        Key::Backspace => vec![0x7f],
        Key::Tab if mods.shift => b"\x1b[Z".to_vec(),
        Key::Tab => vec![b'\t'],
        Key::Escape => vec![0x1b],
        Key::ArrowUp => arrow(b'A'),
        Key::ArrowDown => arrow(b'B'),
        Key::ArrowRight => arrow(b'C'),
        Key::ArrowLeft => arrow(b'D'),
        Key::Home => arrow(b'H'),
        Key::End => arrow(b'F'),
        Key::Space if mods.ctrl => vec![0],
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        _ => {
            if !mods.ctrl {
                return None;
            }
            let name = key.name();
            if name.len() != 1 {
                return None;
            }
            let b = name.as_bytes()[0].to_ascii_uppercase();
            if !b.is_ascii_uppercase() {
                return None;
            }
            vec![b & 0x1f]
        }
    };
    // Modified cursor and function keys carry Alt in xterm's modifier parameter; the other keys
    // get the Meta prefix.
    let parameterized = matches!(
        key,
        Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown
            | Key::Insert
            | Key::Delete
            | Key::F1
            | Key::F2
            | Key::F3
            | Key::F4
            | Key::F5
            | Key::F6
            | Key::F7
            | Key::F8
            | Key::F9
            | Key::F10
            | Key::F11
            | Key::F12
    );
    if mods.alt && key != Key::Escape && !parameterized {
        out.insert(0, 0x1b);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::key_bytes;
    use egui::{Key, Modifiers};

    #[test]
    fn terminal_keys_cover_escape_tab_and_cursor_modes() {
        assert_eq!(key_bytes(Key::Escape, Modifiers::NONE, false), Some(vec![0x1b]));
        assert_eq!(key_bytes(Key::Tab, Modifiers::SHIFT, false), Some(b"\x1b[Z".to_vec()));
        assert_eq!(key_bytes(Key::ArrowUp, Modifiers::NONE, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes(Key::ArrowUp, Modifiers::NONE, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes(Key::ArrowRight, Modifiers::CTRL, false), Some(b"\x1b[1;5C".to_vec()));
        assert_eq!(key_bytes(Key::ArrowLeft, Modifiers::SHIFT, false), Some(b"\x1b[1;2D".to_vec()));
        assert_eq!(key_bytes(Key::ArrowUp, Modifiers::ALT, false), Some(b"\x1b[1;3A".to_vec()));
        assert_eq!(key_bytes(Key::Delete, Modifiers::CTRL, false), Some(b"\x1b[3;5~".to_vec()));
    }

    #[test]
    fn terminal_keys_cover_function_keys_and_control_codes() {
        assert_eq!(key_bytes(Key::F1, Modifiers::NONE, false), Some(b"\x1bOP".to_vec()));
        assert_eq!(key_bytes(Key::F1, Modifiers::SHIFT, false), Some(b"\x1b[1;2P".to_vec()));
        assert_eq!(key_bytes(Key::F5, Modifiers::NONE, false), Some(b"\x1b[15~".to_vec()));
        assert_eq!(key_bytes(Key::F5, Modifiers::CTRL, false), Some(b"\x1b[15;5~".to_vec()));
        assert_eq!(key_bytes(Key::C, Modifiers::CTRL, false), Some(vec![0x03]));
        assert_eq!(key_bytes(Key::Enter, Modifiers::ALT, false), Some(vec![0x1b, b'\r']));
        assert_eq!(key_bytes(Key::Backspace, Modifiers::ALT, false), Some(vec![0x1b, 0x7f]));
    }
}
