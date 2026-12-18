use gpui::{
    Context, Entity, FocusHandle, KeyDownEvent, SharedString, Window, div, prelude::*, px, rgb,
};

use crate::render::window_drag;
use crate::theme::{BORDER, MUTED, SURFACE, TEXT};
use crate::workspace::Workspace;

pub struct InspectorPopup {
    workspace: Entity<Workspace>,
    pid: u32,
    title: SharedString,
    pub focus: FocusHandle,
}

impl InspectorPopup {
    pub fn new(
        workspace: Entity<Workspace>,
        pid: u32,
        title: SharedString,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self {
            workspace,
            pid,
            title,
            focus: cx.focus_handle(),
        }
    }
}

impl Render for InspectorPopup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pid = self.pid;
        let body = self
            .workspace
            .update(cx, |workspace, cx| workspace.render_popup(pid, cx));
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(SURFACE))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .child(
                window_drag(div())
                    .h(px(28.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(76.))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(div().truncate().child(self.title.clone())),
            )
            .child(body)
    }
}
