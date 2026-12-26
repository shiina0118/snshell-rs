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
use snshell_core::SessionKind;

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Renders the high-contrast Arc sidebar with crisp CJK legibility (`13px~13.5px`) and `+ 新建主机`.
pub fn render_host_panel(
    workbench: &SnShellWorkbench,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let active_host_id = workbench
        .active_tab()
        .and_then(|tab| match &tab.descriptor.kind {
            SessionKind::SshRemote { host_id } => Some(host_id.clone()),
            SessionKind::LocalShell { .. } => None,
        });

    let open_host_ids: Vec<String> = workbench
        .tabs
        .iter()
        .filter_map(|t| match &t.descriptor.kind {
            SessionKind::SshRemote { host_id } => Some(host_id.clone()),
            SessionKind::LocalShell { .. } => None,
        })
        .collect();

    let query = workbench.host_filter_query.clone();
    let mut sections: Vec<AnyElement> = Vec::new();

    for group in &workbench.config.inventory.groups {
        let matched_hosts = workbench
            .config
            .inventory
            .hosts_in_group(&group.id, &query);
        if !query.is_empty() && matched_hosts.is_empty() {
            continue;
        }

        let group_id = group.id.clone();
        let expanded = group.expanded || !query.is_empty();
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let count = matched_hosts.len();

        let mut rows: Vec<AnyElement> = Vec::new();
        if expanded {
            for host in matched_hosts {
                let is_active = active_host_id.as_deref() == Some(host.id.as_str());
                let is_connected = open_host_ids.iter().any(|id| id == &host.id);
                let host_id = host.id.clone();
                let edit_host_id = host.id.clone();

                let dot_color = if is_active || is_connected {
                    pal.emerald
                } else if host.is_demo {
                    pal.ink_muted.opacity(0.65)
                } else {
                    pal.accent
                };

                let row = h_flex()
                    .id(SharedString::from(format!("arc-host-{}", host.id)))
                    .cursor_pointer()
                    .h(px(36.))
                    .px_2p5()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if is_active {
                        pal.pill_active_border
                    } else {
                        gpui_kit::transparent_white()
                    })
                    .justify_between()
                    .items_center()
                    .gap_1p5()
                    .when(is_active, |this| this.bg(pal.pill_active))
                    .when(!is_active, |this| {
                        this.hover(move |s| s.bg(pal.pill_hover))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_or_focus_host(&host_id, cx);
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
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded(px(99.))
                                    .bg(dot_color),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(if is_active {
                                                FontWeight::BOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(if is_active {
                                                pal.ink_primary
                                            } else {
                                                pal.ink_secondary
                                            })
                                            .truncate()
                                            .child(host.name.clone()),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(pal.ink_muted)
                                    .child(host.host.clone()),
                            )
                            .child(
                                Button::new(SharedString::from(format!("edit-host-{}", host.id)))
                                    .xsmall()
                                    .ghost()
                                    .tooltip("编辑凭据 / 连接设置")
                                    .icon(IconName::Settings)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.open_edit_host_modal(&edit_host_id, window, cx);
                                    })),
                            ),
                    )
                    .into_any_element();

                rows.push(row);
            }
        }

        let section = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .id(SharedString::from(format!("arc-grp-{}", group.id)))
                    .cursor_pointer()
                    .h(px(30.))
                    .px_2()
                    .rounded(px(7.))
                    .justify_between()
                    .items_center()
                    .hover(move |s| s.bg(pal.pill_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_group(&group_id, cx);
                    }))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(chevron)
                                    .size(px(13.))
                                    .text_color(pal.ink_secondary),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal.ink_secondary)
                                    .child(group.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(pal.ink_muted)
                            .child(format!("{count}")),
                    ),
            )
            .when(expanded, |this| this.child(v_flex().gap_0p5().children(rows)))
            .into_any_element();

        sections.push(section);
    }

    v_flex()
        .w(px(252.))
        .flex_none()
        .h_full()
        .pl_3()
        .pr_2()
        .pt_1p5()
        .pb_1()
        .gap_2p5()
        // Search + "+ 新建主机" action row
        .child(
            h_flex()
                .gap_1p5()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .px_2()
                        .py_0p5()
                        .rounded(px(8.))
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
                                        .size(px(13.5))
                                        .text_color(pal.ink_muted),
                                )
                                .aria_label("搜索主机或 IP"),
                        ),
                )
                .child(
                    Button::new("btn-open-new-ssh-modal")
                        .small()
                        .primary()
                        .tooltip("新建真实 SSH 主机")
                        .icon(IconName::Plus)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_host_modal(window, cx);
                        })),
                ),
        )
        // High-contrast scrollable host list
        .child(
            v_flex()
                .id("arc-host-scroll")
                .flex_1()
                .min_h_0()
                .gap_2p5()
                .overflow_y_scrollbar()
                .children(sections),
        )
        .into_any_element()
}
