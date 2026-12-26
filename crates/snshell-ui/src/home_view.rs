use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::HostProtocol;

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Parses a quick-connect target string like `root@192.168.1.100:2222`, `10.0.0.5`,
/// `rdp://192.168.1.88`, or `192.168.1.88:3389` into `(protocol, username, host, port)`.
pub fn parse_quick_connect_spec(raw: &str) -> Option<(HostProtocol, String, String, u16)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    let (explicit_proto, stripped) = if lower.starts_with("rdp://") {
        (Some(HostProtocol::Rdp), trimmed[6..].trim())
    } else if lower.starts_with("rdp ") {
        (Some(HostProtocol::Rdp), trimmed[4..].trim())
    } else if lower.starts_with("mstsc.exe ") {
        let rest = trimmed[10..].trim();
        let rest = if rest.len() >= 3 && rest[..3].eq_ignore_ascii_case("/v:") {
            rest[3..].trim()
        } else {
            rest
        };
        (Some(HostProtocol::Rdp), rest)
    } else if lower.starts_with("mstsc ") {
        let rest = trimmed[6..].trim();
        let rest = if rest.len() >= 3 && rest[..3].eq_ignore_ascii_case("/v:") {
            rest[3..].trim()
        } else {
            rest
        };
        (Some(HostProtocol::Rdp), rest)
    } else if lower.starts_with("ssh://") {
        (Some(HostProtocol::Ssh), trimmed[6..].trim())
    } else if lower.starts_with("ssh ") {
        (Some(HostProtocol::Ssh), trimmed[4..].trim())
    } else {
        (None, trimmed)
    };

    let (explicit_user, host_port) = if let Some((u, rest)) = stripped.split_once('@') {
        let u = u.trim();
        (if u.is_empty() { None } else { Some(u) }, rest.trim())
    } else {
        (None, stripped)
    };

    let (host, parsed_port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(port_num) = p.trim().parse::<u16>() {
            (h.trim(), Some(port_num))
        } else {
            (host_port, None)
        }
    } else {
        (host_port, None)
    };

    if host.is_empty() {
        return None;
    }

    let protocol = match explicit_proto {
        Some(p) => p,
        None if parsed_port == Some(3389) => HostProtocol::Rdp,
        None => HostProtocol::Ssh,
    };

    let port = parsed_port.unwrap_or_else(|| protocol.default_port());
    let user = explicit_user.unwrap_or_else(|| protocol.default_username());

    Some((protocol, user.to_string(), host.to_string(), port))
}

