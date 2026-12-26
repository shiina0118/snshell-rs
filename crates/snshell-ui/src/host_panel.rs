use std::collections::HashSet;

use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    popover::Popover,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_core::{HostProfile, SessionKind};

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

fn build_host_menu_popover(
    host_id: &str,
    is_rdp: bool,
    is_connected: bool,
    is_menu_open: bool,
    workbench_entity: &WeakEntity<SnShellWorkbench>,
    pal: ArcPalette,
) -> Popover {
    let menu_host_id = host_id.to_string();
    let menu_open_host_id = host_id.to_string();
    let entity_for_open = workbench_entity.clone();
    let entity_for_content = workbench_entity.clone();

    Popover::new(SharedString::from(format!("host-menu-pop-{host_id}")))
        .appearance(false)
        .overlay_closable(true)
        .anchor(Anchor::TopRight)
        .offset(px(4.))
        .open(is_menu_open)
        .on_open_change(move |open, _, cx| {
            let _ = entity_for_open.update(cx, |this, cx| {
                if *open {
                    this.open_host_menu_id = Some(menu_open_host_id.clone());
                    this.confirming_delete_host_id = None;
                } else {
                    if this.open_host_menu_id.as_deref() == Some(menu_open_host_id.as_str()) {
                        this.open_host_menu_id = None;
                    }
                    if this.confirming_delete_host_id.as_deref() == Some(menu_open_host_id.as_str())
                    {
                        this.confirming_delete_host_id = None;
                    }
                }
                cx.notify();
            });
        })
        .trigger(
            Button::new(SharedString::from(format!("host-menu-btn-{host_id}")))
                .xsmall()
                .ghost()
                .tooltip("主机操作")
                .icon(IconName::EllipsisVertical),
        )
        .content(move |_state, _window, pop_cx| {
            let is_confirming_del = entity_for_content
                .upgrade()
                .map(|ent| {
                    ent.read(pop_cx).confirming_delete_host_id.as_deref()
                        == Some(menu_host_id.as_str())
                })
                .unwrap_or(false);

            let hid_settings = menu_host_id.clone();
            let hid_connect = menu_host_id.clone();
            let hid_copy = menu_host_id.clone();
            let hid_ask_del = menu_host_id.clone();
            let hid_confirm_del = menu_host_id.clone();

            let ent_settings = entity_for_content.clone();
            let ent_connect = entity_for_content.clone();
            let ent_copy = entity_for_content.clone();
            let ent_ask_del = entity_for_content.clone();
            let ent_cancel_del = entity_for_content.clone();
            let ent_confirm_del = entity_for_content.clone();

            let pop_handle_1 = pop_cx.entity().downgrade();
            let pop_handle_2 = pop_cx.entity().downgrade();
            let pop_handle_3 = pop_cx.entity().downgrade();
            let pop_handle_ask = pop_cx.entity().downgrade();
            let pop_handle_cancel = pop_cx.entity().downgrade();
            let pop_handle_confirm = pop_cx.entity().downgrade();

            let menu_item =
                |id: String, icon: IconName, label: &'static str, text_color: Hsla, icon_color: Hsla| {
                    h_flex()
                        .id(SharedString::from(id))
                        .cursor_pointer()
                        .h(px(30.))
                        .px_2p5()
                        .rounded(px(6.))
                        .items_center()
                        .gap_2()
                        .hover(move |s| s.bg(pal.pill_hover))
                        .child(Icon::new(icon).size(px(13.5)).text_color(icon_color))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(text_color)
                                .child(label),
                        )
                };

            v_flex()
                .id(SharedString::from(format!("host-menu-card-{hid_settings}")))
                .occlude()
                .w(if is_confirming_del { px(176.) } else { px(148.) })
                .p_1()
                .gap_0p5()
                .rounded(px(8.))
                .border_1()
                .border_color(pal.canvas_ring)
                .bg(pal.drawer_bg)
                .shadow_lg()
                .on_any_mouse_down(|_, _, cx| {
                    cx.stop_propagation();
                })
                // 1st menu item: 编辑主机
                .child(
                    menu_item(
                        format!("hm-settings-{hid_settings}"),
                        IconName::Settings,
                        "编辑主机",
                        pal.ink_primary,
                        pal.ink_secondary,
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = pop_handle_1.update(cx, |s, cx| s.dismiss(window, cx));
                        let _ = ent_settings.update(cx, |this, cx| {
                            this.open_host_menu_id = None;
                            this.confirming_delete_host_id = None;
                            this.open_edit_host_modal(&hid_settings, window, cx);
                        });
                    }),
                )
                // 2nd menu item: 连接终端 / 重新连接 / 启动远程桌面
                .child(
                    menu_item(
                        format!("hm-connect-{hid_connect}"),
                        if is_rdp {
                            IconName::ExternalLink
                        } else if is_connected {
                            IconName::RefreshCw
                        } else {
                            IconName::SquareTerminal
                        },
                        if is_rdp {
                            if is_connected {
                                "新开远程桌面"
                            } else {
                                "启动远程桌面"
                            }
                        } else if is_connected {
                            "重新连接"
                        } else {
                            "连接终端"
                        },
                        pal.ink_primary,
                        pal.ink_secondary,
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = pop_handle_2.update(cx, |s, cx| s.dismiss(window, cx));
                        let _ = ent_connect.update(cx, |this, cx| {
                            this.open_host_menu_id = None;
                            this.confirming_delete_host_id = None;
                            if !is_rdp && is_connected {
                                this.reconnect_ssh_tab(&hid_connect, window, cx);
                            } else {
                                this.open_or_focus_host(&hid_connect, window, cx);
                            }
                        });
                    }),
                )
                // 3rd menu item: 复制 SSH / RDP 命令
                .child(
                    menu_item(
                        format!("hm-copy-{hid_copy}"),
                        IconName::Copy,
                        if is_rdp {
                            "复制 RDP 命令"
                        } else {
                            "复制 SSH 命令"
                        },
                        pal.ink_primary,
                        pal.ink_secondary,
                    )
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = pop_handle_3.update(cx, |s, cx| s.dismiss(window, cx));
                        let _ = ent_copy.update(cx, |this, cx| {
                            this.open_host_menu_id = None;
                            this.confirming_delete_host_id = None;
                            this.copy_host_ssh_command(&hid_copy, cx);
                            cx.notify();
                        });
                    }),
                )
                // Divider
                .child(div().h(px(1.)).my_1().mx_1().bg(pal.subtle_line))
                // 4th menu item: 删除主机 (2-step inline confirmation)
                .when(!is_confirming_del, |this| {
                    this.child(
                        menu_item(
                            format!("hm-delete-{hid_ask_del}"),
                            IconName::Close,
                            "删除主机",
                            pal.danger,
                            pal.danger,
                        )
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let _ = ent_ask_del.update(cx, |this, cx| {
                                this.confirming_delete_host_id = Some(hid_ask_del.clone());
                                cx.notify();
                            });
                            let _ = pop_handle_ask.update(cx, |_, cx| cx.notify());
                        }),
                    )
                })
                .when(is_confirming_del, |this| {
                    this.child(
                        v_flex()
                            .p_1p5()
                            .gap_1p5()
                            .rounded(px(6.))
                            .bg(pal.field_bg)
                            .border_1()
                            .border_color(pal.subtle_line)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(pal.danger)
                                    .child("确认永久删除该主机？"),
                            )
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_1()
                                    .child(
                                        Button::new(SharedString::from(format!(
                                            "hm-del-cancel-{hid_confirm_del}"
                                        )))
                                        .xsmall()
                                        .secondary()
                                        .label("取消")
                                        .on_click(move |_, _, cx| {
                                            cx.stop_propagation();
                                            let _ = ent_cancel_del.update(cx, |this, cx| {
                                                this.confirming_delete_host_id = None;
                                                cx.notify();
                                            });
                                            let _ =
                                                pop_handle_cancel.update(cx, |_, cx| cx.notify());
                                        }),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!(
                                            "hm-del-ok-{hid_confirm_del}"
                                        )))
                                        .xsmall()
                                        .danger()
                                        .label("确认删除")
                                        .on_click(move |_, window, cx| {
                                            cx.stop_propagation();
                                            let _ = pop_handle_confirm
                                                .update(cx, |s, cx| s.dismiss(window, cx));
                                            let _ = ent_confirm_del.update(cx, |this, cx| {
                                                this.open_host_menu_id = None;
                                                this.confirming_delete_host_id = None;
                                                this.delete_host(&hid_confirm_del, window, cx);
                                            });
                                        }),
                                    ),
                            ),
                    )
                })
        })
}

