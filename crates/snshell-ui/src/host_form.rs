use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputContentType, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::{AuthMethod, HostProfile};

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// State backing the high-contrast New / Edit SSH Host modal card.
pub struct HostEditorModal {
    pub editing_id: Option<String>,
    pub group_id: String,
    pub use_private_key: bool,
    pub name_input: Entity<InputState>,
    pub host_input: Entity<InputState>,
    pub port_input: Entity<InputState>,
    pub user_input: Entity<InputState>,
    pub secret_input: Entity<InputState>,
    pub remote_dir_input: Entity<InputState>,
    pub validation_error: Option<String>,
}

impl HostEditorModal {
    pub fn new_blank(default_group_id: String, window: &mut Window, cx: &mut App) -> Self {
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("例如: hk-prod-01"));
        let host_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("例如: 192.168.1.100 或 example.com"));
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
        let secret_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入 SSH 登录密码"));
        let remote_dir_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("/root");
            s.set_value("/root", window, cx);
            s
        });

        Self {
            editing_id: None,
            group_id: default_group_id,
            use_private_key: false,
            name_input,
            host_input,
            port_input,
            user_input,
            secret_input,
            remote_dir_input,
            validation_error: None,
        }
    }

    pub fn from_existing(profile: &HostProfile, window: &mut Window, cx: &mut App) -> Self {
        let mut modal = Self::new_blank(profile.group_id.clone(), window, cx);
        modal.editing_id = Some(profile.id.clone());

        modal.name_input.update(cx, |s, cx| s.set_value(&profile.name, window, cx));
        modal.host_input.update(cx, |s, cx| s.set_value(&profile.host, window, cx));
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
                    .secret_input
                    .update(cx, |s, cx| s.set_value(password, window, cx));
            }
            AuthMethod::PrivateKey { key_path, .. } => {
                modal.use_private_key = true;
                modal
                    .secret_input
                    .update(cx, |s, cx| s.set_value(key_path, window, cx));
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

    let group_pills: Vec<AnyElement> = workbench
        .config
        .inventory
        .groups
        .iter()
        .map(|grp| {
            let selected = grp.id == modal.group_id;
            let gid = grp.id.clone();
            Button::new(SharedString::from(format!("modal-grp-{}", grp.id)))
                .xsmall()
                .outline()
                .selected(selected)
                .label(grp.name.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(m) = &mut this.host_modal {
                        m.group_id = gid.clone();
                        cx.notify();
                    }
                }))
                .into_any_element()
        })
        .collect();

    let field_label = |txt: &'static str| {
        div()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(pal.ink_secondary)
            .child(txt)
    };

    // Top-layer deferred modal with full mouse/hover/scroll/cursor occlusion (zero click-through)
    deferred(
        div()
            .id("host-modal-backdrop")
            .occlude()
            .cursor_default()
            .absolute()
            .inset_0()
            .size_full()
            .bg(hsla(0.0, 0.0, 0.0, 0.62))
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
                    this.close_host_modal(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                v_flex()
                    .id("host-modal-card")
                    .occlude()
                    .cursor_default()
                    .w(px(460.))
                    .p_5()
                    .gap_3p5()
                    .rounded(px(14.))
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
                                            .size(px(16.))
                                            .text_color(pal.accent),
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
                    // Group selector
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(field_label("所属分组"))
                            .child(h_flex().gap_1p5().flex_wrap().children(group_pills)),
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
                    // Auth Method Toggle + Secret/Key Path
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(field_label(if use_key {
                                        "私钥文件路径 (例如 ~/.ssh/id_ed25519) *"
                                    } else {
                                        "SSH 登录密码 *"
                                    }))
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .child(
                                                Button::new("auth-mode-pwd")
                                                    .xsmall()
                                                    .outline()
                                                    .selected(!use_key)
                                                    .label("密码")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.use_private_key = false;
                                                            m.secret_input.update(cx, |s, cx| {
                                                                s.set_value("", window, cx);
                                                            });
                                                            cx.notify();
                                                        }
                                                    })),
                                            )
                                            .child(
                                                Button::new("auth-mode-key")
                                                    .xsmall()
                                                    .outline()
                                                    .selected(use_key)
                                                    .label("私钥文件")
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        if let Some(m) = &mut this.host_modal {
                                                            m.use_private_key = true;
                                                            m.secret_input.update(cx, |s, cx| {
                                                                s.set_value("~/.ssh/id_ed25519", window, cx);
                                                            });
                                                            cx.notify();
                                                        }
                                                    })),
                                            ),
                                    ),
                            )
                            .child(if use_key {
                                Input::new(&modal.secret_input)
                                    .small()
                                    .cleanable(true)
                                    .into_any_element()
                            } else {
                                Input::new(&modal.secret_input)
                                    .small()
                                    .content_type(InputContentType::Password)
                                    .mask_toggle()
                                    .cleanable(true)
                                    .into_any_element()
                            }),
                    )
                    .when_some(modal.validation_error.clone(), |this, err| {
                        this.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(pal.danger)
                                .child(err),
                        )
                    })
                    // Footer Actions
                    .child(
                        h_flex()
                            .pt_1()
                            .justify_between()
                            .items_center()
                            .child(
                                div().when_some(editing_id_for_del, |this, id| {
                                    this.child(
                                        Button::new("modal-delete-host")
                                            .small()
                                            .danger()
                                            .ghost()
                                            .label("删除主机")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.delete_host(&id, window, cx);
                                            })),
                                    )
                                }),
                            )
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
