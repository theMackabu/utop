use gpui::{
    Context, Div, FontWeight, ListHorizontalSizingBehavior, MouseButton, SharedString, Stateful, Window, div, prelude::*, px,
    relative, rgb, rgba, uniform_list,
};

use crate::theme::*;
use crate::tools::Tool;
use crate::workspace::*;

const ROW_HEIGHT: f32 = 26.;
const PALETTE_ROW: f32 = 32.;
const ZEN_TAB_HEIGHT: f32 = 34.;

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.persist(cx);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.end_resize()),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .child(self.render_titlebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .when(self.left.open, |el| el.child(self.render_left(cx)))
                    .child(self.render_center(cx))
                    .when(self.right.open, |el| el.child(self.render_right(cx))),
            )
            .when_some(self.zen_current(), |el, graph| {
                el.child(self.render_zen(graph, cx))
            })
            .when(self.interval_menu, |el| el.child(self.render_interval_menu(cx)))
            .when_some(self.dialog, |el, dialog| {
                el.child(self.render_dialog(dialog, cx))
            })
            .when(self.context_menu.is_some(), |el| {
                el.child(self.render_context_menu(cx))
            })
            .when(self.palette.is_some(), |el| {
                el.child(self.render_palette(cx))
            })
    }
}

impl Workspace {
    fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let drag = window_drag;
        let toggle = |id, icon_name, active: bool, command: Command, cx: &mut Context<Self>| {
            icon_button(id, icon_name, active).on_click(cx.listener(move |this, _, _, cx| {
                this.run(command, cx);
                cx.notify();
            }))
        };
        div()
            .h(px(TITLEBAR_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .pr_2()
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                drag(div())
                    .h_full()
                    .pl(px(80.))
                    .pr_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("utop"))
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .child(format!("{} cores", self.snapshot.cores.len())),
                    ),
            )
            .child(toggle("view-tree", "tree", self.tree, Command::ToggleTree, cx))
            .child(toggle("view-graphs", "graph", self.graphs_open, Command::ToggleGraphs, cx))
            .child(drag(div()).flex_1().h_full())
            .child(toggle("dock-left", "dock-left", self.left.open, Command::ToggleLeft, cx))
            .child(toggle(
                "dock-bottom",
                "dock-bottom",
                self.bottom.open,
                Command::ToggleBottom,
                cx,
            ))
            .child(toggle("dock-right", "dock-right", self.right.open, Command::ToggleRight, cx))
            .child(
                div()
                    .id("interval")
                    .ml_2()
                    .px_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|el| el.bg(rgb(ELEVATED)))
                    .font_family(mono())
                    .text_size(px(11.5))
                    .text_color(rgb(MUTED))
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(self.interval_menu, |el| el.bg(rgb(ELEVATED)))
                    .child(format!("every {}", interval_label(self.interval_ix)))
                    .child(icon("chevron-down", MUTED).size(px(11.)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.interval_menu = !this.interval_menu;
                        cx.notify();
                    })),
            )
            .child(toggle(
                "pause",
                if self.paused { "play" } else { "pause" },
                self.paused,
                Command::TogglePause,
                cx,
            ))
    }

    fn render_status_pill(&self) -> impl IntoElement {
        let s = &self.snapshot;
        let pill = div()
            .absolute()
            .bottom(px(5.))
            .right(px(5.))
            .max_w(relative(0.9))
            .h(px(26.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgba(0x2f343ef2))
            .shadow_md()
            .text_size(px(12.))
            .text_color(rgb(MUTED));
        match &self.status {
            Some(status) => pill.child(div().truncate().text_color(rgb(TEXT)).child(status.clone())),
            None => pill
                .child(if self.filter.is_empty() && self.scope == Scope::All {
                    format!("{} processes", s.rows.len())
                } else {
                    {
                        let matching = self.matching;
                        format!("{matching} of {} processes", s.rows.len())
                    }
                })
                .child(div().text_color(rgb(TEXT)).child(format!("{} threads", s.threads)))
                .when(self.paused, |el| {
                    el.child(div().text_color(rgb(YELLOW)).child("Paused"))
                }),
        }
    }

    fn render_interval_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.interval_menu = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(TITLEBAR_HEIGHT - 3.))
                    .right(px(34.))
                    .w(px(150.))
                    .p_1()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(SURFACE))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children((0..INTERVALS_MS.len()).map(|ix| {
                        let current = ix == self.interval_ix;
                        div()
                            .id(("interval-option", ix))
                            .h(px(26.))
                            .px_2()
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|el| el.bg(rgba(SELECTED)))
                            .child(format!("Every {}", interval_label(ix)))
                            .when(current, |el| el.child(icon("check", ACCENT)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.interval_ix = ix;
                                this.interval_menu = false;
                                cx.notify();
                            }))
                    })),
            )
    }

    fn resize_handle(&self, side: Side, cx: &mut Context<Self>) -> Stateful<Div> {
        let handle = div()
            .id(match side {
                Side::Left => "resize-left",
                Side::Right => "resize-right",
                Side::Bottom => "resize-bottom",
                Side::Graphs => "resize-graphs",
            })
            .absolute()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.start_resize(side);
                    cx.stop_propagation();
                }),
            );
        match side {
            Side::Left => handle.top_0().bottom_0().right_0().w(px(5.)).cursor_col_resize(),
            Side::Right => handle.top_0().bottom_0().left_0().w(px(5.)).cursor_col_resize(),
            Side::Graphs => handle.left_0().right_0().bottom_0().h(px(5.)).cursor_row_resize(),
            Side::Bottom => handle.left_0().right_0().top_0().h(px(5.)).cursor_row_resize(),
        }
    }

    fn panel_header(&self, title: &'static str) -> Div {
        div()
            .h(px(32.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(label(title))
    }

    fn render_left(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.snapshot;
        let nav = |id: usize, title: SharedString, value: String, scope: Scope, cx: &mut Context<Self>| {
            let active = self.scope == scope;
            div()
                .id(("nav", id))
                .group(SharedString::from(format!("nav-{id}")))
                .h(px(ROW_HEIGHT))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .cursor_pointer()
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .when(active, |el| el.bg(rgba(SELECTED)))
                .when(!active, |el| el.hover(|el| el.bg(rgba(HOVER))))
                .child(div().flex_1().truncate().child(title))
                .child(mono_text(value).text_size(px(11.)).text_color(rgb(MUTED)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_scope(scope.clone());
                    cx.notify();
                }))
        };
        let c = &self.counts;
        div()
            .relative()
            .w(px(self.left.size))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(SURFACE))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(self.panel_header("Processes"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .py_1()
                    .child(nav(0, "All Processes".into(), c.all.to_string(), Scope::All, cx))
                    .child(nav(1, "My Processes".into(), c.mine.to_string(), Scope::Mine, cx))
                    .child(nav(2, "Applications".into(), c.apps.to_string(), Scope::Apps, cx))
                    .child(nav(3, "System".into(), c.system.to_string(), Scope::System, cx)),
            )
            .child(div().px_3().pt_2().pb_1().child(label("Pinned")))
            .child(
                div()
                    .id("pinned")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .when(self.pinned.is_empty(), |el| {
                        el.child(
                            div()
                                .px_3()
                                .text_color(rgb(MUTED))
                                .text_size(px(12.))
                                .child("Select a process and press ⌘D"),
                        )
                    })
                    .children(self.pinned.iter().enumerate().map(|(i, name)| {
                        let cpu: f32 = s
                            .rows
                            .iter()
                            .filter(|r| r.name == *name)
                            .map(|r| r.cpu)
                            .sum();
                        let unpin = name.clone();
                        let menu_name = name.clone();
                        nav(
                            10 + i,
                            name.clone(),
                            format!("{cpu:.1}"),
                            Scope::Name(name.clone()),
                            cx,
                        )
                        .pr_1()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                this.open_pin_menu(
                                    menu_name.clone(),
                                    event.position,
                                    window.viewport_size(),
                                );
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .id(("unpin", i))
                                .size(px(18.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .rounded_sm()
                                .opacity(0.)
                                .group_hover(SharedString::from(format!("nav-{}", 10 + i)), |style| {
                                    style.opacity(1.)
                                })
                                .hover(|el| el.bg(rgb(BORDER)))
                                .child(icon("close", MUTED).size(px(11.)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.unpin(&unpin);
                                    cx.stop_propagation();
                                    cx.notify();
                                })),
                        )
                    })),
            )
            .child(self.resize_handle(Side::Left, cx))
    }

    fn render_center(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(self.graphs_open, |el| el.child(self.render_graphs(cx)))
            .child(self.render_tabs(cx))
            .child(self.render_header(cx))
            .child(
                div().relative().flex_1().min_h(px(0.)).child(
                    uniform_list(
                        "processes",
                        self.view.len(),
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            range
                                .filter(|&ix| ix < this.view.len())
                                .map(|ix| this.render_row(ix, cx))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.scroll),
                )
                .child(self.render_status_pill()),
            )
            .when(self.bottom.open, |el| el.child(self.render_bottom(cx)))
    }

    fn graph_pane(&self, graph: Graph, zen: bool, cx: &mut Context<Self>) -> Div {
        let s = &self.snapshot;
        let series = |history: &std::collections::VecDeque<f32>| -> Vec<f32> {
            history.iter().copied().collect()
        };
        let plot = || div().flex_1().min_h(px(0.)).min_w(px(0.));

        let (value, detail) = match graph {
            Graph::Cpu => (
                format!("{:.1}%", s.cpu_total),
                format!("load {:.2}  {:.2}  {:.2}", s.load[0], s.load[1], s.load[2]),
            ),
            Graph::Gpu => match &s.gpu {
                Some(gpu) => (
                    format!("{:.0}%", gpu.usage),
                    match gpu.mem_used {
                        Some(used) => format!("{}  {}", gpu.name, bytes(used)),
                        None => gpu.name.to_string(),
                    },
                ),
                None => ("–".into(), String::new()),
            },
            Graph::Memory => (
                bytes(s.mem_used),
                format!("wired {}  swap {}", bytes(s.mem.wired), bytes(s.swap_used)),
            ),
            Graph::Disk => (
                format!("R {}", rate(s.disk_read)),
                format!("W {}", rate(s.disk_write)),
            ),
            Graph::Network => (
                format!("↓ {}", rate(s.net_down)),
                format!("↑ {}", rate(s.net_up)),
            ),
        };

        let pane = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .when(!zen, |el| {
                el.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.open_graph_menu(graph, event.position, window.viewport_size());
                        cx.notify();
                    }),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        if zen {
                            this.close_zen(graph);
                        } else {
                            this.open_zen(graph);
                        }
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(!zen, |el| el.px_3().pt(px(10.)))
                    .child(label(graph.title()))
                    .child(mono_text(value).text_size(px(13.)))
                    .child(
                        div().flex_1().min_w(px(0.)).flex().justify_end().child(
                            mono_text(detail)
                                .min_w(px(0.))
                                .truncate()
                                .text_size(px(11.))
                                .text_color(rgb(MUTED)),
                        ),
                    ),
            );

        let span = HISTORY as u64 * INTERVALS_MS[self.interval_ix] / 1000;
        let span = if span >= 120 {
            format!("{} min ago", span / 60)
        } else {
            format!("{span}s ago")
        };
        let frame = move |content: Div, top: String, mid: String| -> Div {
            if !zen {
                return content;
            }
            let gutter = px(64.);
            let scale = |fraction: f32, text: String| {
                mono_text(text)
                    .absolute()
                    .right_0()
                    .top(relative(fraction))
                    .mt(px(3.))
                    .text_size(px(11.))
                    .text_color(rgb(MUTED))
            };
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h(px(0.))
                        .children([0., 0.25, 0.5, 0.75].map(|fraction| {
                            div()
                                .absolute()
                                .left_0()
                                .right(gutter)
                                .top(relative(fraction))
                                .h(px(1.))
                                .bg(rgb(0x363c46))
                        }))
                        .child(scale(0., top))
                        .child(scale(0.5, mid))
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right(gutter)
                                .top_0()
                                .bottom_0()
                                .flex()
                                .border_b_1()
                                .border_color(rgb(BORDER))
                                .child(content),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .justify_between()
                        .pr(gutter)
                        .font_family(mono())
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(span.clone())
                        .child("now"),
                )
        };
        let percent = || ("100%".to_string(), "50%".to_string());

        match graph {
            Graph::Cpu => {
                let (bar_width, gap) = if zen { (14., 4.) } else { (4., 2.) };
                let cores = div()
                    .h_full()
                    .flex()
                    .items_end()
                    .gap(px(gap))
                    .flex_shrink_0()
                    .children(s.cores.iter().map(|&usage| {
                        div()
                            .w(px(bar_width))
                            .h(relative((usage / 100.).clamp(0.02, 1.)))
                            .rounded_sm()
                            .bg(rgb(if usage >= 80. { YELLOW } else { ACCENT }))
                    }));
                let (top, mid) = percent();
                pane.child(frame(
                    plot()
                        .flex()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(sparkline(series(&self.cpu_history), 100., ACCENT)),
                        )
                        .child(cores),
                    top,
                    mid,
                ))
            }
            Graph::Gpu => {
                let (top, mid) = percent();
                pane.child(frame(
                    plot().child(sparkline(series(&self.gpu_history), 100., RED)),
                    top,
                    mid,
                ))
            }
            Graph::Memory => {
                let total = s.mem_total.max(1) as f32;
                let parts = [
                    ("App", s.mem.app, ACCENT),
                    ("Wired", s.mem.wired, YELLOW),
                    ("Compressed", s.mem.compressed, RED),
                    ("Cached", s.mem.cached, GREEN),
                ];
                let bar = div()
                    .h(px(if zen { 10. } else { 6. }))
                    .when(!zen, |el| el.mx_3())
                    .flex_shrink_0()
                    .flex()
                    .gap(px(1.))
                    .rounded_sm()
                    .overflow_hidden()
                    .bg(rgb(ELEVATED))
                    .children(parts.iter().map(|&(_, amount, color)| {
                        div()
                            .h_full()
                            .w(relative((amount as f32 / total).clamp(0., 1.)))
                            .bg(rgb(color))
                    }));
                let legend = div().flex_shrink_0().flex().flex_wrap().gap_4().children(
                    parts.iter().map(|&(name, amount, color)| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().size(px(8.)).rounded_sm().bg(rgb(color)))
                            .child(div().text_color(rgb(MUTED)).child(name))
                            .child(mono_text(bytes(amount)))
                    }),
                );
                pane.child(bar)
                    .when(zen, |el| el.child(legend))
                    .child(frame(
                        plot().child(sparkline(series(&self.mem_history), 100., GREEN)),
                        bytes(s.mem_total),
                        bytes(s.mem_total / 2),
                    ))
            }
            Graph::Disk | Graph::Network => {
                let (first, second) = if graph == Graph::Disk {
                    (&self.disk_read_history, &self.disk_write_history)
                } else {
                    (&self.net_down_history, &self.net_up_history)
                };
                let (first, second) = (series(first), series(second));
                let max = first
                    .iter()
                    .chain(&second)
                    .fold(64. * 1024., |max: f32, v| max.max(*v));
                pane.child(frame(
                    plot()
                        .relative()
                        .child(sparkline(first, max, YELLOW))
                        .child(div().absolute().inset_0().child(sparkline(second, max, ACCENT))),
                    rate(max),
                    rate(max / 2.),
                ))
            }
        }
    }

    fn graphs(&self) -> impl Iterator<Item = Graph> + '_ {
        let has_gpu = self.snapshot.gpu.is_some();
        Graph::ALL
            .into_iter()
            .filter(move |g| *g != Graph::Gpu || has_gpu)
            .filter(|g| !self.hidden_graphs.contains(g))
    }

    fn render_graphs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut strip = div()
            .relative()
            .h(px(self.graphs_height))
            .flex_shrink_0()
            .flex()
            .border_b_1()
            .border_color(rgb(BORDER));
        for (i, graph) in self.graphs().enumerate() {
            if i > 0 {
                strip = strip.child(div().w(px(1.)).flex_shrink_0().bg(rgb(BORDER)));
            }
            strip = strip.child(self.graph_pane(graph, false, cx));
        }
        strip.child(self.resize_handle(Side::Graphs, cx))
    }

    fn render_zen(&self, graph: Graph, cx: &mut Context<Self>) -> impl IntoElement {
        let remaining: Vec<Graph> = self.graphs().filter(|g| !self.zen.contains(g)).collect();
        let menu_style = |el: Div| {
            el.p_1()
                .flex()
                .flex_col()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(SURFACE))
                .shadow_lg()
        };

