// Settings, MCP servers: the servers Claude and Codex have for every project, with a form that
// adds one to either or both and a delete on each row. The engine reads the lists and runs each
// agent's own `mcp add` and `mcp remove` (engine/src/mcp.rs).

use std::collections::HashMap;

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Div, Entity, Focusable, FontWeight, IntoElement,
    Render, Subscription, Window, div, prelude::*,
};
use hyprspace_proto::mcp::{McpCommand, McpEvent, McpServer};
use hyprspace_proto::{Agent, Client, Command};
use hyprspace_theme::MONO;

use crate::assets::icon;
use crate::input::{InputEvent, TextInput};
use crate::root::Root;
use crate::zoom::px;
use crate::{colors, widgets};

const AGENTS: [Agent; 2] = [Agent::Claude, Agent::Codex];

pub struct Mcp {
    client: Client,
    servers: HashMap<Agent, Result<Vec<McpServer>, String>>,
    asked: bool,
    name: Entity<TextInput>,
    target: Entity<TextInput>,
    /// Which agents the form adds to.
    to: Vec<Agent>,
    /// Adds and removes still out.
    busy: usize,
    error: Option<String>,
    /// The row whose delete was clicked once; the second click deletes.
    confirm: Option<(Agent, String)>,
    _subs: Vec<Subscription>,
}

impl Mcp {
    pub fn new(client: Client, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextInput::new("Name", false, cx));
        let target =
            cx.new(|cx| TextInput::new("Command, or a link to a remote server", false, cx));
        let on_input =
            |m: &mut Self, _: Entity<TextInput>, e: &InputEvent, cx: &mut Context<Self>| match e {
                InputEvent::Submit => m.add(cx),
                InputEvent::Changed => {
                    m.error = None;
                    cx.notify();
                }
                _ => {}
            };
        let subs = vec![
            cx.subscribe(&name, on_input),
            cx.subscribe(&target, on_input),
        ];
        Self {
            client,
            servers: HashMap::new(),
            asked: false,
            name,
            target,
            to: AGENTS.to_vec(),
            busy: 0,
            error: None,
            confirm: None,
            _subs: subs,
        }
    }

    /// Reads the lists the first time the page shows.
    pub fn show(&mut self) {
        if !self.asked {
            self.asked = true;
            self.client.send(Command::Mcp(McpCommand::List));
        }
    }

    pub fn event(&mut self, e: McpEvent, cx: &mut Context<Self>) {
        match e {
            McpEvent::Servers { agent, servers } => {
                self.servers.insert(agent, servers);
            }
            McpEvent::Done { error } => {
                self.busy = self.busy.saturating_sub(1);
                if error.is_some() {
                    self.error = error;
                } else if self.busy == 0 && self.error.is_none() {
                    self.name.update(cx, |i, cx| i.set_text("", cx));
                    self.target.update(cx, |i, cx| i.set_text("", cx));
                }
            }
        }
        cx.notify();
    }

    fn ready(&self, cx: &Context<Self>) -> bool {
        self.busy == 0
            && !self.to.is_empty()
            && !self.name.read(cx).text().trim().is_empty()
            && !self.target.read(cx).text().trim().is_empty()
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let name = self.name.read(cx).text().trim().to_string();
        let target = self.target.read(cx).text().trim().to_string();
        self.error = None;
        self.confirm = None;
        for &agent in &self.to {
            self.busy += 1;
            self.client.send(Command::Mcp(McpCommand::Add {
                agent,
                name: name.clone(),
                target: target.clone(),
            }));
        }
        cx.notify();
    }

    fn remove(&mut self, agent: Agent, name: &str, cx: &mut Context<Self>) {
        let key = (agent, name.to_string());
        if self.confirm.as_ref() != Some(&key) {
            self.confirm = Some(key);
            cx.notify();
            return;
        }
        self.confirm = None;
        self.error = None;
        self.busy += 1;
        self.client.send(Command::Mcp(McpCommand::Remove {
            agent,
            name: name.to_string(),
        }));
        cx.notify();
    }

    fn toggle(&mut self, agent: Agent, cx: &mut Context<Self>) {
        match self.to.iter().position(|a| *a == agent) {
            Some(at) => {
                self.to.remove(at);
            }
            None => self.to.push(agent),
        }
        cx.notify();
    }
}

fn label(text: &str) -> Div {
    div()
        .text_size(px(13.))
        .text_color(colors::text3())
        .child(text.to_string())
}

fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(12.))
        .bg(colors::ink(0.035))
}

fn note(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .p(px(16.))
        .text_size(px(13.))
        .text_color(colors::text3())
        .child(text.into())
}