/// Renders the monochrome Quick-Launch & Recent Connections dashboard inside the floating canvas
/// when no terminal tab is active.
pub fn render_home_dashboard(
    workbench: &SnShellWorkbench,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let has_recent_history = !workbench.config.inventory.recent_host_ids.is_empty();
    let hosts = workbench.config.inventory.recent_or_suggested_hosts(6);
    let total_groups = workbench.config.inventory.groups.len();
    let total_hosts = workbench.config.inventory.hosts.len();
    let total_quick_cmds = workbench.config.inventory.quick_commands.len();
    let toast_msg = workbench.active_clipboard_feedback().map(str::to_string);

    let card_bg = if pal.is_dark {
        hsla(0.0, 0.0, 0.075, 1.0) // #131313
    } else {
        hsla(0.0, 0.0, 0.98, 1.0)
    };
    let card_hover = if pal.is_dark {
        hsla(0.0, 0.0, 0.11, 1.0) // #1C1C1C
    } else {
        hsla(0.0, 0.0, 0.945, 1.0)
    };

    // Build 2-column rows of recent / frequent host cards
    let mut host_card_rows: Vec<AnyElement> = Vec::new();
    for pair in hosts.chunks(2) {
        let mut row_items: Vec<AnyElement> = Vec::new();
        for host in pair {
            let host_id = host.id.clone();
            let edit_host_id = host.id.clone();
            let group_name = workbench
                .config
                .inventory
                .find_group(&host.group_id)
                .map(|g| g.name.clone())
                .unwrap_or_default();
            let is_rdp = host.is_rdp();
            let is_open = workbench.is_host_active(&host.id);

            let dot_color = if is_open {
                pal.emerald
            } else {
                pal.ink_primary
            };

            let card = v_flex()
                .id(SharedString::from(format!("home-host-card-{}", host.id)))
                .flex_1()
                .min_w_0()
                .cursor_pointer()
                .p_3p5()
                .gap_2()
                .rounded(px(10.))
                .border_1()
                .border_color(pal.subtle_line)
                .bg(card_bg)
                .hover(move |s| s.bg(card_hover).border_color(pal.canvas_ring))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_or_focus_host(&host_id, window, cx);
                }))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_none()
                                        .w(px(7.))
                                        .h(px(7.))
                                        .rounded(px(99.))
                                        .bg(dot_color),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal.ink_primary)
                                        .truncate()
                                        .child(host.name.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .items_center()
                                .gap_1()
                                .when(is_rdp, |row| {
                                    row.child(
                                        div()
                                            .px_1p5()
                                            .py_0p5()
                                            .rounded(px(4.))
                                            .bg(pal.field_bg)
                                            .border_1()
                                            .border_color(pal.subtle_line)
                                            .font_family("Consolas")
                                            .text_size(px(10.5))
                                            .text_color(pal.ink_secondary)
                                            .child("RDP"),
                                    )
                                })
                                .when(!group_name.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(5.))
                                            .bg(pal.field_bg)
                                            .border_1()
                                            .border_color(pal.subtle_line)
                                            .text_size(px(11.))
                                            .text_color(pal.ink_muted)
                                            .child(group_name),
                                    )
                                })
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "home-edit-host-{}",
                                        host.id
                                    )))
                                    .xsmall()
                                    .ghost()
                                    .tooltip("编辑主机")
                                    .icon(IconName::Settings)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_edit_host_modal(&edit_host_id, window, cx);
                                    })),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(12.))
                                .text_color(pal.ink_muted)
                                .truncate()
                                .child(host.endpoint()),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(if is_open { pal.emerald } else { pal.ink_muted })
                                .child(if is_rdp {
                                    if is_open {
                                        "远程桌面运行中"
                                    } else {
                                        "启动远程桌面 →"
                                    }
                                } else if is_open {
                                    "已连接 · 切换"
                                } else {
                                    "点击连接 →"
                                }),
                        ),
                )
                .into_any_element();

            row_items.push(card);
        }

        // Pad second column if odd count so cards keep equal 50% width
        if pair.len() == 1 {
            row_items.push(div().flex_1().into_any_element());
        }

        host_card_rows.push(
            h_flex()
                .w_full()
                .gap_3()
                .children(row_items)
                .into_any_element(),
        );
    }

    let action_card = |id: &'static str,
                       icon: IconName,
                       title: &'static str,
                       desc: SharedString| {
        h_flex()
            .id(SharedString::from(id))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .p_3p5()
            .gap_3()
            .rounded(px(10.))
            .border_1()
            .border_color(pal.subtle_line)
            .bg(card_bg)
            .items_center()
            .hover(move |s| s.bg(card_hover).border_color(pal.canvas_ring))
            .child(
                div()
                    .flex_none()
                    .w(px(34.))
                    .h(px(34.))
                    .rounded(px(8.))
                    .bg(pal.field_bg)
                    .border_1()
                    .border_color(pal.subtle_line)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size(px(16.)).text_color(pal.ink_primary)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.ink_primary)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(pal.ink_muted)
                            .truncate()
                            .child(desc),
                    ),
            )
    };

    let kbd_chip = |key: &'static str, label: &'static str| {
        h_flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(pal.subtle_line)
                    .bg(pal.field_bg)
                    .font_family("Consolas")
                    .text_size(px(11.))
                    .text_color(pal.ink_secondary)
                    .child(key),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(pal.ink_muted)
                    .child(label),
            )
    };

    v_flex()
        .id("home-dashboard-scroll")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scrollbar()
        .items_center()
        .px_8()
        .py_8()
        .child(
            v_flex()
                .w_full()
                .max_w(px(780.))
                .gap_6()
                // Header greeting
                .child(
                    h_flex()
                        .justify_between()
                        .items_end()
                        .child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(22.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(pal.ink_primary)
                                        .child("工作台"),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(pal.ink_muted)
                                        .child("直接输入地址快速连接，或从最近记录与左侧资产树打开 SSH / Windows RDP 会话"),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2p5()
                                .when_some(toast_msg, |row, msg| {
                                    row.child(
                                        div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(6.))
                                            .bg(pal.field_bg)
                                            .border_1()
                                            .border_color(pal.subtle_line)
                                            .text_size(px(11.5))
                                            .text_color(pal.emerald)
                                            .child(format!("✓ {msg}")),
                                    )
                                })
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(12.))
                                        .text_color(pal.ink_muted)
                                        .child(format!(
                                            "{total_groups} 个分组 · {total_hosts} 台主机"
                                        )),
                                ),
                        ),
                )
                // Quick Connect Bar (`user@host:port`)
                .child(
                    h_flex()
                        .p_2()
                        .gap_2()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(pal.canvas_ring)
                        .bg(card_bg)
                        .items_center()
                        .child(
                            div().flex_1().child(
                                Input::new(&workbench.quick_connect_input)
                                    .small()
                                    .appearance(false)
                                    .cleanable(true)
                                    .prefix(
                                        Icon::new(IconName::SquareTerminal)
                                            .size(px(15.))
                                            .text_color(pal.ink_muted),
                                    )
                                    .aria_label("快速连接"),
                            ),
                        )
                        .child(
                            Button::new("home-quick-connect-go")
                                .small()
                                .primary()
                                .label("快速连接")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.trigger_quick_connect(window, cx);
                                })),
                        ),
                )
                // Quick Actions Row
                .child(
                    v_flex()
                        .gap_2p5()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.ink_secondary)
                                .child("快捷操作"),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    action_card(
                                        "home-act-new-host",
                                        IconName::Plus,
                                        "新建远程主机",
                                        "配置 Linux SSH 或 Windows RDP".into(),
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_host_modal(window, cx);
                                    })),
                                )
                                .child(
                                    action_card(
                                        "home-act-new-group",
                                        IconName::Folder,
                                        "新建主机分组",
                                        "按环境或业务分类管理节点".into(),
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_group_modal(window, cx);
                                    })),
                                )
                                .child(
                                    action_card(
                                        "home-act-quick-cmds",
                                        IconName::SquareTerminal,
                                        "快捷指令管理",
                                        format!("自定义管理 {total_quick_cmds} 条常用运维命令")
                                            .into(),
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_quick_commands_modal(window, cx);
                                    })),
                                ),
                        ),
                )
                // Recent / Suggested Connections Grid
                .child(
                    v_flex()
                        .gap_2p5()
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal.ink_secondary)
                                        .child(if has_recent_history {
                                            "最近连接"
                                        } else {
                                            "快捷连接 · 主机列表"
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(pal.ink_muted)
                                        .child("点击卡片立即连接"),
                                ),
                        )
                        .when(host_card_rows.is_empty(), |this| {
                            this.child(
                                v_flex()
                                    .p_6()
                                    .gap_2()
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(pal.subtle_line)
                                    .bg(card_bg)
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(pal.ink_secondary)
                                            .child("暂无已保存主机"),
                                    )
                                    .child(
                                        Button::new("home-empty-add-host")
                                            .small()
                                            .primary()
                                            .icon(IconName::Plus)
                                            .label("添加第一台远程主机")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_new_host_modal(window, cx);
                                            })),
                                    ),
                            )
                        })
                        .when(!host_card_rows.is_empty(), |this| {
                            this.child(v_flex().gap_2p5().children(host_card_rows))
                        }),
                )
                // Subtle Keyboard Shortcut Hint Row
                .child(
                    h_flex()
                        .pt_2()
                        .gap_5()
                        .flex_wrap()
                        .items_center()
                        .border_t_1()
                        .border_color(pal.subtle_line)
                        .child(kbd_chip("Ctrl+T", "新建远程主机"))
                        .child(kbd_chip("Ctrl+B", "切换主机侧栏"))
                        .child(kbd_chip("Ctrl+E", "SFTP 文件抽屉"))
                        .child(kbd_chip("Ctrl+W", "关闭当前标签")),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use snshell_core::HostProtocol;

    use super::parse_quick_connect_spec;

    #[::core::prelude::v1::test]
    fn parses_quick_connect_variants() {
        assert_eq!(
            parse_quick_connect_spec("root@10.0.0.8:2222"),
            Some((HostProtocol::Ssh, "root".into(), "10.0.0.8".into(), 2222))
        );
        assert_eq!(
            parse_quick_connect_spec("192.168.1.50"),
            Some((HostProtocol::Ssh, "root".into(), "192.168.1.50".into(), 22))
        );
        assert_eq!(
            parse_quick_connect_spec("ssh ubuntu@example.com"),
            Some((
                HostProtocol::Ssh,
                "ubuntu".into(),
                "example.com".into(),
                22
            ))
        );
        assert_eq!(
            parse_quick_connect_spec("rdp://192.168.1.88"),
            Some((
                HostProtocol::Rdp,
                "Administrator".into(),
                "192.168.1.88".into(),
                3389
            ))
        );
        assert_eq!(
            parse_quick_connect_spec("192.168.1.88:3389"),
            Some((
                HostProtocol::Rdp,
                "Administrator".into(),
                "192.168.1.88".into(),
                3389
            ))
        );
        assert_eq!(
            parse_quick_connect_spec("mstsc /v:10.0.0.12:13389"),
            Some((
                HostProtocol::Rdp,
                "Administrator".into(),
                "10.0.0.12".into(),
                13389
            ))
        );
        assert_eq!(parse_quick_connect_spec("   "), None);
    }
}