let tabs: Vec<_> = self
            .zen
            .iter()
            .enumerate()
            .map(|(ix, &tab)| {
                let active = ix == self.zen_active;
                let group: SharedString = format!("zen-tab-{ix}").into();
                div()
                    .id(("zen-tab", ix))
                    .group(group.clone())
                    .h_full()
                    .flex_shrink_0()
                    .pl(px(14.))
                    .pr(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .border_r_1()
                    .border_color(rgb(BORDER))
                    .when(active, |el| el.bg(rgb(BG)))
                    .when(!active, |el| {
                        el.border_b_1().cursor_pointer().text_color(rgb(MUTED))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_zen(tab);
                        cx.notify();
                    }))
                    .child(tab.title())
                    .child(
                        div()
                            .id(("zen-tab-close", ix))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_sm()
                            .cursor_pointer()
                            .when(!active, |el| {
                                el.opacity(0.)
                                    .group_hover(group.clone(), |style| style.opacity(1.))
                            })
                            .hover(|el| el.bg(rgb(ELEVATED)))
                            .child(icon("close", MUTED).size(px(11.)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_zen(tab);
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    )
            })
            .collect();

        let add = div()
            .relative()
            .child(icon_button("zen-add", "plus", self.zen_menu).on_click(cx.listener(
                |this, _, _, cx| {
                    this.zen_menu = !this.zen_menu;
                    cx.stop_propagation();
                    cx.notify();
                },
            )))
            .when(self.zen_menu, |el| {
                el.child(gpui::deferred(
                    menu_style(div())
                        .absolute()
                        .top(px(28.))
                        .left_0()
                        .w(px(150.))
                        .occlude()
                        .children(remaining.iter().enumerate().map(|(ix, &option)| {
                            div()
                                .id(("zen-add-option", ix))
                                .h(px(26.))
                                .px_2()
                                .flex()
                                .items_center()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|el| el.bg(rgba(SELECTED)))
                                .child(option.title())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_zen(option);
                                    cx.stop_propagation();
                                    cx.notify();
                                }))
                        })),
                ))
            });

        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .px(px(16.))
            .pt(px(TITLEBAR_HEIGHT + 10.))
            .pb(px(16.))
            .bg(rgba(0x14161a99))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.zen_menu {
                        this.zen_menu = false;
                    } else {
                        this.close_all_zen();
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(BG))
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.zen_menu {
                                this.zen_menu = false;
                                cx.notify();
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .h(px(ZEN_TAB_HEIGHT))
                            .flex_shrink_0()
                            .flex()
                            .bg(rgb(SURFACE))
                            .children(tabs)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .px(px(6.))
                                    .border_b_1()
                                    .border_color(rgb(BORDER))
                                    .when(!remaining.is_empty(), |el| el.child(add))
                                    .child(div().flex_1())
                                    .child(icon_button("zen-close-all", "close", false).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.close_all_zen();
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .child(self.graph_pane(graph, true, cx).p_4()),
                    ),
            )
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let scope_name: Option<SharedString> = match &self.scope {
            Scope::All => None,
            Scope::Mine => Some("My Processes".into()),
            Scope::Apps => Some("Applications".into()),
            Scope::System => Some("System".into()),
            Scope::Name(name) => Some(name.clone()),
        };
        let filtering = !self.filter.is_empty();
        div()
            .h(px(32.))
            .flex_shrink_0()
            .flex()
            .bg(rgb(SURFACE))
            .children(Tab::ALL.into_iter().enumerate().map(|(i, tab)| {
                let active = self.tab == tab;
                div()
                    .id(("tab", i))
                    .px_4()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_r_1()
                    .border_color(rgb(BORDER))
                    .when(active, |el| el.bg(rgb(BG)))
                    .when(!active, |el| el.border_b_1().text_color(rgb(MUTED)))
                    .child(tab.title())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_tab(tab);
                        cx.notify();
                    }))
            }))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .px_2()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .when_some(scope_name, |el, name| {
                        el.child(
                            div()
                                .id("scope-chip")
                                .h(px(22.))
                                .px_2()
                                .flex()
                                .items_center()
                                .gap_1()
                                .rounded_sm()
                                .bg(rgba(SELECTED))
                                .cursor_pointer()
                                .child(div().max_w(px(160.)).truncate().child(name))
                                .child(icon("close", MUTED).size(px(11.)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_scope(Scope::All);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .w(px(240.))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(6.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(if filtering { ACCENT } else { BORDER }))
                            .bg(rgb(BG))
                            .child(icon("search", MUTED))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .items_center()
                                    .overflow_hidden()
                                    .when(filtering, |el| {
                                        el.child(self.filter.clone()).child(caret())
                                    })
                                    .when(!filtering, |el| {
                                        el.text_color(rgb(MUTED)).child("Type to filter")
                                    }),
                            )
                            .when(filtering, |el| el.child(kbd("esc"))),
                    ),
            )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px(px(6.))
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(BORDER))
            .text_size(px(11.5))
            .text_color(rgb(MUTED))
            .children(self.tab.columns().iter().enumerate().map(|(i, &column)| {
                let active = self.sort == column;
                let arrow = match (active, self.descending) {
                    (false, _) => "",
                    (true, true) => " ↓",
                    (true, false) => " ↑",
                };
                cell(column)
                    .id(("column", i))
                    .cursor_pointer()
                    .when(active, |el| el.text_color(rgb(TEXT)))
                    .hover(|el| el.text_color(rgb(TEXT)))
                    .child(format!("{}{arrow}", column.title()))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            this.open_column_menu(column, event.position, window.viewport_size());
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_sort(column);
                        cx.notify();
                    }))
            }))
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let view = &self.view[ix];
        let row = &self.snapshot.rows[view.ix];
        let pid = row.pid;
        let selected = self.selected == Some(pid);
        let shown = view.shown;
        let expanded = view.expanded;
        let dim = |el: Div| el.text_color(rgb(MUTED));

        let mut element = div()
            .id(("row", ix))
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .px(px(6.))
            .when(selected, |el| el.bg(rgba(SELECTED)))
            .when(!selected, |el| el.hover(|el| el.bg(rgba(HOVER))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.open_process_menu(pid, event.position, window.viewport_size(), cx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    this.select(Some(pid), cx);
                    if event.click_count == 2 && !this.right.open {
                        this.open_popup(pid, cx);
                    }
                    cx.notify();
                }),
            );

        for &column in self.tab.columns() {
            let content = match column {
                Column::Name => {
                    let kind = if row.app {
                        ACCENT
                    } else if row.system {
                        MUTED
                    } else {
                        GREEN
                    };
                    let disclosure = if view.parent {
                        div()
                            .id(("disclosure", ix))
                            .flex_shrink_0()
                            .cursor_pointer()
                            .child(icon(
                                if view.expanded {
                                    "chevron-down"
                                } else {
                                    "chevron-right"
                                },
                                MUTED,
                            ))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                    if event.modifiers.alt {
                                        this.set_branch(pid, !expanded);
                                    } else {
                                        this.toggle_expanded(pid);
                                    }
                                    cx.notify();
                                }),
                            )
                            .into_any_element()
                    } else {
                        div().w(px(14.)).flex_shrink_0().into_any_element()
                    };
                    cell(column).child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .pl(px(view.depth as f32 * 16.))
                            .when(self.tree, |el| el.child(disclosure))
                            .child(div().size(px(7.)).flex_shrink_0().rounded_sm().bg(rgb(kind)))
                            .child(
                                div()
                                    .truncate()
                                    .when(view.parent, |el| el.font_weight(FontWeight::MEDIUM))
                                    .child(row.name.clone()),
                            ),
                    )
                }
                Column::Cpu if row.restricted && shown.cpu == 0. => {
                    dim(cell(column)).child(mono_text("–"))
                }
                Column::Cpu => percent_cell(column, shown.cpu),
                Column::Gpu => percent_cell(column, shown.gpu),
                Column::Memory if row.restricted && shown.mem == 0 => {
                    dim(cell(column)).child(mono_text("–"))
                }
                Column::Memory => cell(column).child(mono_text(bytes(shown.mem))),
                Column::DiskRead | Column::DiskWrite
                    if row.restricted && shown.disk_read + shown.disk_write == 0. =>
                {
                    dim(cell(column)).child(mono_text("–"))
                }
                Column::DiskRead => cell(column).child(mono_text(rate(shown.disk_read))),
                Column::DiskWrite => cell(column).child(mono_text(rate(shown.disk_write))),
                Column::NetDown => cell(column).child(mono_text(rate(shown.net_down))),
                Column::NetUp => cell(column).child(mono_text(rate(shown.net_up))),
                Column::CpuTime => dim(cell(column)).child(mono_text(cpu_time(row.cpu_time_ms))),
                Column::Threads => dim(cell(column)).child(mono_text(if row.threads == 0 {
                    "–".to_string()
                } else {
                    row.threads.to_string()
                })),
                Column::Pid => dim(cell(column)).child(mono_text(pid.to_string())),
                Column::User => dim(cell(column)).child(row.user.clone()),
            };
            element = element.child(content);
        }
        element
    }

    fn render_bottom(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tool = &self.tool;
        let target: SharedString = match &tool.target {
            Some((pid, name)) => format!("{name} · {pid}").into(),
            None => SharedString::default(),
        };
        let hint: Option<SharedString> = if tool.running {
            Some(
                match tool.tool {
                    Tool::Sample => "Sampling for one second…",
                    _ => "Loading…",
                }
                .into(),
            )
        } else if self.selected.is_none() {
            Some("Select a process.".into())
        } else if tool.lines.is_empty() {
            Some("Press ⌘S or the refresh button to sample the selected process.".into())
        } else {
            None
        };

        div()
            .relative()
            .h(px(self.bottom.size))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .h(px(32.))
                    .flex_shrink_0()
                    .flex()
                    .bg(rgb(SURFACE))
                    .children(Tool::ALL.into_iter().enumerate().map(|(i, t)| {
                        let active = tool.tool == t;
                        div()
                            .id(("tool", i))
                            .px_4()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .border_r_1()
                            .border_color(rgb(BORDER))
                            .when(active, |el| el.bg(rgb(BG)))
                            .when(!active, |el| el.border_b_1().text_color(rgb(MUTED)))
                            .child(t.title())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_tool(t, cx);
                                cx.notify();
                            }))
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_1()
                            .px_2()
                            .border_b_1()
                            .border_color(rgb(BORDER))
                            .child(
                                div()
                                    .truncate()
                                    .pr_1()
                                    .text_size(px(12.))
                                    .text_color(rgb(MUTED))
                                    .child(target),
                            )
                            .child(icon_button("tool-run", "refresh", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.run_tool(cx);
                                    cx.notify();
                                }),
                            ))
                            .child(icon_button("tool-close", "close", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.bottom.open = false;
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(match hint {
                Some(hint) => div()
                    .flex_1()
                    .p_3()
                    .text_color(rgb(MUTED))
                    .child(hint)
                    .into_any_element(),
                None => div()
                    .flex_1()
                    .min_h(px(0.))
                    .py_1()
                    .child(
                        uniform_list(
                            "tool-output",
                            tool.lines.len(),
                            cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                                range
                                    .filter_map(|ix| this.tool.lines.get(ix).cloned())
                                    .map(|line| {
                                        div()
                                            .px_3()
                                            .h(px(18.))
                                            .font_family(mono())
                                            .text_size(px(12.))
                                            .whitespace_nowrap()
                                            .child(line)
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                        .with_width_from_item(Some(tool.widest))
                        .track_scroll(&self.tool_scroll),
                    )
                    .into_any_element(),
            })
            .child(self.resize_handle(Side::Bottom, cx))
    }

    fn render_right(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.selected_row() {
            Some(row) => self.render_inspector(row, false, cx).into_any_element(),
            None => div()
                .p_3()
                .text_color(rgb(MUTED))
                .child("Select a process to inspect it.")
                .into_any_element(),
        };
        div()
            .relative()
            .w(px(self.right.size))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(SURFACE))
            .border_l_1()
            .border_color(rgb(BORDER))
            .child(
                self.panel_header("Inspector")
                    .pr_1()
                    .child(div().flex_1())
                    .child(icon_button("inspector-close", "close", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.right.open = false;
                            cx.notify();
                        }),
                    )),
            )
            .child(body)
            .child(self.resize_handle(Side::Right, cx))
    }

    pub fn render_popup(&self, pid: u32, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.row_by_pid(pid) {
            Some(row) => self.render_inspector(row, true, cx).into_any_element(),
            None => div()
                .p_3()
                .text_color(rgb(MUTED))
                .child("This process has ended.")
                .into_any_element(),
        }
    }

    fn render_inspector(
        &self,
        row: &crate::sampler::ProcRow,
        popup: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let target = row.pid;
        let in_popup = self.popups.get(&target).filter(|_| popup);
        let history = in_popup.map_or(&self.selected_history, |p| &p.history);
        let confirm = match in_popup {
            Some(popup) => popup.confirm,
            None => self.confirm,
        };
        let section = || {
            div()
                .flex()
                .flex_col()
                .px_3()
                .py(px(10.))
                .border_t_1()
                .border_color(rgb(BORDER))
        };
        let pair = |key: &'static str, value: String| {
            div()
                .h(px(22.))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(div().flex_shrink_0().text_color(rgb(MUTED)).child(key))
                .child(mono_text(value).truncate())
        };
        let graph = |title: &'static str, value: String, peak: String, data: Vec<f32>, max: f32, color: u32| {
            section()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(label(title))
                        .child(mono_text(value).text_size(px(13.)))
                        .child(div().flex_1())
                        .child(mono_text(peak).text_size(px(11.)).text_color(rgb(MUTED))),
                )
                .child(div().h(px(44.)).child(sparkline(data, max, color)))
        };
        let link = |id: usize, target: u32, name: SharedString, value: String, cx: &mut Context<Self>| {
            div()
                .id(("link", id))
                .h(px(22.))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .cursor_pointer()
                .hover(|el| el.text_color(rgb(ACCENT)))
                .child(div().truncate().child(name))
                .child(mono_text(value).text_color(rgb(MUTED)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reveal(target, cx);
                    cx.notify();
                }))
        };

        let cpu_max = history.peak_cpu.max(100.);
        let mem_max = history.peak_mem.max(1) as f32 * 1.1;
        let rate_max = |data: &std::collections::VecDeque<f32>| {
            data.iter().fold(64. * 1024., |max: f32, v| max.max(*v)) * 1.1
        };
        let (disk_max, net_max) = (rate_max(&history.disk), rate_max(&history.net));
        let parent = row
            .ppid
            .and_then(|ppid| self.row_by_pid(ppid))
            .map(|p| (p.pid, p.name.clone()));
        let mut children: Vec<_> = self
            .snapshot
            .rows
            .iter()
            .filter(|r| r.ppid == Some(row.pid) && r.pid != row.pid)
            .collect();
        children.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        let pinned = self.is_pinned(&row.name);

        let actions = match confirm {
            Some(signal) => {
                let force = signal == libc::SIGKILL;
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgba(0xd0727788))
                    .bg(rgba(0xd0727722))
                    .child(format!(
                        "{} “{}”?",
                        if force { "Force quit" } else { "Quit" },
                        row.name
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button("confirm", if force { "Force Quit" } else { "Quit" })
                                    .bg(rgb(RED))
                                    .text_color(rgb(BG))
                                    .child(key_hint("↵"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.inspector_confirm(target, popup, true);
                                        cx.notify();
                                    })),
                            )
                            .child(button("cancel", "Cancel").child(key_hint("esc")).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.inspector_confirm(target, popup, false);
                                    cx.notify();
                                }),
                            )),
                    )
            }
            None => {
                let action = |id: &'static str, title: &'static str, command: Command, cx: &mut Context<Self>| {
                    button(id, title).on_click(cx.listener(move |this, _, _, cx| {
                        this.inspector_action(target, popup, command, cx);
                        cx.notify();
                    }))
                };
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(action("quit", "Quit", Command::Quit, cx))
                    .child(
                        action("force-quit", "Force Quit", Command::ForceQuit, cx)
                            .text_color(rgb(RED)),
                    )
                    .children((!popup).then(|| action("sample", "Sample", Command::Sample, cx)))
                    .child(action(
                        "pin",
                        if pinned { "Unpin" } else { "Pin" },
                        Command::TogglePin,
                        cx,
                    ))
            }
        };

        let header = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(row.name.clone()),
                    )
                    .child(mono_text(row.pid.to_string()).text_color(rgb(MUTED))),
            )
            .child(
                mono_text(if row.exe.is_empty() {
                    SharedString::from("path unavailable (owned by another user)")
                } else {
                    row.exe.clone()
                })
                .truncate()
                .text_size(px(11.5))
                .text_color(rgb(MUTED)),
            )
            .child(div().pt_2().child(actions))
            .when(row.restricted, |el| {
                el.child(
                    div()
                        .pt_2()
                        .text_size(px(12.))
                        .text_color(rgb(YELLOW))
                        .child("Owned by another user. CPU, memory, threads and disk figures need root: run utop with sudo to see them."),
                )
            });

        let tab = in_popup.map_or(self.inspector_tab, |p| p.tab);
        let mut tabs = vec![
            (InspectorTab::Info, SharedString::from("Info")),
            (
                InspectorTab::Children,
                format!("Children · {}", children.len()).into(),
            ),
        ];
        if popup {
            tabs.extend(
                Tool::ALL
                    .into_iter()
                    .map(|tool| (InspectorTab::Tool(tool), tool.title().into())),
            );
        }
        let tab_bar = div().flex_shrink_0().px_3().pb_2().flex().child(
            div()
                .flex()
                .gap(px(2.))
                .p(px(2.))
                .rounded(px(7.))
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(BG))
                .children(tabs.into_iter().enumerate().map(|(ix, (kind, title))| {
                    let on = kind == tab;
                    div()
                        .id(("inspector-tab", ix))
                        .h(px(22.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(5.))
                        .cursor_pointer()
                        .text_size(px(12.))
                        .when(on, |el| el.bg(rgb(ELEVATED)))
                        .when(!on, |el| el.text_color(rgb(MUTED)))
                        .child(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_inspector_tab(target, popup, kind, cx);
                            cx.notify();
                        }))
                })),
        );

        let content = match tab {
            InspectorTab::Info => div()
                .id("inspector")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(graph(
                    "CPU",
                    format!("{:.1}%", row.cpu),
                    format!("peak {:.1}%", history.peak_cpu),
                    history.cpu.iter().copied().collect(),
                    cpu_max,
                    ACCENT,
                ))
                .child(graph(
                    "Memory",
                    bytes(row.mem),
                    format!("peak {}", bytes(history.peak_mem)),
                    history.mem.iter().copied().collect(),
                    mem_max,
                    GREEN,
                ))
                .child(graph(
                    "Disk",
                    format!("R {}", rate(row.disk_read)),
                    format!("W {}", rate(row.disk_write)),
                    history.disk.iter().copied().collect(),
                    disk_max,
                    YELLOW,
                ))
                .child(graph(
                    "Network",
                    format!("↓ {}", rate(row.net_down)),
                    format!("↑ {}", rate(row.net_up)),
                    history.net.iter().copied().collect(),
                    net_max,
                    ACCENT,
                ))
                .child(
                    section()
                        .child(pair("User", row.user.to_string()))
                        .child(pair(
                            "Threads",
                            if row.threads == 0 {
                                "–".into()
                            } else {
                                row.threads.to_string()
                            },
                        ))
                        .child(pair("Started", local_time(row.start_time)))
                        .child(pair("CPU time", cpu_time(row.cpu_time_ms)))
                        .child(pair("GPU", format!("{:.1}%", row.gpu))),
                )
                .when_some(parent, |el, (parent_pid, name)| {
                    el.child(
                        section()
                            .child(label("Parent"))
                            .child(link(0, parent_pid, name, parent_pid.to_string(), cx)),
                    )
                })
                .into_any_element(),
            InspectorTab::Children if children.is_empty() => div()
                .flex_1()
                .p_3()
                .border_t_1()
                .border_color(rgb(BORDER))
                .text_color(rgb(MUTED))
                .child("No child processes.")
                .into_any_element(),
            InspectorTab::Children => div()
                .id("inspector-children")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(rgb(BORDER))
                .children(children.iter().take(500).enumerate().map(|(i, child)| {
                    link(
                        1 + i,
                        child.pid,
                        child.name.clone(),
                        format!("{:.1}%", child.cpu),
                        cx,
                    )
                }))
                .into_any_element(),
            InspectorTab::Tool(tool) => {
                let state = in_popup;
                let running = state.is_some_and(|p| p.running);
                let count = state.map_or(0, |p| p.lines.len());
                let toolbar = div()
                    .h(px(28.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_3()
                    .pr_1()
                    .border_t_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(div().flex_1().child(if running {
                        match tool {
                            Tool::Sample => "Sampling for one second…",
                            _ => "Loading…",
                        }
                    } else if tool == Tool::Sample && count == 0 {
                        "Record one second of this process's activity"
                    } else {
                        tool.title()
                    }))
                    .child(if tool == Tool::Sample {
                        button("popup-tool-run", "Sample")
                            .h(px(22.))
                            .text_color(rgb(TEXT))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.run_popup_tool(target, tool, cx);
                                cx.notify();
                            }))
                    } else {
                        icon_button("popup-tool-run", "refresh", false).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.run_popup_tool(target, tool, cx);
                                cx.notify();
                            },
                        ))
                    });
                let list = uniform_list(
                    "popup-tool-output",
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                        let lines = this.popups.get(&target).map(|p| &p.lines);
                        range
                            .filter_map(|ix| lines.and_then(|lines| lines.get(ix)).cloned())
                            .map(|line| {
                                div()
                                    .px_3()
                                    .h(px(18.))
                                    .font_family(mono())
                                    .text_size(px(12.))
                                    .whitespace_nowrap()
                                    .child(line)
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .size_full()
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .with_width_from_item(Some(state.map_or(0, |p| p.widest)));
                let list = match state {
                    Some(popup) => list.track_scroll(&popup.scroll),
                    None => list,
                };
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .child(toolbar)
                    .child(div().flex_1().min_h(px(0.)).py_1().bg(rgb(BG)).child(list))
                    .into_any_element()
            }
        };

        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(header)
            .child(tab_bar)
            .child(content)
    }

    fn render_context_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(menu) = &self.context_menu else {
            return div().into_any_element();
        };
        let entries: Vec<_> = menu
            .entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| match &entry.action {
                None => div()
                    .h(px(MENU_SEPARATOR))
                    .flex()
                    .items_center()
                    .child(div().h(px(1.)).w_full().bg(rgb(BORDER)))
                    .into_any_element(),
                Some(action) => {
                    let action = action.clone();
                    div()
                        .id(("menu-entry", ix))
                        .h(px(MENU_ROW))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .when(entry.danger, |el| el.text_color(rgb(RED)))
                        .hover(|el| el.bg(rgba(SELECTED)))
                        .child(div().truncate().child(entry.label.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.perform(action.clone(), cx);
                            cx.notify();
                        }))
                        .into_any_element()
                }
            })
            .collect();
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                    this.context_menu = None;
                    cx.notify();
                }))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                    this.context_menu = None;
                    cx.notify();
                }))
            .child(
                div()
                    .absolute()
                    .left(menu.position.x)
                    .top(menu.position.y)
                    .w(px(MENU_WIDTH))
                    .p_1()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(SURFACE))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(entries),
            )
            .into_any_element()
    }

    fn render_dialog(&self, dialog: Dialog, cx: &mut Context<Self>) -> impl IntoElement {
        let (header, width, body) = match dialog {
            Dialog::Settings | Dialog::Shortcuts => {
                let tab = |id: &'static str, title: &'static str, target: Dialog, cx: &mut Context<Self>| {
                    let on = dialog == target;
                    div()
                        .id(id)
                        .h(px(24.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(5.))
                        .cursor_pointer()
                        .when(on, |el| el.bg(rgb(ELEVATED)))
                        .when(!on, |el| el.text_color(rgb(MUTED)))
                        .child(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dialog = Some(target);
                            cx.notify();
                        }))
                };
                let tabs = div().child(
                    div()
                        .flex()
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .bg(rgb(BG))
                        .child(tab("settings-tab-general", "General", Dialog::Settings, cx))
                        .child(tab(
                            "settings-tab-shortcuts",
                            "Keyboard Shortcuts",
                            Dialog::Shortcuts,
                            cx,
                        )),
                );
                let content = if dialog == Dialog::Settings {
                    self.render_settings(cx).into_any_element()
                } else {
                    self.render_shortcuts().into_any_element()
                };
                (Some(tabs), 560., content)
            }
            Dialog::About => (None, 300., self.render_about(cx).into_any_element()),
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(72.))
            .pb(px(24.))
            .bg(rgba(0x14161aa6))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dialog = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(width))
                    .max_h(relative(1.))
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(SURFACE))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when_some(header, |el, header| el.child(
                        div()
                            .h(px(44.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .pl_3()
                            .pr_2()
                            .border_b_1()
                            .border_color(rgb(BORDER))
                            .child(header)
                            .child(div().flex_1())
                            .child(icon_button("dialog-close", "close", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                }),
                            )),
                    ))
                    .child(
                        div()
                            .id("dialog-body")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .child(body),
                    ),
            )
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let section = |title: &'static str| div().px_4().pt_4().pb_1().child(label(title));
        let row = |title: &'static str, description: &'static str| {
            div()
                .min_h(px(48.))
                .px_4()
                .py_2()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(title)
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(MUTED))
                                .child(description),
                        ),
                )
        };
        let segment = |id: (&'static str, usize), text: SharedString, on: bool| {
            div()
                .id(id)
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .cursor_pointer()
                .when(on, |el| el.bg(rgb(ELEVATED)))
                .when(!on, |el| el.text_color(rgb(MUTED)))
                .child(text)
        };
        let segmented = || {
            div()
                .flex()
                .flex_shrink_0()
                .gap(px(2.))
                .p(px(2.))
                .rounded(px(7.))
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(BG))
        };

        let intervals: Vec<_> = (0..INTERVALS_MS.len())
            .map(|ix| {
                segment(
                    ("settings-interval", ix),
                    interval_label(ix).into(),
                    ix == self.interval_ix,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.interval_ix = ix;
                    cx.notify();
                }))
            })
            .collect();
        let has_gpu = self.snapshot.gpu.is_some();
        let graphs: Vec<_> = Graph::ALL
            .into_iter()
            .filter(|g| *g != Graph::Gpu || has_gpu)
            .enumerate()
            .map(|(ix, graph)| {
                segment(
                    ("settings-graph", ix),
                    graph.title().into(),
                    !self.hidden_graphs.contains(&graph),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_graph_hidden(graph);
                    cx.notify();
                }))
            })
            .collect();
        let toggle = |id: &'static str, on: bool, command: Command, cx: &mut Context<Self>| {
            switch(id, on).on_click(cx.listener(move |this, _, _, cx| {
                this.run(command, cx);
                cx.notify();
            }))
        };
        let path: SharedString = crate::settings::path()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();

        div()
            .flex()
            .flex_col()
            .pb_3()
            .child(section("General"))
            .child(
                row("Refresh interval", "How often processes are sampled.")
                    .child(segmented().children(intervals)),
            )
            .child(
                row(
                    "Confirm before quitting a process",
                    "Ask in the inspector before sending the signal.",
                )
                .child(switch("settings-confirm", self.confirm_quit).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.confirm_quit = !this.confirm_quit;
                        cx.notify();
                    },
                ))),
            )
            .child(section("View"))
            .child(
                row("Tree view", "Group processes under their parent.").child(toggle(
                    "settings-tree",
                    self.tree,
                    Command::ToggleTree,
                    cx,
                )),
            )
            .child(
                row("Graph strip", "Show live graphs above the process list.").child(toggle(
                    "settings-graphs",
                    self.graphs_open,
                    Command::ToggleGraphs,
                    cx,
                )),
            )
            .child(
                row("Graphs shown", "Which graphs appear in the strip.")
                    .child(segmented().children(graphs)),
            )
            .child(section("Storage"))
            .child(
                div()
                    .px_4()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child("Layout, sort order, window size and pins are saved automatically to"),
                    )
                    .child(mono_text(path).truncate().text_size(px(11.5)))
                    .child(
                        div()
                            .pt_1()
                            .flex()
                            .gap_2()
                            .child(button("settings-reveal", "Show in Finder").on_click(
                                cx.listener(|_, _, _, cx| {
                                    let Some(dir) = crate::settings::config_dir() else {
                                        return;
                                    };
                                    let _ = std::fs::create_dir_all(&dir);
                                    let file = dir.join("settings.json");
                                    cx.reveal_path(if file.exists() { &file } else { &dir });
                                }),
                            ))
                            .child(button("settings-reset", "Reset to Defaults").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.reset_settings();
                                    cx.notify();
                                }),
                            )),
                    ),
            )
    }

    fn render_shortcuts(&self) -> impl IntoElement {
        let row = |title: &'static str, keys: &'static str| {
            div()
                .h(px(28.))
                .px_4()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(div().truncate().child(title))
                .child(kbd(keys))
        };
        let heading = |title: &'static str| div().px_4().pt_3().pb_1().child(label(title));
        let commands = Command::ALL
            .into_iter()
            .chain([Command::Palette])
            .filter_map(|command| Some(row(command.title(), command.key()?)));
        div()
            .flex()
            .flex_col()
            .pb_3()
            .child(heading("Process list"))
            .child(row("Filter by name or PID", "type"))
            .child(row("Move selection", "↑ ↓"))
            .child(row("Collapse or expand a branch", "← →"))
            .child(row("Open the inspector", "↵"))
            .child(row("Clear filter, scope or selection", "esc"))
            .child(heading("Commands"))
            .children(commands)
            .child(row("Quit utop", "⌘Q"))
    }

    fn render_about(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.snapshot;
        let find = |key: &str| {
            self.system
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, value)| value.to_string())
        };
        let specs = [
            find("Chip"),
            Some(format!("{:.0} GB", s.mem_total as f64 / 1024f64.powi(3))),
            find("System"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        div()
            .relative()
            .px_4()
            .pt(px(32.))
            .pb(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div().absolute().top_2().right_2().child(
                    icon_button("about-close", "close", false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.dialog = None;
                            cx.notify();
                        },
                    )),
                ),
            )
            .child(gpui::img("icon.png").size(px(96.)))
            .child(
                div()
                    .pt_2()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("utop"),
            )
            .child(
                div()
                    .pt(px(2.))
                    .text_color(rgb(MUTED))
                    .child(format!("Version {}", env!("CARGO_PKG_VERSION"))),
            )
            .child(
                div()
                    .pt_4()
                    .text_size(px(11.5))
                    .text_color(rgb(MUTED))
                    .child(specs),
            )
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(palette) = &self.palette else {
            return div().into_any_element();
        };
        let visible = palette.items.len().min(11) as f32;
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(96.))
            .bg(rgba(0x14161aa6))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.palette = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(640.))
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(SURFACE))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h(px(44.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px(px(14.))
                            .border_b_1()
                            .border_color(rgb(BORDER))
                            .text_size(px(15.))
                            .child(icon("search", MUTED))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .items_center()
                                    .overflow_hidden()
                                    .child(palette.query.clone())
                                    .child(caret())
                                    .when(palette.query.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .pl_1()
                                                .text_color(rgb(MUTED))
                                                .child("Search processes and commands"),
                                        )
                                    }),
                            )
                            .child(kbd("esc")),
                    )
                    .when(palette.items.is_empty(), |el| {
                        el.child(div().p_3().text_color(rgb(MUTED)).child("No matches"))
                    })
                    .when(!palette.items.is_empty(), |el| {
                        el.child(
                            div().h(px(visible * PALETTE_ROW + 12.)).p(px(6.)).child(
                                uniform_list(
                                    "palette",
                                    palette.items.len(),
                                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                        range
                                            .filter_map(|ix| this.render_palette_item(ix, cx))
                                            .collect::<Vec<_>>()
                                    }),
                                )
                                .size_full()
                                .track_scroll(&self.palette_scroll),
                            ),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_palette_item(&self, ix: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let palette = self.palette.as_ref()?;
        let item = palette.items.get(ix)?;
        let selected = palette.selected == ix;
        let base = div()
            .id(("palette-item", ix))
            .w_full()
            .h(px(PALETTE_ROW))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .rounded_md()
            .cursor_pointer()
            .when(selected, |el| el.bg(rgba(SELECTED)))
            .when(!selected, |el| el.hover(|el| el.bg(rgba(HOVER))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.accept_palette(ix, cx);
                cx.notify();
            }));
        Some(match item {
            PaletteItem::Process {
                pid,
                name,
                cpu,
                mem,
            } => base
                .child(div().truncate().child(name.clone()))
                .child(mono_text(pid.to_string()).text_size(px(11.5)).text_color(rgb(MUTED)))
                .child(div().flex_1())
                .child(div().w(px(72.)).child(meter(
                    cpu / 100.,
                    if *cpu >= 50. { YELLOW } else { ACCENT },
                )))
                .child(mono_text(format!("{cpu:.1}%")).w(px(52.)).text_right())
                .child(
                    mono_text(bytes(*mem))
                        .w(px(76.))
                        .text_right()
                        .text_color(rgb(MUTED)),
                ),
            PaletteItem::Command(command) => base
                .child(div().flex_1().truncate().child(command.title()))
                .when_some(command.key(), |el, key| el.child(kbd(key))),
        })
    }
}

