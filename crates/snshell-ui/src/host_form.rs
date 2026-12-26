use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputContentType, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::{AuthMethod, HostProfile, UNGROUPED_GROUP_ID};

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Inline group management mode inside the Host Editor Modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineGroupMode {
    None,
    Creating,
    Renaming,
    ConfirmDelete,
}

/// State backing the monochrome New / Edit SSH Host modal card (with inline group CRUD,
/// independent password / key-path / passphrase inputs, and 2-step delete confirmation).
pub struct HostEditorModal {
    pub editing_id: Option<String>,
    pub group_id: String,
    pub inline_group_mode: InlineGroupMode,
    pub inline_group_input: Entity<InputState>,
    pub use_private_key: bool,
    pub confirm_delete_host: bool,
    pub name_input: Entity<InputState>,
    pub host_input: Entity<InputState>,
    pub port_input: Entity<InputState>,
    pub user_input: Entity<InputState>,
    pub password_input: Entity<InputState>,
    pub key_path_input: Entity<InputState>,
    pub passphrase_input: Entity<InputState>,
    pub remote_dir_input: Entity<InputState>,
    pub validation_error: Option<String>,
    pub _subscriptions: Vec<Subscription>,
}

impl HostEditorModal {
    pub fn new_blank(default_group_id: String, window: &mut Window, cx: &mut App) -> Self {
        let inline_group_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入分组名称..."));
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("例如: hk-prod-01"));
        let host_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("例如: 192.168.1.100 或 example.com")
        });
        let port_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("22");
            s.set_value("22", window, cx);
            s
        });
        let user_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("root");
            s.set_value("root", window, cx);
            s
        });
        let password_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入 SSH 登录密码 (按 Enter 直接连接)"));
        let key_path_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("例如: ~/.ssh/id_ed25519 或点击右侧浏览...");
            s.set_value("~/.ssh/id_ed25519", window, cx);
            s
        });
        let passphrase_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("若私钥设置了加密口令请填写，无口令留空")
        });
        let remote_dir_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("/root");
            s.set_value("/root", window, cx);
            s
        });

        Self {
            editing_id: None,
            group_id: default_group_id,
            inline_group_mode: InlineGroupMode::None,
            inline_group_input,
            use_private_key: false,
            confirm_delete_host: false,
            name_input,
            host_input,
            port_input,
            user_input,
            password_input,
            key_path_input,
            passphrase_input,
            remote_dir_input,
            validation_error: None,
            _subscriptions: Vec::new(),
        }
    }

    pub fn new_prefilled(
        default_group_id: String,
        username: &str,
        host: &str,
        port: u16,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let modal = Self::new_blank(default_group_id, window, cx);
        modal
            .host_input
            .update(cx, |s, cx| s.set_value(host, window, cx));
        modal
            .port_input
            .update(cx, |s, cx| s.set_value(port.to_string(), window, cx));
        modal
            .user_input
            .update(cx, |s, cx| s.set_value(username, window, cx));
        modal
    }

    pub fn from_existing(profile: &HostProfile, window: &mut Window, cx: &mut App) -> Self {
        let mut modal = Self::new_blank(profile.group_id.clone(), window, cx);
        modal.editing_id = Some(profile.id.clone());

        modal
            .name_input
            .update(cx, |s, cx| s.set_value(&profile.name, window, cx));
        modal
            .host_input
            .update(cx, |s, cx| s.set_value(&profile.host, window, cx));
        modal
            .port_input
            .update(cx, |s, cx| s.set_value(profile.port.to_string(), window, cx));
        modal
            .user_input
            .update(cx, |s, cx| s.set_value(&profile.username, window, cx));
        modal.remote_dir_input.update(cx, |s, cx| {
            s.set_value(&profile.default_remote_dir, window, cx)
        });

        match &profile.auth {
            AuthMethod::Password { password, .. } => {
                modal.use_private_key = false;
                modal
                    .password_input
                    .update(cx, |s, cx| s.set_value(password, window, cx));
            }
            AuthMethod::PrivateKey {
                key_path,
                passphrase,
            } => {
                modal.use_private_key = true;
                modal
                    .key_path_input
                    .update(cx, |s, cx| s.set_value(key_path, window, cx));
                if let Some(pp) = passphrase {
                    modal
                        .passphrase_input
                        .update(cx, |s, cx| s.set_value(pp, window, cx));
                }
            }
            AuthMethod::SshAgent => {
                modal.use_private_key = false;
            }
        }
        modal
    }
}

