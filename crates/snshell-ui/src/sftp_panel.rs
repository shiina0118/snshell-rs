use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    progress::Progress,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_sftp::{RemoteFileKind, TransferDirection, TransferStatus, resolve_posix_path};

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Renders the high-contrast lightweight right-hand SFTP slide-out drawer.
pub fn render_sftp_drawer(
    workbench: &SnShellWorkbench,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let Some(active_tab) = workbench.active_tab() else {
        return div().into_any_element();
    };

    let current_dir = active_tab.sftp_dir.clone();
    let follow_cwd = active_tab.descriptor.follow_terminal_cwd;
    let parent_dir = resolve_posix_path(&current_dir, "..");

    let file_rows: Vec<AnyElement> = active_tab
        .sftp_entries
        .iter()
        .enumerate()
        .map(|(ix, entry)| {
            let is_dir = entry.kind.is_dir_like();
            let target_path = entry.full_path.clone();
            let dl_name = entry.name.clone();
            let dl_path = entry.full_path.clone();
            let dl_size = entry.size_bytes;

            let (icon_name, icon_color) = match entry.kind {
                RemoteFileKind::ParentDir => (IconName::ArrowUp, pal.ink_secondary),
                RemoteFileKind::Directory => (IconName::Folder, pal.accent),
                RemoteFileKind::RegularFile | RemoteFileKind::Symlink => {
                    (IconName::FileText, pal.ink_muted)
                }
            };

            h_flex()
                .id(SharedString::from(format!("arc-sftp-item-{ix}")))
                .h(px(32.))
                .px_2p5()
                .rounded(px(7.))
                .items_center()
                .justify_between()
                .gap_2()
                .when(is_dir, |this| this.cursor_pointer())
                .hover(move |s| s.bg(pal.pill_hover))
                .when(is_dir, |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate_sftp(target_path.clone(), cx);
                    }))
                })
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(icon_name)
                                .size(px(14.))
                                .text_color(icon_color),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(if is_dir {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(pal.ink_primary)
                                .truncate()
                                .child(entry.name.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .when(!is_dir, |this| {
                            this.child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(pal.ink_muted)
                                    .child(entry.human_size()),
                            )
                            .child(
                                Button::new(SharedString::from(format!("arc-dl-{ix}")))
                                    .xsmall()
                                    .ghost()
                                    .tooltip("下载文件")
                                    .icon(IconName::ArrowDown)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.download_remote_file(
                                            dl_name.clone(),
                                            dl_path.clone(),
                                            dl_size,
                                            cx,
                                        );
                                    })),
                            )
                        }),
                )
                .into_any_element()
        })
        .collect();

    let active_transfers: Vec<AnyElement> = workbench
        .transfer_queue
        .items()
        .iter()
        .take(2)
        .enumerate()
        .map(|(ix, item)| {
            let pct = item.progress_percent();
            let dir_icon = match item.direction {
                TransferDirection::Upload => IconName::ArrowUp,
                TransferDirection::Download => IconName::ArrowDown,
            };
            let is_done = item.status == TransferStatus::Completed;

            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Icon::new(dir_icon)
                                        .size(px(12.))
                                        .text_color(if is_done { pal.emerald } else { pal.accent }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(pal.ink_secondary)
                                        .truncate()
                                        .child(item.file_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(11.5))
                                .text_color(pal.ink_muted)
                                .child(if is_done {
                                    "完成".to_string()
                                } else {
                                    format!("{:.0}%", pct)
                                }),
                        ),
                )
                .child(
                    Progress::new(SharedString::from(format!("arc-xfer-{ix}")))
                        .xsmall()
                        .value(pct)
                        .color(if is_done { pal.emerald } else { pal.accent }),
                )
                .into_any_element()
        })
        .collect();

    v_flex()
        .w(px(312.))
        .flex_none()
        .h_full()
        .bg(pal.drawer_bg)
        .border_l_1()
        .border_color(pal.subtle_line)
        .child(
            h_flex()
                .h(px(38.))
                .px_3()
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(pal.subtle_line)
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Icon::new(IconName::FolderOpen)
                                .size(px(14.))
                                .text_color(pal.accent),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.ink_primary)
                                .child("SFTP 文件"),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("arc-sftp-follow")
                                .xsmall()
                                .outline()
                                .selected(follow_cwd)
                                .tooltip("跟随终端 OSC7/标题目录自动跳转")
                                .label(if follow_cwd { "路径跟随: 开" } else { "路径跟随: 关" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_path_follow(cx);
                                })),
                        )
                        .child(
                            Button::new("arc-sftp-close")
                                .xsmall()
                                .ghost()
                                .tooltip("收起面板 (Ctrl+E)")
                                .icon(IconName::Close)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.layout.show_sftp_panel = false;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            h_flex()
                .px_2p5()
                .py_1p5()
                .gap_1p5()
                .items_center()
                .border_b_1()
                .border_color(pal.subtle_line)
                .child(
                    Button::new("arc-sftp-up")
                        .xsmall()
                        .ghost()
                        .tooltip("上级目录")
                        .icon(IconName::ArrowUp)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.navigate_sftp(parent_dir.clone(), cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .px_2p5()
                        .py_1()
                        .rounded(px(6.))
                        .bg(pal.field_bg)
                        .font_family("Consolas")
                        .text_size(px(12.5))
                        .text_color(pal.ink_primary)
                        .truncate()
                        .child(current_dir),
                ),
        )
        .child(
            v_flex()
                .id("arc-sftp-list-scroll")
                .flex_1()
                .min_h_0()
                .p_1p5()
                .gap_0p5()
                .overflow_y_scrollbar()
                .children(file_rows),
        )
        .when(!active_transfers.is_empty(), |this| {
            this.child(
                v_flex()
                    .px_3()
                    .py_2()
                    .gap_1p5()
                    .border_t_1()
                    .border_color(pal.subtle_line)
                    .children(active_transfers),
            )
        })
        .into_any_element()
}