fn render_host_row(
    workbench: &SnShellWorkbench,
    host: &HostProfile,
    active_host_id: Option<&str>,
    open_host_ids: &HashSet<&str>,
    workbench_entity: &WeakEntity<SnShellWorkbench>,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let is_active = active_host_id == Some(host.id.as_str());
    let is_rdp = host.is_rdp();
    let is_connected = open_host_ids.contains(host.id.as_str());
    let is_menu_open = workbench.open_host_menu_id.as_deref() == Some(host.id.as_str());
    let is_host_hovered = workbench.hovered_host_id.as_deref() == Some(host.id.as_str());
    let show_host_menu_btn = is_host_hovered || is_menu_open;

    let host_id = host.id.clone();
    let hover_host_id = host.id.clone();
    let right_click_host_id = host.id.clone();

    let dot_color = if is_active || is_connected {
        pal.emerald
    } else {
        pal.ink_primary
    };

    h_flex()
        .id(SharedString::from(format!("arc-host-{}", host.id)))
        .h(px(34.))
        .pl_2p5()
        .pr_1p5()
        .rounded(px(7.))
        .border_1()
        .border_color(if is_active {
            pal.pill_active_border
        } else {
            gpui_kit::transparent_white()
        })
        .items_center()
        .gap_1()
        .when(is_active, |this| this.bg(pal.pill_active))
        .when(!is_active && is_menu_open, |this| this.bg(pal.pill_hover))
        .when(!is_active && !is_menu_open, |this| {
            this.hover(move |s| s.bg(pal.pill_hover))
        })
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                if this.hovered_host_id.as_deref() != Some(hover_host_id.as_str()) {
                    this.hovered_host_id = Some(hover_host_id.clone());
                    cx.notify();
                }
            } else if this.hovered_host_id.as_deref() == Some(hover_host_id.as_str()) {
                this.hovered_host_id = None;
                cx.notify();
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open_host_menu_id = Some(right_click_host_id.clone());
                this.confirming_delete_host_id = None;
                cx.notify();
            }),
        )
        // Clickable main host body (sibling of the ⋮ popover trigger)
        .child(
            h_flex()
                .id(SharedString::from(format!("arc-host-body-{}", host.id)))
                .cursor_pointer()
                .flex_1()
                .min_w_0()
                .h_full()
                .justify_between()
                .items_center()
                .gap_1p5()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_or_focus_host(&host_id, window, cx);
                }))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .w(px(6.5))
                                .h(px(6.5))
                                .rounded(px(99.))
                                .bg(dot_color),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(if is_active {
                                    pal.ink_primary
                                } else {
                                    pal.ink_secondary
                                })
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
                                    .px_1()
                                    .py(px(0.5))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(pal.subtle_line)
                                    .bg(pal.field_bg)
                                    .font_family("Consolas")
                                    .text_size(px(10.))
                                    .text_color(pal.ink_secondary)
                                    .child("RDP"),
                            )
                        })
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(11.5))
                                .text_color(pal.ink_muted)
                                .child(host.host.clone()),
                        ),
                ),
        )
        // Lazily build the `⋮` popup menu ONLY when hovered or open (zero allocation overhead on idle rows)
        .when(show_host_menu_btn, |this| {
            let popover = build_host_menu_popover(
                &host.id,
                is_rdp,
                is_connected,
                is_menu_open,
                workbench_entity,
                pal,
            );
            this.child(div().flex_none().child(popover))
        })
        .into_any_element()
}

