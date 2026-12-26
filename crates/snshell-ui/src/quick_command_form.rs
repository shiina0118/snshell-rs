use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::QuickCommand;

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// State backing the Quick Commands Manager modal (real Add / Edit / Reorder / 2-step Delete).
pub struct QuickCommandModal {
    pub editing_id: Option<String>,
    pub auto_enter: bool,
    pub confirming_delete_id: Option<String>,
    pub label_input: Entity<InputState>,
    pub command_input: Entity<InputState>,
    pub validation_error: Option<String>,
    pub _subscriptions: Vec<Subscription>,
}

impl QuickCommandModal {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let label_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("显示名称，例如: 查看系统进程 / Nginx 日志")
        });
        let command_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("要发送到远端终端的命令，例如: tail -n 100 -f /var/log/syslog")
        });

        Self {
            editing_id: None,
            auto_enter: true,
            confirming_delete_id: None,
            label_input,
            command_input,
            validation_error: None,
            _subscriptions: Vec::new(),
        }
    }

    pub fn load_for_edit(&mut self, qc: &QuickCommand, window: &mut Window, cx: &mut App) {
        self.editing_id = Some(qc.id.clone());
        self.auto_enter = qc.auto_enter();
        self.confirming_delete_id = None;
        self.validation_error = None;
        self.label_input
            .update(cx, |s, cx| s.set_value(&qc.label, window, cx));
        self.command_input
            .update(cx, |s, cx| s.set_value(qc.display_command(), window, cx));
        let fh = self.command_input.read(cx).focus_handle(cx);
        fh.focus(window, cx);
    }

    pub fn reset_form(&mut self, window: &mut Window, cx: &mut App) {
        self.editing_id = None;
        self.auto_enter = true;
        self.validation_error = None;
        self.label_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.command_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        let fh = self.label_input.read(cx).focus_handle(cx);
        fh.focus(window, cx);
    }
}