pub fn render_host_editor_modal(
    workbench: &SnShellWorkbench,
    modal: &HostEditorModal,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let is_editing = modal.editing_id.is_some();
    let editing_id_for_del = modal.editing_id.clone();
    let use_key = modal.use_private_key;
    let confirm_delete_host = modal.confirm_delete_host;
    let inline_mode = modal.inline_group_mode;
    let selected_group_id = modal.group_id.clone();
    let is_custom_group_selected = !selected_group_id.is_empty()
        && workbench
            .config
            .inventory
            .find_group(&selected_group_id)
            .is_some();
    let selected_group_name = workbench
        .config
        .inventory
        .find_group(&selected_group_id)
        .map(|g| g.name.clone())
        .unwrap_or_default();
    let selected_group_host_count = if is_custom_group_selected {
        workbench
            .config
            .inventory
            .hosts_in_group(&selected_group_id, "")
            .len()
    } else {
        0
    };

    // Unmistakable high-contrast monochrome pills:
    // 1st pill is built-in "不分组" (top-level), followed by all custom groups
    let make_group_pill = |id: String, label: String, selected: bool, target_gid: String| {
        div()
            .id(SharedString::from(id))
            .cursor_pointer()
            .px_2p5()
            .py_1()
            .rounded(px(6.))
            .border_1()
            .text_size(px(12.))
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .bg(if selected {
                pal.ink_primary
            } else {
                pal.field_bg
            })
            .border_color(if selected {
                pal.ink_primary
            } else {
                pal.canvas_ring
            })
            .text_color(if selected {
                pal.canvas_bg
            } else {
                pal.ink_secondary
            })
            .when(!selected, |d| d.hover(move |s| s.bg(pal.pill_hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(m) = &mut this.host_modal {
                    m.group_id = target_gid.clone();
                    m.inline_group_mode = InlineGroupMode::None;
                    m.validation_error = None;
                    cx.notify();
                }
            }))
            .child(label)
            .into_any_element()
    };

    let mut group_pills: Vec<AnyElement> =
        Vec::with_capacity(workbench.config.inventory.groups.len() + 1);
    group_pills.push(make_group_pill(
        "modal-grp-ungrouped".into(),
        "不分组".into(),
        !is_custom_group_selected,
        UNGROUPED_GROUP_ID.to_string(),
    ));
    for grp in &workbench.config.inventory.groups {
        let selected = grp.id == modal.group_id;
        group_pills.push(make_group_pill(
            format!("modal-grp-{}", grp.id),
            grp.name.clone(),
            selected,
            grp.id.clone(),
        ));
    }

    let field_label = |txt: &'static str| {
        div()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(pal.ink_secondary)
            .child(txt)
    };

    let rename_seed = selected_group_name.clone();
    let del_gid_trigger = selected_group_id.clone();
    let del_gid_keep = selected_group_id.clone();
    let del_gid_drop = selected_group_id;

    // Top-layer deferred modal with full mouse/hover/scroll/cursor occlusion (zero click-through)
    deferred(
        div()
            .id("host-modal-backdrop")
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
                    let handled_substate = if let Some(m) = &mut this.host_modal {
                        if m.confirm_delete_host {
                            m.confirm_delete_host = false;
                            true
                        } else if m.inline_group_mode != InlineGroupMode::None {
                            m.inline_group_mode = InlineGroupMode::None;
                            m.validation_error = None;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if handled_substate {
                        cx.notify();
                    } else {
                        this.close_host_modal(window, cx);
                    }
                    cx.stop_propagation();
                } else if ev.keystroke.key == "enter" {
                    let (in_inline_edit, can_submit_form) = this
                        .host_modal
                        .as_ref()
                        .map(|m| {
                            let inline = matches!(
                                m.inline_group_mode,
                                InlineGroupMode::Creating | InlineGroupMode::Renaming
                            );
                            let submit = m.inline_group_mode == InlineGroupMode::None
                                && !m.confirm_delete_host;
                            (inline, submit)
                        })
                        .unwrap_or((false, false));
                    if in_inline_edit {
                        this.commit_inline_group_action(cx);
                        cx.stop_propagation();
                    } else if can_submit_form {
                        this.save_host_modal_and_connect(window, cx);
                        cx.stop_propagation();
                    }
                }
            }))
            .child(
                v_flex()
                    .id("host-modal-card")
                    .occlude()
                    .cursor_default()
                    .w(px(492.))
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
                                        Icon::new(IconName::Globe)
                                            .size(px(15.))
                                            .text_color(pal.ink_primary),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal.ink_primary)
                                            .child(if is_editing {
                                                "编辑 SSH 主机凭据"
                                            } else {
                                                "新建真实 SSH 主机连接"
                                            }),
                                    ),
                            )
                            .child(
                                Button::new("modal-close-x")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_host_modal(window, cx);
                                    })),
                            ),
                    )
                    // Group selector + Inline Create / Rename / Delete controls
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(field_label("所属分组"))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                Button::new("modal-grp-btn-new")
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(IconName::Plus)
                                                    .label("新建分组")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.inline_group_mode =
                                                                InlineGroupMode::Creating;
                                                            m.validation_error = None;
                                                            m.inline_group_input.update(
                                                                cx,
                                                                |s, cx| {
                                                                    s.set_value("", window, cx)
                                                                },
                                                            );
                                                            let fh = m
                                                                .inline_group_input
                                                                .read(cx)
                                                                .focus_handle(cx);
                                                            fh.focus(window, cx);
                                                            cx.notify();
                                                        }
                                                    })),
                                            )
                                            .when(is_custom_group_selected, |row| {
                                                row.child(
                                                    Button::new("modal-grp-btn-rename")
                                                        .xsmall()
                                                        .ghost()
                                                        .label("重命名")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if let Some(m) =
                                                                    &mut this.host_modal
                                                                {
                                                                    m.inline_group_mode =
                                                                        InlineGroupMode::Renaming;
                                                                    m.validation_error = None;
                                                                    m.inline_group_input.update(
                                                                        cx,
                                                                        |s, cx| {
                                                                            s.set_value(
                                                                                &rename_seed,
                                                                                window,
                                                                                cx,
                                                                            )
                                                                        },
                                                                    );
                                                                    let fh = m
                                                                        .inline_group_input
                                                                        .read(cx)
                                                                        .focus_handle(cx);
                                                                    fh.focus(window, cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("modal-grp-btn-delete")
                                                        .xsmall()
                                                        .danger()
                                                        .ghost()
                                                        .label("删除")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                if selected_group_host_count == 0 {
                                                                    this.delete_group(
                                                                        &del_gid_trigger,
                                                                        false,
                                                                        window,
                                                                        cx,
                                                                    );
                                                                } else if let Some(m) =
                                                                    &mut this.host_modal
                                                                {
                                                                    m.inline_group_mode =
                                                                        InlineGroupMode::ConfirmDelete;
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                )
                                            }),
                                    ),
                            )
                            .child(h_flex().gap_1p5().flex_wrap().children(group_pills))
                            // Inline Create / Rename Bar
                            .when(
                                matches!(
                                    inline_mode,
                                    InlineGroupMode::Creating | InlineGroupMode::Renaming
                                ),
                                |this| {
                                    let is_creating = inline_mode == InlineGroupMode::Creating;
                                    this.child(
                                        h_flex()
                                            .mt_1()
                                            .p_2()
                                            .gap_1p5()
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(pal.subtle_line)
                                            .bg(pal.field_bg)
                                            .items_center()
                                            .child(
                                                div().flex_1().child(
                                                    Input::new(&modal.inline_group_input)
                                                        .xsmall()
                                                        .cleanable(true),
                                                ),
                                            )
                                            .child(
                                                Button::new("modal-grp-inline-ok")
                                                    .xsmall()
                                                    .primary()
                                                    .label(if is_creating { "添加" } else { "保存" })
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            this.commit_inline_group_action(cx);
                                                        },
                                                    )),
                                            )
                                            .child(
                                                Button::new("modal-grp-inline-cancel")
                                                    .xsmall()
                                                    .secondary()
                                                    .label("取消")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.inline_group_mode =
                                                                InlineGroupMode::None;
                                                            cx.notify();
                                                        }
                                                    })),
                                            ),
                                    )
                                },
                            )
                            // Inline Delete Confirmation when selected group still has hosts
                            .when(inline_mode == InlineGroupMode::ConfirmDelete, |this| {
                                this.child(
                                    v_flex()
                                        .mt_1()
                                        .p_2p5()
                                        .gap_2()
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(pal.subtle_line)
                                        .bg(pal.field_bg)
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(pal.ink_secondary)
                                                .child(format!(
                                                    "「{selected_group_name}」包含 {selected_group_host_count} 台主机，确认删除方式："
                                                )),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1p5()
                                                .justify_end()
                                                .child(
                                                    Button::new("modal-grp-del-cancel")
                                                        .xsmall()
                                                        .secondary()
                                                        .label("取消")
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            if let Some(m) = &mut this.host_modal {
                                                                m.inline_group_mode =
                                                                    InlineGroupMode::None;
                                                                cx.notify();
                                                            }
                                                        })),
                                                )
                                                .child(
                                                    Button::new("modal-grp-del-drop")
                                                        .xsmall()
                                                        .danger()
                                                        .outline()
                                                        .label("连同主机删除")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.delete_group(
                                                                    &del_gid_drop,
                                                                    true,
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("modal-grp-del-keep")
                                                        .xsmall()
                                                        .danger()
                                                        .label("仅删分组 (移至顶层)")
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.delete_group(
                                                                    &del_gid_keep,
                                                                    false,
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                ),
                                        ),
                                )
                            }),
                    )
                    // Name
                    .child(
                        v_flex()
                            .gap_1()
                            .child(field_label("显示名称 (可选，留空自动使用主机地址)"))
                            .child(Input::new(&modal.name_input).small().cleanable(true)),
                    )
                    // Host + Port
                    .child(
                        h_flex()
                            .gap_2p5()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(field_label("服务器 IP 或域名 *"))
                                    .child(Input::new(&modal.host_input).small().cleanable(true)),
                            )
                            .child(
                                v_flex()
                                    .w(px(92.))
                                    .gap_1()
                                    .child(field_label("SSH 端口"))
                                    .child(Input::new(&modal.port_input).small()),
                            ),
                    )
                    // Username + Default Dir
                    .child(
                        h_flex()
                            .gap_2p5()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(field_label("登录用户名 *"))
                                    .child(Input::new(&modal.user_input).small().cleanable(true)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap_1()
                                    .child(field_label("默认远端目录"))
                                    .child(Input::new(&modal.remote_dir_input).small()),
                            ),
                    )
                    // Auth Method Toggle + Independent Password / Key-Path + Passphrase fields
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(field_label(if use_key {
                                        "私钥文件路径 *"
                                    } else {
                                        "SSH 登录密码 *"
                                    }))
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .id("auth-mode-pwd")
                                                    .cursor_pointer()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(5.))
                                                    .border_1()
                                                    .text_size(px(12.))
                                                    .bg(if !use_key {
                                                        pal.ink_primary
                                                    } else {
                                                        pal.field_bg
                                                    })
                                                    .border_color(if !use_key {
                                                        pal.ink_primary
                                                    } else {
                                                        pal.canvas_ring
                                                    })
                                                    .text_color(if !use_key {
                                                        pal.canvas_bg
                                                    } else {
                                                        pal.ink_secondary
                                                    })
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.use_private_key = false;
                                                            m.validation_error = None;
                                                            let fh = m
                                                                .password_input
                                                                .read(cx)
                                                                .focus_handle(cx);
                                                            fh.focus(window, cx);
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .child("密码"),
                                            )
                                            .child(
                                                div()
                                                    .id("auth-mode-key")
                                                    .cursor_pointer()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(5.))
                                                    .border_1()
                                                    .text_size(px(12.))
                                                    .bg(if use_key {
                                                        pal.ink_primary
                                                    } else {
                                                        pal.field_bg
                                                    })
                                                    .border_color(if use_key {
                                                        pal.ink_primary
                                                    } else {
                                                        pal.canvas_ring
                                                    })
                                                    .text_color(if use_key {
                                                        pal.canvas_bg
                                                    } else {
                                                        pal.ink_secondary
                                                    })
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.use_private_key = true;
                                                            m.validation_error = None;
                                                            if m.key_path_input
                                                                .read(cx)
                                                                .value()
                                                                .trim()
                                                                .is_empty()
                                                            {
                                                                m.key_path_input.update(
                                                                    cx,
                                                                    |s, cx| {
                                                                        s.set_value(
                                                                            "~/.ssh/id_ed25519",
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                );
                                                            }
                                                            let fh = m
                                                                .key_path_input
                                                                .read(cx)
                                                                .focus_handle(cx);
                                                            fh.focus(window, cx);
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .child("私钥文件"),
                                            ),
                                    ),
                            )
                            .when(!use_key, |this| {
                                this.child(
                                    Input::new(&modal.password_input)
                                        .small()
                                        .content_type(InputContentType::Password)
                                        .mask_toggle()
                                        .cleanable(true),
                                )
                            })
                            .when(use_key, |this| {
                                this.child(
                                    h_flex()
                                        .gap_1p5()
                                        .items_center()
                                        .child(
                                            div().flex_1().child(
                                                Input::new(&modal.key_path_input)
                                                    .small()
                                                    .cleanable(true),
                                            ),
                                        )
                                        .child(
                                            Button::new("modal-browse-key")
                                                .small()
                                                .secondary()
                                                .icon(IconName::FolderOpen)
                                                .label("浏览...")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.browse_private_key_file(window, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .gap_1()
                                        .child(field_label("私钥口令 Passphrase (可选)"))
                                        .child(
                                            Input::new(&modal.passphrase_input)
                                                .small()
                                                .content_type(InputContentType::Password)
                                                .mask_toggle()
                                                .cleanable(true),
                                        ),
                                )
                            }),
                    )
                    .when_some(modal.validation_error.clone(), |this, err| {
                        this.child(div().text_size(px(12.5)).text_color(pal.danger).child(err))
                    })
                    // Footer Actions (with 2-step delete confirmation)
                    .child(
                        h_flex()
                            .pt_1()
                            .justify_between()
                            .items_center()
                            .child(div().when_some(editing_id_for_del, |this, id| {
                                if confirm_delete_host {
                                    this.child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                Button::new("modal-delete-host-cancel")
                                                    .xsmall()
                                                    .secondary()
                                                    .label("取消")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.confirm_delete_host = false;
                                                            cx.notify();
                                                        }
                                                    })),
                                            )
                                            .child(
                                                Button::new("modal-delete-host-confirm")
                                                    .xsmall()
                                                    .danger()
                                                    .label("确认永久删除")
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.delete_host(&id, window, cx);
                                                        },
                                                    )),
                                            ),
                                    )
                                } else {
                                    this.child(
                                        Button::new("modal-delete-host")
                                            .small()
                                            .danger()
                                            .ghost()
                                            .label("删除主机")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(m) = &mut this.host_modal {
                                                    m.confirm_delete_host = true;
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                }
                            }))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("modal-cancel")
                                            .small()
                                            .secondary()
                                            .label("取消")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.close_host_modal(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("modal-save-connect")
                                            .small()
                                            .primary()
                                            .tooltip("保存配置并发起 SSH 连接 (Enter)")
                                            .label("保存并真实连接")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_host_modal_and_connect(window, cx);
                                            })),
                                    ),
                            ),
                    ),
            ),
    )
    .with_priority(100)
    .into_any_element()
}
