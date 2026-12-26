use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputContentType, InputState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::{
    AuthMethod, HostProfile, HostProtocol, RdpDisplayMode, SessionKind, UNGROUPED_GROUP_ID,
};

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Inline group management mode inside the Host Editor Modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineGroupMode {
    None,
    Creating,
    Renaming,
    ConfirmDelete,
}

/// State backing the monochrome Add / Edit Remote Host (SSH / Windows RDP) modal card.
pub struct HostEditorModal {
    pub editing_id: Option<String>,
    pub protocol: HostProtocol,
    pub group_id: String,
    pub group_dropdown_open: bool,
    pub group_search_input: Entity<InputState>,
    pub group_filter_query: String,
    pub inline_group_mode: InlineGroupMode,
    pub inline_group_input: Entity<InputState>,
    pub use_private_key: bool,
    pub remember_password: bool,
    pub confirm_delete_host: bool,
    pub name_input: Entity<InputState>,
    pub host_input: Entity<InputState>,
    pub port_input: Entity<InputState>,
    pub user_input: Entity<InputState>,
    pub rdp_domain_input: Entity<InputState>,
    pub rdp_display_mode: RdpDisplayMode,
    pub rdp_share_clipboard: bool,
    pub rdp_share_drives: bool,
    pub rdp_admin_console: bool,
    pub password_input: Entity<InputState>,
    pub key_path_input: Entity<InputState>,
    pub passphrase_input: Entity<InputState>,
    pub remote_dir_input: Entity<InputState>,
    pub validation_error: Option<String>,
    pub _subscriptions: Vec<Subscription>,
}