pub fn render_quick_command_modal(
    workbench: &SnShellWorkbench,
    modal: &QuickCommandModal,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let is_editing = modal.editing_id.is_some();
    let active_edit_id = modal.editing_id.clone();
    let auto_enter = modal.auto_enter;
    let confirming_del_id = modal.confirming_delete_id.clone();
    let commands = &workbench.config.inventory.quick_commands;
    let total_count = commands.len();

    let rows: Vec<AnyElement> = commands
        .iter()
        .enumerate()
        .map(|(ix, qc)| {
            let cmd_id = qc.id.clone();
            let id_up = cmd_id.clone();
            let id_down = cmd_id.clone();
            let id_edit = cmd_id.clone();
            let id_ask_del = cmd_id.clone();
            let id_confirm_del = cmd_id.clone();
            let is_being_edited = active_edit_id.as_deref() == Some(qc.id.as_str());
            let is_confirming_del = confirming_del_id.as_deref() == Some(qc.id.as_str());
            let is_first = ix == 0;
            let is_last = ix + 1 == total_count;
            let sends_enter = qc.auto_enter();

            h_flex()
                .id(SharedString::from(format!("qc-mgr-row-{}", qc.id)))
                .px_3()
                .py_2()
                .rounded(px(8.))
                .border_1()
                .border_color(if is_being_edited {
                    pal.pill_active_border
                } else {
                    pal.subtle_line
                })
                .bg(if is_being_edited {
                    pal.pill_active
                } else {
                    pal.field_bg
                })
                .justify_between()
                .items_center()
                .gap_2p5()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(pal.ink_primary)
                                        .truncate()
                                        .child(qc.label.clone()),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded(px(4.))
                                        .bg(pal.drawer_bg)
                                        .border_1()
                                        .border_color(pal.subtle_line)
                                        .text_size(px(10.5))
                                        .text_color(if sends_enter {
                                            pal.emerald
                                        } else {
                                            pal.ink_muted
                                        })
                                        .child(if sends_enter {
                                            "自动执行 ↵"
                                        } else {
                                            "仅填入"
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(12.))
                                .text_color(pal.ink_muted)
                                .truncate()
                                .child(qc.display_command().to_string()),
                        ),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .when(!is_confirming_del, |row| {
                            row.when(!is_first, |r| {
                                r.child(
                                    Button::new(SharedString::from(format!("qc-up-{}", qc.id)))
                                        .xsmall()
                                        .ghost()
                                        .tooltip("上移")
                                        .icon(IconName::ArrowUp)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.reorder_quick_command(&id_up, -1, cx);
                                        })),
                                )
                            })
                            .when(!is_last, |r| {
                                r.child(
                                    Button::new(SharedString::from(format!("qc-down-{}", qc.id)))
                                        .xsmall()
                                        .ghost()
                                        .tooltip("下移")
                                        .icon(IconName::ArrowDown)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.reorder_quick_command(&id_down, 1, cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new(SharedString::from(format!("qc-edit-{}", qc.id)))
                                    .xsmall()
                                    .secondary()
                                    .label("编辑")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.begin_edit_quick_command(&id_edit, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("qc-del-{}", qc.id)))
                                    .xsmall()
                                    .danger()
                                    .ghost()
                                    .tooltip("删除指令")
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(m) = &mut this.quick_cmd_modal {
                                            m.confirming_delete_id = Some(id_ask_del.clone());
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .when(is_confirming_del, |row| {
                            row.child(
                                Button::new(SharedString::from(format!(
                                    "qc-del-cancel-{}",
                                    qc.id
                                )))
                                .xsmall()
                                .secondary()
                                .label("取消")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(m) = &mut this.quick_cmd_modal {
                                        m.confirming_delete_id = None;
                                        cx.notify();
                                    }
                                })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("qc-del-ok-{}", qc.id)))
                                    .xsmall()
                                    .danger()
                                    .label("确认删除")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.delete_quick_command(&id_confirm_del, window, cx);
                                    })),
                            )
                        }),
                )
                .into_any_element()
        })
        .collect();

    deferred(
        div()
            .id("quick-cmd-modal-backdrop")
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
                    let reset_sub = if let Some(m) = &mut this.quick_cmd_modal {
                        if m.confirming_delete_id.take().is_some() {
                            true
                        } else if m.editing_id.is_some() {
                            m.reset_form(window, cx);
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if reset_sub {
                        cx.notify();
                    } else {
                        this.close_quick_commands_modal(window, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(
                v_flex()
                    .id("quick-cmd-modal-card")
                    .occlude()
                    .cursor_default()
                    .w(px(540.))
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
                                        Icon::new(IconName::SquareTerminal)
                                            .size(px(15.))
                                            .text_color(pal.ink_primary),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal.ink_primary)
                                            .child("快捷指令管理"),
                                    ),
                            )
                            .child(
                                Button::new("qc-modal-close-x")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_quick_commands_modal(window, cx);
                                    })),
                            ),
                    )
                    // Top Add / Edit Editor Box
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2p5()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(pal.subtle_line)
                            .bg(pal.field_bg)
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal.ink_secondary)
                                            .child(if is_editing {
                                                "编辑快捷指令"
                                            } else {
                                                "添加新快捷指令"
                                            }),
                                    )
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                h_flex()
                                                    .id("qc-auto-enter-toggle")
                                                    .cursor_pointer()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(5.))
                                                    .border_1()
                                                    .border_color(if auto_enter {
                                                        pal.pill_active_border
                                                    } else {
                                                        pal.subtle_line
                                                    })
                                                    .bg(if auto_enter {
                                                        pal.pill_active
                                                    } else {
                                                        pal.drawer_bg
                                                    })
                                                    .items_center()
                                                    .gap_1()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        if let Some(m) = &mut this.quick_cmd_modal {
                                                            m.auto_enter = !m.auto_enter;
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .child(
                                                        Icon::new(if auto_enter {
                                                            IconName::Check
                                                        } else {
                                                            IconName::Minus
                                                        })
                                                        .size(px(11.))
                                                        .text_color(if auto_enter {
                                                            pal.emerald
                                                        } else {
                                                            pal.ink_muted
                                                        }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(if auto_enter {
                                                                pal.ink_primary
                                                            } else {
                                                                pal.ink_muted
                                                            })
                                                            .child("点击后自动回车执行"),
                                                    ),
                                            )
                                            .when(is_editing, |row| {
                                                row.child(
                                                    Button::new("qc-cancel-edit")
                                                        .xsmall()
                                                        .ghost()
                                                        .label("取消编辑")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                if let Some(m) =
                                                                    &mut this.quick_cmd_modal
                                                                {
                                                                    m.reset_form(window, cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                            }),
                                    ),
                            )
                            .child(Input::new(&modal.label_input).small().cleanable(true))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div().flex_1().font_family("Consolas").child(
                                            Input::new(&modal.command_input)
                                                .small()
                                                .cleanable(true),
                                        ),
                                    )
                                    .child(
                                        Button::new("qc-submit-btn")
                                            .small()
                                            .primary()
                                            .icon(if is_editing {
                                                IconName::Check
                                            } else {
                                                IconName::Plus
                                            })
                                            .label(if is_editing { "保存修改" } else { "添加" })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_quick_command_form(window, cx);
                                            })),
                                    ),
                            )
                            .when_some(modal.validation_error.clone(), |d, err| {
                                d.child(div().text_size(px(12.)).text_color(pal.danger).child(err))
                            }),
                    )
                    // Existing Quick Commands Scrollable List
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(pal.ink_muted)
                                            .child(format!("已配置指令 ({total_count})")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(pal.ink_muted)
                                            .child("在终端点击「快捷指令」即可一键触发"),
                                    ),
                            )
                            .when(rows.is_empty(), |d| {
                                d.child(
                                    div()
                                        .py_5()
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(pal.subtle_line)
                                        .flex()
                                        .justify_center()
                                        .text_size(px(12.5))
                                        .text_color(pal.ink_muted)
                                        .child("暂无快捷指令，在上方输入名称与命令即可添加"),
                                )
                            })
                            .when(!rows.is_empty(), |d| {
                                d.child(
                                    v_flex()
                                        .id("qc-mgr-list-scroll")
                                        .max_h(px(240.))
                                        .gap_1p5()
                                        .overflow_y_scrollbar()
                                        .children(rows),
                                )
                            }),
                    )
                    // Footer
                    .child(
                        h_flex()
                            .justify_end()
                            .child(
                                Button::new("qc-modal-done")
                                    .small()
                                    .secondary()
                                    .label("完成")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_quick_commands_modal(window, cx);
                                    })),
                            ),
                    ),
            ),
    )
    .with_priority(100)
    .into_any_element()
}
