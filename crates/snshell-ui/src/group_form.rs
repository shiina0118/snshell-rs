use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::HostGroup;

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// State backing the New / Rename / Delete Host Group modal card.
pub struct GroupEditorModal {
    pub editing_id: Option<String>,
    pub confirm_delete: bool,
    pub name_input: Entity<InputState>,
    pub desc_input: Entity<InputState>,
    pub validation_error: Option<String>,
    pub _subscriptions: Vec<Subscription>,
}

impl GroupEditorModal {
    pub fn new_blank(window: &mut Window, cx: &mut App) -> Self {
        let name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("例如: 生产集群、数据库、个人服务器"));
        let desc_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("分组备注说明 (可选)"));
        Self {
            editing_id: None,
            confirm_delete: false,
            name_input,
            desc_input,
            validation_error: None,
            _subscriptions: Vec::new(),
        }
    }

    pub fn from_existing(
        group: &HostGroup,
        confirm_delete: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut modal = Self::new_blank(window, cx);
        modal.editing_id = Some(group.id.clone());
        modal.confirm_delete = confirm_delete;
        modal
            .name_input
            .update(cx, |s, cx| s.set_value(&group.name, window, cx));
        modal
            .desc_input
            .update(cx, |s, cx| s.set_value(&group.description, window, cx));
        modal
    }
}

pub fn render_group_editor_modal(
    workbench: &SnShellWorkbench,
    modal: &GroupEditorModal,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let is_editing = modal.editing_id.is_some();
    let editing_id = modal.editing_id.clone();

    let host_count_in_group = editing_id
        .as_deref()
        .map(|gid| workbench.config.inventory.hosts_in_group(gid, "").len())
        .unwrap_or(0);

    let group_display_name = editing_id
        .as_deref()
        .and_then(|gid| workbench.config.inventory.find_group(gid))
        .map(|g| g.name.clone())
        .unwrap_or_default();

    let field_label = |txt: &'static str| {
        div()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(pal.ink_secondary)
            .child(txt)
    };

    deferred(
        div()
            .id("group-modal-backdrop")
            .occlude()
            .cursor_default()
            .absolute()
            .inset_0()
            .size_full()
            .bg(hsla(0.0, 0.0, 0.0, 0.68))
            .flex()
            .items_center()
            .justify_center()
            .on_any_mouse_down(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_up(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    this.close_group_modal(window, cx);
                    cx.stop_propagation();
                } else if ev.keystroke.key == "enter" {
                    let in_confirm = this
                        .group_modal
                        .as_ref()
                        .map(|m| m.confirm_delete)
                        .unwrap_or(false);
                    if !in_confirm {
                        this.save_group_modal(window, cx);
                        cx.stop_propagation();
                    }
                }
            }))
            .child(
                v_flex()
                    .id("group-modal-card")
                    .occlude()
                    .cursor_default()
                    .w(px(420.))
                    .p_5()
                    .gap_3p5()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(pal.canvas_ring)
                    .bg(pal.drawer_bg)
                    .on_any_mouse_down(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_scroll(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Header
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::new(IconName::Folder)
                                            .size(px(15.))
                                            .text_color(pal.ink_primary),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal.ink_primary)
                                            .child(if modal.confirm_delete {
                                                "删除主机分组"
                                            } else if is_editing {
                                                "重命名 / 管理分组"
                                            } else {
                                                "新建主机分组"
                                            }),
                                    ),
                            )
                            .child(
                                Button::new("group-modal-close-x")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_group_modal(window, cx);
                                    })),
                            ),
                    )
                    // Body: either Delete Confirmation or Create/Edit Form
                    .when(modal.confirm_delete, |this| {
                        let gid_keep = editing_id.clone().unwrap_or_default();
                        let gid_drop = gid_keep.clone();
                        this.child(
                            v_flex()
                                .gap_3()
                                .child(
                                    div()
                                        .p_3()
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(pal.subtle_line)
                                        .bg(pal.field_bg)
                                        .text_size(px(13.))
                                        .text_color(pal.ink_secondary)
                                        .child(if host_count_in_group == 0 {
                                            format!(
                                                "确定要删除空分组「{group_display_name}」吗？此操作无法撤销。"
                                            )
                                        } else {
                                            format!(
                                                "分组「{group_display_name}」下包含 {host_count_in_group} 台主机。你可以仅删除分组并将主机移至顶层（不分组），或连同主机一起删除。"
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .pt_1()
                                        .justify_end()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(
                                            Button::new("group-del-cancel")
                                                .small()
                                                .secondary()
                                                .label("取消")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.close_group_modal(window, cx);
                                                })),
                                        )
                                        .when(host_count_in_group > 0, |row| {
                                            row.child(
                                                Button::new("group-del-with-hosts")
                                                    .small()
                                                    .danger()
                                                    .outline()
                                                    .label("连同主机一起删除")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.delete_group(
                                                                &gid_drop, true, window, cx,
                                                            );
                                                        },
                                                    )),
                                            )
                                        })
                                        .child(
                                            Button::new("group-del-keep-hosts")
                                                .small()
                                                .danger()
                                                .label(if host_count_in_group > 0 {
                                                    "仅删除分组 (移至顶层)"
                                                } else {
                                                    "确认删除分组"
                                                })
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.delete_group(
                                                            &gid_keep, false, window, cx,
                                                        );
                                                    },
                                                )),
                                        ),
                                ),
                        )
                    })
                    .when(!modal.confirm_delete, |this| {
                        this.child(
                            v_flex()
                                .gap_1()
                                .child(field_label("分组名称 *"))
                                .child(Input::new(&modal.name_input).small().cleanable(true)),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(field_label("备注说明 (可选)"))
                                .child(Input::new(&modal.desc_input).small().cleanable(true)),
                        )
                        .when_some(modal.validation_error.clone(), |d, err| {
                            d.child(div().text_size(px(12.5)).text_color(pal.danger).child(err))
                        })
                        .child(
                            h_flex()
                                .pt_1()
                                .justify_between()
                                .items_center()
                                .child(div().when(is_editing, |d| {
                                    d.child(
                                        Button::new("group-modal-trigger-delete")
                                            .small()
                                            .danger()
                                            .ghost()
                                            .label("删除分组")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(m) = &mut this.group_modal {
                                                    m.confirm_delete = true;
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                }))
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            Button::new("group-modal-cancel")
                                                .small()
                                                .secondary()
                                                .label("取消")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.close_group_modal(window, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("group-modal-save")
                                                .small()
                                                .primary()
                                                .label(if is_editing {
                                                    "保存修改"
                                                } else {
                                                    "创建分组"
                                                })
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.save_group_modal(window, cx);
                                                })),
                                        ),
                                ),
                        )
                    }),
            ),
    )
    .with_priority(100)
    .into_any_element()
}