impl HostEditorModal {
    pub fn new_blank(default_group_id: String, window: &mut Window, cx: &mut App) -> Self {
        let group_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索分组名称..."));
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
            let mut s = InputState::new(window, cx).placeholder("root / Administrator");
            s.set_value("root", window, cx);
            s
        });
        let rdp_domain_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("可选，本地账户留空"));
        let password_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入远程登录密码"));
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
            protocol: HostProtocol::Ssh,
            group_id: default_group_id,
            group_dropdown_open: false,
            group_search_input,
            group_filter_query: String::new(),
            inline_group_mode: InlineGroupMode::None,
            inline_group_input,
            use_private_key: false,
            remember_password: true,
            confirm_delete_host: false,
            name_input,
            host_input,
            port_input,
            user_input,
            rdp_domain_input,
            rdp_display_mode: RdpDisplayMode::Fullscreen,
            rdp_share_clipboard: true,
            rdp_share_drives: false,
            rdp_admin_console: false,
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
        protocol: HostProtocol,
        username: &str,
        host: &str,
        port: u16,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut modal = Self::new_blank(default_group_id, window, cx);
        modal.protocol = protocol;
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
        modal.protocol = profile.protocol;
        modal.rdp_display_mode = profile.rdp.display_mode;
        modal.rdp_share_clipboard = profile.rdp.share_clipboard;
        modal.rdp_share_drives = profile.rdp.share_drives;
        modal.rdp_admin_console = profile.rdp.admin_console;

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
        modal
            .rdp_domain_input
            .update(cx, |s, cx| s.set_value(&profile.rdp.domain, window, cx));
        modal.remote_dir_input.update(cx, |s, cx| {
            s.set_value(&profile.default_remote_dir, window, cx)
        });

        match &profile.auth {
            AuthMethod::Password { password, remember } => {
                modal.use_private_key = false;
                modal.remember_password = *remember;
                modal
                    .password_input
                    .update(cx, |s, cx| s.set_value(password, window, cx));
            }
            AuthMethod::PrivateKey {
                key_path,
                passphrase,
            } => {
                modal.use_private_key = !profile.is_rdp();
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
    let is_rdp = modal.protocol == HostProtocol::Rdp;
    let rdp_display_mode = modal.rdp_display_mode;
    let rdp_share_clipboard = modal.rdp_share_clipboard;
    let rdp_share_drives = modal.rdp_share_drives;
    let rdp_admin_console = modal.rdp_admin_console;
    let is_host_tab_open = !is_rdp
        && modal.editing_id.as_deref().is_some_and(|hid| {
            workbench.tabs.iter().any(|t| {
                matches!(&t.descriptor.kind, SessionKind::SshRemote { host_id } if host_id == hid)
            })
        });
    let use_key = !is_rdp && modal.use_private_key;
    let remember_pwd = modal.remember_password;
    let confirm_delete_host = modal.confirm_delete_host;
    let dropdown_open = modal.group_dropdown_open;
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
        .unwrap_or_else(|| "不分组".to_string());
    let selected_group_host_count = if is_custom_group_selected {
        workbench
            .config
            .inventory
            .hosts_in_group(&selected_group_id, "")
            .len()
    } else {
        workbench.config.inventory.ungrouped_hosts("").len()
    };
    let total_custom_groups = workbench.config.inventory.groups.len();

    // Build filtered dropdown items (supports dozens/hundreds of groups with instant search & scrollbar)
    let filter_raw = modal.group_filter_query.trim();
    let filter_lower = filter_raw.to_lowercase();
    let make_dropdown_option = |id: String,
                                icon: IconName,
                                label: String,
                                count: usize,
                                selected: bool,
                                target_gid: String| {
        h_flex()
            .id(SharedString::from(id))
            .cursor_pointer()
            .h(px(30.))
            .px_2p5()
            .rounded(px(6.))
            .justify_between()
            .items_center()
            .gap_2()
            .when(selected, |d| d.bg(pal.pill_active))
            .when(!selected, |d| d.hover(move |s| s.bg(pal.pill_hover)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if let Some(m) = &mut this.host_modal {
                    m.group_id = target_gid.clone();
                    m.group_dropdown_open = false;
                    m.group_filter_query.clear();
                    m.group_search_input
                        .update(cx, |s, cx| s.set_value("", window, cx));
                    m.inline_group_mode = InlineGroupMode::None;
                    m.validation_error = None;
                    cx.notify();
                }
            }))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(icon).size(px(13.5)).text_color(if selected {
                        pal.ink_primary
                    } else {
                        pal.ink_muted
                    }))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(pal.ink_primary)
                            .truncate()
                            .child(label),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(11.))
                            .text_color(pal.ink_muted)
                            .child(format!("{count}")),
                    )
                    .child(
                        div().w(px(13.)).flex().justify_center().when(selected, |d| {
                            d.child(
                                Icon::new(IconName::Check)
                                    .size(px(12.5))
                                    .text_color(pal.ink_primary),
                            )
                        }),
                    ),
            )
            .into_any_element()
    };

    let mut dropdown_items: Vec<AnyElement> = Vec::new();
    if filter_lower.is_empty() || "不分组".contains(&filter_lower) {
        let ungrouped_count = workbench.config.inventory.ungrouped_hosts("").len();
        dropdown_items.push(make_dropdown_option(
            "modal-grp-opt-ungrouped".into(),
            IconName::Inbox,
            "不分组".into(),
            ungrouped_count,
            !is_custom_group_selected,
            UNGROUPED_GROUP_ID.to_string(),
        ));
    }
    for grp in &workbench.config.inventory.groups {
        if !filter_lower.is_empty() && !grp.name.to_lowercase().contains(&filter_lower) {
            continue;
        }
        let selected = grp.id == modal.group_id;
        let grp_count = workbench.config.inventory.hosts_in_group(&grp.id, "").len();
        dropdown_items.push(make_dropdown_option(
            format!("modal-grp-opt-{}", grp.id),
            IconName::Folder,
            grp.name.clone(),
            grp_count,
            selected,
            grp.id.clone(),
        ));
    }

    let quick_create_from_filter = if !filter_raw.is_empty()
        && !workbench
            .config
            .inventory
            .groups
            .iter()
            .any(|g| g.name.eq_ignore_ascii_case(filter_raw))
    {
        Some(filter_raw.to_string())
    } else {
        None
    };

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
            .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                if let Some(m) = &mut this.host_modal
                    && m.group_dropdown_open
                {
                    m.group_dropdown_open = false;
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .on_mouse_up(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    let handled_substate = if let Some(m) = &mut this.host_modal {
                        if m.group_dropdown_open {
                            m.group_dropdown_open = false;
                            true
                        } else if m.confirm_delete_host {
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
                    let (in_inline_edit, in_dropdown, can_submit_form) = this
                        .host_modal
                        .as_ref()
                        .map(|m| {
                            let inline = matches!(
                                m.inline_group_mode,
                                InlineGroupMode::Creating | InlineGroupMode::Renaming
                            );
                            let dropdown = m.group_dropdown_open;
                            let submit = m.inline_group_mode == InlineGroupMode::None
                                && !m.confirm_delete_host
                                && !dropdown;
                            (inline, dropdown, submit)
                        })
                        .unwrap_or((false, false, false));
                    if in_inline_edit {
                        this.commit_inline_group_action(cx);
                        cx.stop_propagation();
                    } else if !in_dropdown && can_submit_form {
                        this.submit_host_modal_default(window, cx);
                        cx.stop_propagation();
                    }
                }
            }))
            .child(
                v_flex()
                    .id("host-modal-card")
                    .occlude()
                    .cursor_default()
                    .w(px(504.))
                    .px_5()
                    .py_4()
                    .gap_3()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(pal.canvas_ring)
                    .bg(pal.drawer_bg)
                    .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                        if let Some(m) = &mut this.host_modal
                            && m.group_dropdown_open
                        {
                            m.group_dropdown_open = false;
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }))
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
                                                "编辑远程主机"
                                            } else {
                                                "新建远程主机"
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
                    // Protocol Switcher (SSH Terminal vs Windows Native RDP)
                    .child(
                        h_flex()
                            .p(px(3.))
                            .gap_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(pal.subtle_line)
                            .bg(pal.field_bg)
                            .child(
                                h_flex()
                                    .id("modal-proto-ssh")
                                    .cursor_pointer()
                                    .flex_1()
                                    .h(px(28.))
                                    .rounded(px(6.))
                                    .justify_center()
                                    .items_center()
                                    .gap_1p5()
                                    .when(!is_rdp, |d| {
                                        d.bg(pal.ink_primary).text_color(pal.canvas_bg)
                                    })
                                    .when(is_rdp, |d| {
                                        d.text_color(pal.ink_secondary)
                                            .hover(move |s| s.bg(pal.pill_hover).text_color(pal.ink_primary))
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(m) = &mut this.host_modal
                                            && m.protocol != HostProtocol::Ssh
                                        {
                                            m.protocol = HostProtocol::Ssh;
                                            m.validation_error = None;
                                            let cur_port =
                                                m.port_input.read(cx).value().trim().to_string();
                                            if cur_port.is_empty() || cur_port == "3389" {
                                                m.port_input.update(cx, |s, cx| {
                                                    s.set_value("22", window, cx);
                                                });
                                            }
                                            let cur_user =
                                                m.user_input.read(cx).value().trim().to_string();
                                            if cur_user.is_empty()
                                                || cur_user.eq_ignore_ascii_case("Administrator")
                                            {
                                                m.user_input.update(cx, |s, cx| {
                                                    s.set_value("root", window, cx);
                                                });
                                            }
                                            cx.notify();
                                        }
                                    }))
                                    .child(
                                        Icon::new(IconName::SquareTerminal)
                                            .size(px(13.5))
                                            .text_color(if !is_rdp {
                                                pal.canvas_bg
                                            } else {
                                                pal.ink_secondary
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::NORMAL)
                                            .child("SSH 终端"),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .id("modal-proto-rdp")
                                    .cursor_pointer()
                                    .flex_1()
                                    .h(px(28.))
                                    .rounded(px(6.))
                                    .justify_center()
                                    .items_center()
                                    .gap_1p5()
                                    .when(is_rdp, |d| {
                                        d.bg(pal.ink_primary).text_color(pal.canvas_bg)
                                    })
                                    .when(!is_rdp, |d| {
                                        d.text_color(pal.ink_secondary)
                                            .hover(move |s| s.bg(pal.pill_hover).text_color(pal.ink_primary))
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(m) = &mut this.host_modal
                                            && m.protocol != HostProtocol::Rdp
                                        {
                                            m.protocol = HostProtocol::Rdp;
                                            m.use_private_key = false;
                                            m.validation_error = None;
                                            let cur_port =
                                                m.port_input.read(cx).value().trim().to_string();
                                            if cur_port.is_empty() || cur_port == "22" {
                                                m.port_input.update(cx, |s, cx| {
                                                    s.set_value("3389", window, cx);
                                                });
                                            }
                                            let cur_user =
                                                m.user_input.read(cx).value().trim().to_string();
                                            if cur_user.is_empty() || cur_user == "root" {
                                                m.user_input.update(cx, |s, cx| {
                                                    s.set_value("Administrator", window, cx);
                                                });
                                            }
                                            cx.notify();
                                        }
                                    }))
                                    .child(
                                        Icon::new(IconName::ExternalLink)
                                            .size(px(13.5))
                                            .text_color(if is_rdp {
                                                pal.canvas_bg
                                            } else {
                                                pal.ink_secondary
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::NORMAL)
                                            .child("Windows RDP"),
                                    ),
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
                                                            m.group_dropdown_open = false;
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
                                                                    m.group_dropdown_open = false;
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
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .child(
                                        h_flex()
                                            .id("modal-group-select-trigger")
                                            .cursor_pointer()
                                            .w_full()
                                            .h(px(32.))
                                            .px_2p5()
                                            .rounded(px(6.))
                                            .border_1()
                                            .border_color(if dropdown_open {
                                                pal.ink_primary
                                            } else {
                                                pal.canvas_ring
                                            })
                                            .bg(pal.field_bg)
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .hover(move |s| s.border_color(pal.pill_active_border))
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                cx.stop_propagation();
                                                if let Some(m) = &mut this.host_modal {
                                                    m.group_dropdown_open = !m.group_dropdown_open;
                                                    if m.group_dropdown_open {
                                                        m.inline_group_mode = InlineGroupMode::None;
                                                        m.group_filter_query.clear();
                                                        m.group_search_input.update(
                                                            cx,
                                                            |s, cx| s.set_value("", window, cx),
                                                        );
                                                        let fh = m
                                                            .group_search_input
                                                            .read(cx)
                                                            .focus_handle(cx);
                                                        fh.focus(window, cx);
                                                    }
                                                    cx.notify();
                                                }
                                            }))
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        Icon::new(if is_custom_group_selected {
                                                            IconName::Folder
                                                        } else {
                                                            IconName::Inbox
                                                        })
                                                        .size(px(14.))
                                                        .text_color(pal.ink_secondary),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(13.))
                                                            .text_color(pal.ink_primary)
                                                            .truncate()
                                                            .child(selected_group_name.clone()),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .flex_none()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .when(total_custom_groups > 0, |row| {
                                                        row.child(
                                                            div()
                                                                .text_size(px(11.5))
                                                                .text_color(pal.ink_muted)
                                                                .child(format!(
                                                                    "共 {} 个分组",
                                                                    total_custom_groups
                                                                )),
                                                        )
                                                    })
                                                    .child(
                                                        Icon::new(IconName::ChevronsUpDown)
                                                            .size(px(13.5))
                                                            .text_color(pal.ink_muted),
                                                    ),
                                            ),
                                    )
                                    .when(dropdown_open, |this| {
                                        this.child(
                                            deferred(
                                                v_flex()
                                                    .id("modal-group-dropdown-panel")
                                                    .occlude()
                                                    .absolute()
                                                    .top(px(36.))
                                                    .left_0()
                                                    .right_0()
                                                    .p_1p5()
                                                    .gap_1p5()
                                                    .rounded(px(8.))
                                                    .border_1()
                                                    .border_color(pal.canvas_ring)
                                                    .bg(pal.drawer_bg)
                                                    .shadow_lg()
                                                    .on_any_mouse_down(|_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_scroll(|_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .child(
                                                        div()
                                                            .px_1p5()
                                                            .py_0p5()
                                                            .rounded(px(6.))
                                                            .border_1()
                                                            .border_color(pal.subtle_line)
                                                            .bg(pal.field_bg)
                                                            .child(
                                                                Input::new(
                                                                    &modal.group_search_input,
                                                                )
                                                                .xsmall()
                                                                .appearance(false)
                                                                .cleanable(true)
                                                                .prefix(
                                                                    Icon::new(IconName::Search)
                                                                        .size(px(12.5))
                                                                        .text_color(pal.ink_muted),
                                                                ),
                                                            ),
                                                    )
                                                    .child(
                                                        v_flex()
                                                            .id("modal-group-dropdown-scroll")
                                                            .max_h(px(196.))
                                                            .gap_0p5()
                                                            .overflow_y_scrollbar()
                                                            .children(dropdown_items)
                                                            .when_some(
                                                                quick_create_from_filter,
                                                                |list, new_name| {
                                                                    let create_name =
                                                                        new_name.clone();
                                                                    list.child(
                                                                        h_flex()
                                                                            .id("modal-grp-quick-create")
                                                                            .cursor_pointer()
                                                                            .h(px(30.))
                                                                            .px_2p5()
                                                                            .rounded(px(6.))
                                                                            .items_center()
                                                                            .gap_2()
                                                                            .hover(move |s| {
                                                                                s.bg(pal.pill_hover)
                                                                            })
                                                                            .on_click(cx.listener(
                                                                                move |this, _, window, cx| {
                                                                                    cx.stop_propagation();
                                                                                    this.quick_create_and_select_group(
                                                                                        &create_name,
                                                                                        window,
                                                                                        cx,
                                                                                    );
                                                                                },
                                                                            ))
                                                                            .child(
                                                                                Icon::new(
                                                                                    IconName::Plus,
                                                                                )
                                                                                .size(px(13.))
                                                                                .text_color(
                                                                                    pal.emerald,
                                                                                ),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .text_size(px(
                                                                                        12.5,
                                                                                    ))
                                                                                    .text_color(
                                                                                        pal.ink_primary,
                                                                                    )
                                                                                    .truncate()
                                                                                    .child(format!(
                                                                                        "新建并选中「{new_name}」"
                                                                                    )),
                                                                            ),
                                                                    )
                                                                },
                                                            ),
                                                    ),
                                            )
                                            .with_priority(120),
                                        )
                                    }),
                            )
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
                                    .child(field_label(if is_rdp { "RDP 端口" } else { "SSH 端口" }))
                                    .child(Input::new(&modal.port_input).small()),
                            ),
                    )
                    // Username + (SSH Default Dir OR Windows Domain)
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
                            .when(!is_rdp, |row| {
                                row.child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("默认远端目录"))
                                        .child(Input::new(&modal.remote_dir_input).small()),
                                )
                            })
                            .when(is_rdp, |row| {
                                row.child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(field_label("域 Domain (可选)"))
                                        .child(
                                            Input::new(&modal.rdp_domain_input)
                                                .small()
                                                .cleanable(true),
                                        ),
                                )
                            }),
                    )
                    // Windows RDP Display Mode & Local Resource Redirection
                    .when(is_rdp, |this| {
                        let modes = [
                            ("rdp-mode-full", RdpDisplayMode::Fullscreen),
                            ("rdp-mode-1080", RdpDisplayMode::Windowed1080p),
                            ("rdp-mode-900", RdpDisplayMode::Windowed900p),
                        ];
                        let mode_pills: Vec<AnyElement> = modes
                            .into_iter()
                            .map(|(pill_id, mode)| {
                                let active = rdp_display_mode == mode;
                                h_flex()
                                    .id(pill_id)
                                    .cursor_pointer()
                                    .flex_1()
                                    .h(px(27.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(if active {
                                        pal.ink_primary
                                    } else {
                                        pal.subtle_line
                                    })
                                    .bg(if active {
                                        pal.ink_primary
                                    } else {
                                        pal.field_bg
                                    })
                                    .justify_center()
                                    .items_center()
                                    .when(!active, |d| {
                                        d.hover(move |s| s.border_color(pal.pill_active_border))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(m) = &mut this.host_modal {
                                            m.rdp_display_mode = mode;
                                            cx.notify();
                                        }
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(if active {
                                                pal.canvas_bg
                                            } else {
                                                pal.ink_secondary
                                            })
                                            .child(mode.label()),
                                    )
                                    .into_any_element()
                            })
                            .collect();

                        let make_rdp_toggle = |id: &'static str, label: &'static str, on: bool| {
                            h_flex()
                                .id(id)
                                .cursor_pointer()
                                .px_2()
                                .py_0p5()
                                .rounded(px(5.))
                                .border_1()
                                .border_color(if on {
                                    pal.pill_active_border
                                } else {
                                    pal.subtle_line
                                })
                                .bg(if on { pal.pill_active } else { pal.field_bg })
                                .items_center()
                                .gap_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(m) = &mut this.host_modal {
                                        match id {
                                            "rdp-opt-clipboard" => {
                                                m.rdp_share_clipboard = !m.rdp_share_clipboard
                                            }
                                            "rdp-opt-drives" => {
                                                m.rdp_share_drives = !m.rdp_share_drives
                                            }
                                            "rdp-opt-admin" => {
                                                m.rdp_admin_console = !m.rdp_admin_console
                                            }
                                            _ => {}
                                        }
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    Icon::new(if on { IconName::Check } else { IconName::Minus })
                                        .size(px(11.))
                                        .text_color(if on { pal.emerald } else { pal.ink_muted }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(if on {
                                            pal.ink_primary
                                        } else {
                                            pal.ink_muted
                                        })
                                        .child(label),
                                )
                        };

                        this.child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .child(field_label("桌面窗口与资源挂载"))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(make_rdp_toggle(
                                                    "rdp-opt-clipboard",
                                                    "剪贴板",
                                                    rdp_share_clipboard,
                                                ))
                                                .child(make_rdp_toggle(
                                                    "rdp-opt-drives",
                                                    "本地磁盘",
                                                    rdp_share_drives,
                                                ))
                                                .child(make_rdp_toggle(
                                                    "rdp-opt-admin",
                                                    "/admin",
                                                    rdp_admin_console,
                                                )),
                                        ),
                                )
                                .child(h_flex().gap_1p5().children(mode_pills)),
                        )
                    })
                    // Auth Method Toggle + Independent Password / Key-Path + Passphrase fields
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2()
                                            .child(field_label(if is_rdp {
                                                "Windows 登录密码"
                                            } else if use_key {
                                                "私钥文件路径 *"
                                            } else {
                                                "SSH 登录密码"
                                            }))
                                            .when(!use_key, |row| {
                                                row.child(
                                                    h_flex()
                                                        .id("auth-remember-pwd-toggle")
                                                        .cursor_pointer()
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded(px(5.))
                                                        .border_1()
                                                        .border_color(if remember_pwd {
                                                            pal.pill_active_border
                                                        } else {
                                                            pal.subtle_line
                                                        })
                                                        .bg(if remember_pwd {
                                                            pal.pill_active
                                                        } else {
                                                            pal.field_bg
                                                        })
                                                        .items_center()
                                                        .gap_1()
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            if let Some(m) = &mut this.host_modal {
                                                                m.remember_password =
                                                                    !m.remember_password;
                                                                cx.notify();
                                                            }
                                                        }))
                                                        .child(
                                                            Icon::new(if remember_pwd {
                                                                IconName::Check
                                                            } else {
                                                                IconName::Minus
                                                            })
                                                            .size(px(11.))
                                                            .text_color(if remember_pwd {
                                                                pal.emerald
                                                            } else {
                                                                pal.ink_muted
                                                            }),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(11.5))
                                                                .text_color(if remember_pwd {
                                                                    pal.ink_primary
                                                                } else {
                                                                    pal.ink_muted
                                                                })
                                                                .child("记住密码"),
                                                        ),
                                                )
                                            }),
                                    )
                                    .when(is_rdp, |row| {
                                        row.child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(pal.ink_muted)
                                                .child("自动注入凭据拉起原生远程桌面"),
                                        )
                                    })
                                    .when(!is_rdp, |row| {
                                        row.child(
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
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                if let Some(m) =
                                                                    &mut this.host_modal
                                                                {
                                                                    m.use_private_key = false;
                                                                    m.validation_error = None;
                                                                    let fh = m
                                                                        .password_input
                                                                        .read(cx)
                                                                        .focus_handle(cx);
                                                                    fh.focus(window, cx);
                                                                    cx.notify();
                                                                }
                                                            },
                                                        ))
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
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                if let Some(m) =
                                                                    &mut this.host_modal
                                                                {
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
                                                            },
                                                        ))
                                                        .child("私钥文件"),
                                                ),
                                        )
                                    }),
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
                    // Footer Actions: 2-step Delete on left; Cancel + Save Only + Save & Connect on right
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
                                        Button::new("modal-save-only")
                                            .small()
                                            .outline()
                                            .tooltip(if is_editing {
                                                "保存主机配置修改（不断开现有连接）"
                                            } else {
                                                "仅添加到主机列表，暂不发起连接"
                                            })
                                            .label(if is_editing { "保存" } else { "仅保存" })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_host_modal(false, window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("modal-save-connect")
                                            .small()
                                            .primary()
                                            .tooltip(if is_rdp {
                                                "保存主机配置并立即启动 Windows 原生远程桌面 (mstsc)"
                                            } else {
                                                "保存主机配置并立即发起 SSHv2 连接"
                                            })
                                            .label(if is_editing && is_host_tab_open {
                                                "保存并重连"
                                            } else {
                                                "保存并连接"
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_host_modal(true, window, cx);
                                            })),
                                    ),
                            ),
                    ),
            ),
    )
    .with_priority(100)
    .into_any_element()
}