impl Mcp {
    fn form(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let frame = |id: &'static str, input: &Entity<TextInput>, cx: &mut Context<Self>| {
            let focus = input.read(cx).focus_handle(cx);
            let on = focus.is_focused(window);
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(32.))
                .px(px(10.))
                .rounded(px(6.))
                .border_1()
                .border_color(if on {
                    colors::accent()
                } else {
                    colors::border1()
                })
                .bg(colors::bg())
                .text_size(px(13.))
                .cursor_text()
                .on_click(move |_, window, cx| window.focus(&focus, cx))
                .child(div().flex_1().min_w_0().child(input.clone()))
        };
        let ready = self.ready(cx);
        let to = widgets::segments()
            .gap(px(6.))
            .children(AGENTS.into_iter().enumerate().map(|(i, a)| {
                widgets::segment(("mcp-to", i), None, a.name(), self.to.contains(&a), false)
                    .on_click(cx.listener(move |m, _: &ClickEvent, _, cx| m.toggle(a, cx)))
            }));
        let go = widgets::primary(
            "mcp-add",
            if self.busy > 0 {
                "Working"
            } else {
                "Add server"
            },
        )
        .h(px(30.))
        .when(!ready, |d| d.opacity(0.5).cursor_default())
        .when(ready, |d| {
            d.on_click(cx.listener(|m, _: &ClickEvent, _, cx| m.add(cx)))
        });
        card()
            .gap(px(10.))
            .p(px(16.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(frame("mcp-name", &self.name, cx).w(px(180.)).flex_none())
                    .child(
                        frame("mcp-target", &self.target, cx)
                            .flex_1()
                            .min_w_0()
                            .font_family(MONO)
                            .text_size(px(12.)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(label("Add to"))
                    .child(to)
                    .child(div().flex_1())
                    .child(go),
            )
            .children(self.error.clone().map(|e| {
                div()
                    .text_size(px(12.))
                    .text_color(colors::error())
                    .child(e)
            }))
            .into_any_element()
    }

    fn row(&self, agent: Agent, i: usize, s: &McpServer, cx: &mut Context<Self>) -> AnyElement {
        let name = s.name.clone();
        let confirming = self.confirm.as_ref() == Some(&(agent, name.clone()));
        let id = (
            if agent == Agent::Claude {
                "mcp-del-claude"
            } else {
                "mcp-del-codex"
            },
            i,
        );
        let delete: AnyElement = if confirming {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(28.))
                .px(px(9.))
                .rounded(px(6.))
                .bg(colors::error().opacity(0.14))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::error())
                .cursor_pointer()
                .child("Remove")
                .on_click(cx.listener(move |m, _: &ClickEvent, _, cx| m.remove(agent, &name, cx)))
                .into_any_element()
        } else {
            widgets::bare_icon_frame(id, widgets::LARGE)
                .hover(|s| s.bg(colors::error().opacity(0.14)))
                .child(
                    icon("trash-2", 14., colors::text3())
                        .group_hover("icon-button", |s| s.text_color(colors::text1())),
                )
                .tooltip(widgets::tip("Remove"))
                .on_click(cx.listener(move |m, _: &ClickEvent, _, cx| m.remove(agent, &name, cx)))
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(11.))
            .mx(px(16.))
            .py(px(11.))
            .when(i > 0, |d| d.border_t_1().border_color(colors::border1()))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(30.))
                    .rounded(px(6.))
                    .bg(colors::surface3())
                    .child(icon(
                        if s.remote { "globe" } else { "terminal" },
                        15.,
                        colors::text2(),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::text1())
                            .child(s.name.clone())
                            .when(!s.enabled, |d| {
                                d.child(
                                    div()
                                        .px(px(7.))
                                        .rounded_full()
                                        .bg(colors::ink(0.07))
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(colors::text3())
                                        .child("Off"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_family(MONO)
                            .text_size(px(11.5))
                            .text_color(colors::text3())
                            .child(s.target.clone()),
                    ),
            )
            .child(delete)
            .into_any_element()
    }

    fn section(&self, agent: Agent, cx: &mut Context<Self>) -> AnyElement {
        let body = match self.servers.get(&agent) {
            None => card().child(note("Reading")),
            Some(Err(e)) => card().child(note(e.clone())),
            Some(Ok(all)) if all.is_empty() => card().child(note("None yet.")),
            Some(Ok(all)) => card().children(
                all.iter()
                    .enumerate()
                    .map(|(i, s)| self.row(agent, i, s, cx)),
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().px(px(4.)).child(label(agent.name())))
            .child(body)
            .into_any_element()
    }
}

impl Render for Mcp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .px(px(4.))
                            .child(label("Add a server"))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(colors::text3())
                                    .child("It is added for every project, through the agent's own mcp add. A server that needs keys or headers is added in a terminal."),
                            ),
                    )
                    .child(self.form(window, cx)),
            )
            .children(AGENTS.map(|a| self.section(a, cx)))
    }
}

impl Root {
    pub(crate) fn mcp_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.mcp.update(cx, |m, _| m.show());
        self.mcp.clone().into_any_element()
    }
}