/// Renders the monochrome Arc sidebar with real custom groups on top, top-level ungrouped hosts at bottom,
/// hover-revealed group actions (+ add host in group / edit / delete), and right-click or `⋮` host popup menu.
pub fn render_host_panel(
    workbench: &SnShellWorkbench,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let active_host_id = workbench
        .active_tab()
        .map(|tab| match &tab.descriptor.kind {
            SessionKind::SshRemote { host_id } => host_id.as_str(),
        });

    let open_host_ids: HashSet<&str> = workbench
        .config
        .inventory
        .hosts
        .iter()
        .filter(|h| workbench.is_host_active(&h.id))
        .map(|h| h.id.as_str())
        .collect();

    let query = workbench.host_filter_query.as_str();
    let workbench_entity = cx.entity().downgrade();
    let mut sections: Vec<AnyElement> = Vec::new();

    // 1. Custom groups & their indented child hosts
    for group in &workbench.config.inventory.groups {
        let matched_hosts = workbench.config.inventory.hosts_in_group(&group.id, query);
        if !query.is_empty() && matched_hosts.is_empty() {
            continue;
        }

        let group_id = group.id.clone();
        let hover_group_id = group.id.clone();
        let add_in_group_id = group.id.clone();
        let edit_group_id = group.id.clone();
        let delete_group_id = group.id.clone();
        let is_group_hovered = workbench.hovered_group_id.as_deref() == Some(group.id.as_str());
        let total_hosts_in_group = if query.is_empty() {
            matched_hosts.len()
        } else {
            workbench.config.inventory.hosts_in_group(&group.id, "").len()
        };

        let expanded = group.expanded || !query.is_empty();
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let count = matched_hosts.len();

        let rows: Vec<AnyElement> = if expanded {
            matched_hosts
                .into_iter()
                .map(|host| {
                    render_host_row(
                        workbench,
                        host,
                        active_host_id,
                        &open_host_ids,
                        &workbench_entity,
                        pal,
                        cx,
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        let section = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .id(SharedString::from(format!("arc-grp-{}", group.id)))
                    .cursor_pointer()
                    .h(px(30.))
                    .pl_2()
                    .pr_1()
                    .rounded(px(7.))
                    .justify_between()
                    .items_center()
                    .hover(move |s| s.bg(pal.pill_hover))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            if this.hovered_group_id.as_deref() != Some(hover_group_id.as_str()) {
                                this.hovered_group_id = Some(hover_group_id.clone());
                                cx.notify();
                            }
                        } else if this.hovered_group_id.as_deref() == Some(hover_group_id.as_str())
                        {
                            this.hovered_group_id = None;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_group(&group_id, cx);
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::new(chevron)
                                    .size(px(13.))
                                    .text_color(pal.ink_muted),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal.ink_secondary)
                                    .truncate()
                                    .child(group.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(pal.ink_muted)
                                    .child(format!("{count}")),
                            ),
                    )
                    // Hover-revealed Group Quick Add Host (+), Edit Group, & Delete Group buttons
                    .when(is_group_hovered, |this| {
                        this.child(
                            h_flex()
                                .flex_none()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "add-host-grp-{}",
                                        group.id
                                    )))
                                    .xsmall()
                                    .ghost()
                                    .tooltip("在此分组添加主机")
                                    .icon(IconName::Plus)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_new_host_modal_in_group(
                                            add_in_group_id.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "edit-grp-{}",
                                        group.id
                                    )))
                                    .xsmall()
                                    .ghost()
                                    .tooltip("编辑分组")
                                    .icon(IconName::Settings2)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_edit_group_modal(
                                            &edit_group_id,
                                            false,
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "del-grp-{}",
                                        group.id
                                    )))
                                    .xsmall()
                                    .ghost()
                                    .tooltip("删除分组")
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        if total_hosts_in_group == 0 {
                                            this.delete_group(&delete_group_id, false, window, cx);
                                        } else {
                                            this.open_edit_group_modal(
                                                &delete_group_id,
                                                true,
                                                window,
                                                cx,
                                            );
                                        }
                                    })),
                                ),
                        )
                    }),
            )
            .when(expanded, |this| {
                if rows.is_empty() {
                    this.child(
                        div()
                            .pl_6()
                            .py_1()
                            .text_size(px(12.))
                            .text_color(pal.ink_muted.opacity(0.7))
                            .child("暂无主机"),
                    )
                } else {
                    this.child(v_flex().pl_2().gap_0p5().children(rows))
                }
            })
            .into_any_element();

        sections.push(section);
    }

    // 2. Top-level ungrouped hosts (level 1, rendered at the bottom outside any group header)
    let ungrouped_hosts = workbench.config.inventory.ungrouped_hosts(query);
    if !ungrouped_hosts.is_empty() {
        let bottom_rows: Vec<AnyElement> = ungrouped_hosts
            .into_iter()
            .map(|host| {
                render_host_row(
                    workbench,
                    host,
                    active_host_id,
                    &open_host_ids,
                    &workbench_entity,
                    pal,
                    cx,
                )
            })
            .collect();
        sections.push(v_flex().gap_0p5().children(bottom_rows).into_any_element());
    }

    // 3. Minimal hint only when actively filtering by search keyword with zero matches
    if sections.is_empty() && !query.is_empty() {
        sections.push(
            div()
                .pt_3()
                .px_2()
                .text_size(px(12.))
                .text_color(pal.ink_muted)
                .child("未找到匹配主机")
                .into_any_element(),
        );
    }

    v_flex()
        .w(px(264.))
        .flex_none()
        .h_full()
        .pl_3()
        .pr_2()
        .pt_1p5()
        .pb_1()
        .gap_2p5()
        // Search + "新建分组" + "+ 添加主机" action row
        .child(
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .px_2()
                        .py_0p5()
                        .rounded(px(7.))
                        .border_1()
                        .border_color(pal.subtle_line)
                        .bg(pal.field_bg)
                        .child(
                            Input::new(&workbench.host_search_input)
                                .small()
                                .appearance(false)
                                .cleanable(true)
                                .prefix(
                                    Icon::new(IconName::Search)
                                        .size(px(13.))
                                        .text_color(pal.ink_muted),
                                )
                                .aria_label("搜索主机或 IP"),
                        ),
                )
                .child(
                    Button::new("btn-open-new-group-modal")
                        .small()
                        .secondary()
                        .tooltip("新建分组")
                        .icon(IconName::Folder)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_group_modal(window, cx);
                        })),
                )
                .child(
                    Button::new("btn-open-new-ssh-modal")
                        .small()
                        .primary()
                        .tooltip("添加远程主机 (Ctrl+T)")
                        .icon(IconName::Plus)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_host_modal(window, cx);
                        })),
                ),
        )
        // Monochrome scrollable host & group list
        .child(
            v_flex()
                .id("arc-host-scroll")
                .flex_1()
                .min_h_0()
                .gap_2()
                .overflow_y_scrollbar()
                .children(sections),
        )
        .into_any_element()
}