fn cell(column: Column) -> Div {
    let base = div().px(px(6.)).overflow_hidden();
    let base = match column.width() {
        Some(width) => base.w(px(width)).flex_shrink_0(),
        None => base.flex_1().min_w(px(0.)),
    };
    if column.numeric() {
        base.flex().justify_end()
    } else {
        base.truncate()
    }
}

fn percent_cell(column: Column, value: f32) -> Div {
    let color = if value >= 50. {
        YELLOW
    } else if value >= 1. {
        TEXT
    } else {
        MUTED
    };
    cell(column).child(
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .child(div().w(px(48.)).child(meter(
                value / 100.,
                if value >= 50. { YELLOW } else { ACCENT },
            )))
            .child(
                mono_text(format!("{value:.1}"))
                    .w(px(44.))
                    .text_right()
                    .text_color(rgb(color)),
            ),
    )
}

pub(crate) fn window_drag(el: Div) -> Div {
    el.on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count == 2 {
            window.titlebar_double_click();
        } else {
            window.start_window_move();
        }
    })
}

fn key_hint(text: &'static str) -> Div {
    div()
        .font_family(mono())
        .text_size(px(11.))
        .opacity(0.7)
        .child(text)
}

fn switch(id: &'static str, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(34.))
        .h(px(20.))
        .p(px(2.))
        .flex()
        .flex_shrink_0()
        .rounded_full()
        .cursor_pointer()
        .bg(rgb(if on { ACCENT } else { BORDER }))
        .when(on, |el| el.justify_end())
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .bg(rgb(if on { BG } else { MUTED })),
        )
}

fn caret() -> Div {
    div()
        .w(px(1.5))
        .h(px(15.))
        .ml(px(1.))
        .flex_shrink_0()
        .bg(rgb(ACCENT))
}

fn interval_label(ix: usize) -> String {
    let ms = INTERVALS_MS[ix];
    if ms < 1000 {
        format!("{:.1}s", ms as f32 / 1000.)
    } else {
        format!("{}s", ms / 1000)
    }
}
