use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    progress::Progress,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_sftp::{RemoteFileKind, TransferDirection, TransferStatus, resolve_posix_path};

use crate::{
    palette::ArcPalette,
    sftp_menu::SftpClipboardMode,
    workbench::SnShellWorkbench,
};

/// Renders the resizable right-hand live SFTP drawer with drag-to-resize left handle,
/// explicit Upload button, OS external file drag-and-drop upload, editable remote path bar,
/// and live streaming transfer progress.
pub fn render_sftp_drawer(
    workbench: &SnShellWorkbench,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let Some(active_tab) = workbench.active_tab() else {
        return div().into_any_element();
    };

    let drawer_width = workbench.config.layout.sftp_panel_width.clamp(240.0, 680.0);
    let is_resizing = workbench.resizing_sftp_start.is_some();
    let current_dir = active_tab.sftp_dir.clone();
    let is_loading = active_tab.sftp_loading;
    let dir_error = active_tab.sftp_error.clone();
    let follow_cwd = active_tab.descriptor.follow_terminal_cwd;
    let active_host_id = active_tab.host_id.clone();
    let parent_dir = resolve_posix_path(&current_dir, "..");
    let refresh_dir = current_dir.clone();
    let blank_ctx_dir = current_dir.clone();
    let open_ctx_path = workbench
        .sftp_context_menu
        .as_ref()
        .and_then(|m| m.targeted_entry_path())
        .map(str::to_string);
    let cut_source_path = workbench
        .sftp_clipboard
        .as_ref()
        .filter(|c| c.host_id == active_host_id && c.mode == SftpClipboardMode::Cut)
        .map(|c| c.source_path.clone());
    let clipboard_hint = workbench
        .sftp_clipboard
        .as_ref()
        .filter(|c| c.host_id == active_host_id)
        .map(|c| match c.mode {
            SftpClipboardMode::Copy => format!("已复制「{}」· 右键可粘贴", c.name),
            SftpClipboardMode::Cut => format!("已剪切「{}」· 右键可粘贴移动", c.name),
        });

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
            let ctx_entry = entry.clone();
            let ctx_fallback_dir = current_dir.clone();
            let is_ctx_target = open_ctx_path.as_deref() == Some(entry.full_path.as_str());
            let is_cut_item = cut_source_path.as_deref() == Some(entry.full_path.as_str());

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
                .when(is_cut_item, |this| this.opacity(0.55))
                .when(is_ctx_target, |this| this.bg(pal.pill_hover))
                .when(!is_ctx_target, |this| {
                    this.hover(move |s| s.bg(pal.pill_hover))
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if ctx_entry.kind == RemoteFileKind::ParentDir {
                            this.open_sftp_blank_context_menu(
                                ctx_fallback_dir.clone(),
                                ev.position,
                                cx,
                            );
                        } else {
                            this.open_sftp_entry_context_menu(
                                ctx_entry.clone(),
                                ev.position,
                                cx,
                            );
                        }
                    }),
                )
                .when(is_dir, |this| {
                    this.on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate_sftp(target_path.clone(), Some(window), cx);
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
                                    .tooltip("下载文件到本地")
                                    .icon(Icon::empty().path("icons/download.svg"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.prompt_and_download_remote_file(
                                            dl_name.clone(),
                                            dl_path.clone(),
                                            dl_size,
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                        }),
                )
                .into_any_element()
        })
        .collect();

    let has_finished_transfers = workbench.transfer_queue.items().iter().any(|i| {
        matches!(
            i.status,
            TransferStatus::Completed | TransferStatus::Failed(_)
        )
    });

    let active_transfers: Vec<AnyElement> = workbench
        .transfer_queue
        .items()
        .iter()
        .take(3)
        .enumerate()
        .map(|(ix, item)| {
            let pct = item.progress_percent();
            let dir_icon = match item.direction {
                TransferDirection::Upload => IconName::ArrowUp,
                TransferDirection::Download => IconName::ArrowDown,
            };
            let is_done = item.status == TransferStatus::Completed;
            let fail_reason = match &item.status {
                TransferStatus::Failed(err) => Some(err.clone()),
                _ => None,
            };
            let status_color = if fail_reason.is_some() {
                pal.danger
            } else if is_done {
                pal.emerald
            } else {
                pal.accent
            };

            let status_label = if let Some(err) = &fail_reason {
                format!("失败: {err}")
            } else if is_done {
                "完成".to_string()
            } else if item.speed_mbps >= 0.05 {
                format!("{:.1} MB/s · {:.0}%", item.speed_mbps, pct)
            } else {
                format!("{:.0}%", pct)
            };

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
                                .child(Icon::new(dir_icon).size(px(12.)).text_color(status_color))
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
                                .flex_none()
                                .max_w(px(150.))
                                .truncate()
                                .font_family("Consolas")
                                .text_size(px(11.))
                                .text_color(if fail_reason.is_some() {
                                    pal.danger
                                } else {
                                    pal.ink_muted
                                })
                                .child(status_label),
                        ),
                )
                .child(
                    Progress::new(SharedString::from(format!("arc-xfer-{ix}")))
                        .xsmall()
                        .value(if fail_reason.is_some() { 100.0 } else { pct })
                        .color(status_color),
                )
                .into_any_element()
        })
        .collect();
    let has_transfers = !active_transfers.is_empty();

    h_flex()
        .id("arc-sftp-drawer-root")
        .w(px(drawer_width))
        .flex_none()
        .h_full()
        .rounded_tr(px(12.))
        .rounded_br(px(12.))
        .bg(pal.drawer_bg)
        // Drag-and-drop external files from OS Explorer / Desktop onto anywhere in the SFTP panel
        .drag_over::<ExternalPaths>(move |style, _, _, _| {
            style.bg(pal.pill_hover).border_color(pal.emerald)
        })
        .on_drop(cx.listener(|this, external: &ExternalPaths, _, cx| {
            this.upload_local_paths_to_active_sftp(external.paths().to_vec(), cx);
        }))
        // 1. Left interactive drag-resize handle (`6px` hit zone, crisp hairline visually)
        .child(
            div()
                .id("arc-sftp-resize-handle")
                .w(px(6.))
                .flex_none()
                .h_full()
                .cursor(CursorStyle::ResizeLeftRight)
                .flex()
                .justify_start()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.resizing_sftp_start = Some((
                            ev.position.x.as_f32(),
                            this.config.layout.sftp_panel_width.clamp(240.0, 680.0),
                        ));
                        cx.notify();
                    }),
                )
                .hover(move |s| s.bg(pal.pill_active_border.opacity(0.45)))
                .child(
                    div()
                        .w(if is_resizing { px(2.) } else { px(1.) })
                        .h_full()
                        .bg(if is_resizing {
                            pal.ink_primary
                        } else {
                            pal.subtle_line
                        }),
                ),
        )
        // 2. Main SFTP drawer body
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                // Top Header Bar: Title + Upload Button + Path Follow + Close
                .child(
                    h_flex()
                        .h(px(38.))
                        .pl_2()
                        .pr_2p5()
                        .justify_between()
                        .items_center()
                        .border_b_1()
                        .border_color(pal.subtle_line)
                        .child(
                            h_flex()
                                .min_w_0()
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
                                        .truncate()
                                        .child("SFTP 文件"),
                                )
                                .when(is_loading, |row| {
                                    row.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(pal.ink_muted)
                                            .child("读取中..."),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("arc-sftp-upload")
                                        .xsmall()
                                        .primary()
                                        .tooltip("选择本地文件上传到当前目录（也支持直接拖入文件）")
                                        .icon(Icon::empty().path("icons/upload.svg"))
                                        .label("上传")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.prompt_and_upload_files(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("arc-sftp-follow")
                                        .xsmall()
                                        .outline()
                                        .selected(follow_cwd)
                                        .tooltip("跟随终端目录自动跳转")
                                        .label(if follow_cwd { "跟随" } else { "固定" })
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
                                            let _ = this.config.save_default();
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                // Editable Address Navigation Bar: Up + Remote Path Input (Enter to jump) + Refresh
                .child(
                    h_flex()
                        .pl_1p5()
                        .pr_2()
                        .py_1p5()
                        .gap_1()
                        .items_center()
                        .border_b_1()
                        .border_color(pal.subtle_line)
                        .child(
                            Button::new("arc-sftp-up")
                                .xsmall()
                                .ghost()
                                .tooltip("返回上级目录")
                                .icon(IconName::ArrowUp)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.navigate_sftp(parent_dir.clone(), Some(window), cx);
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_2()
                                .py_0p5()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(pal.subtle_line)
                                .bg(pal.field_bg)
                                .font_family("Consolas")
                                .child(
                                    Input::new(&workbench.sftp_path_input)
                                        .xsmall()
                                        .appearance(false),
                                ),
                        )
                        .child(
                            Button::new("arc-sftp-refresh")
                                .xsmall()
                                .ghost()
                                .tooltip("刷新当前远端目录")
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.navigate_sftp(refresh_dir.clone(), Some(window), cx);
                                })),
                        ),
                )
                // Optional inline directory error banner
                .when_some(dir_error, |this, err| {
                    this.child(
                        div()
                            .mx_2()
                            .mt_1p5()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(6.))
                            .bg(pal.field_bg)
                            .border_1()
                            .border_color(pal.subtle_line)
                            .text_size(px(11.5))
                            .text_color(pal.danger)
                            .child(err),
                    )
                })
                // Scrollable remote directory entry list
                .child(
                    v_flex()
                        .id("arc-sftp-list-scroll")
                        .flex_1()
                        .min_h_0()
                        .p_1p5()
                        .gap_0p5()
                        .overflow_y_scrollbar()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.open_sftp_blank_context_menu(
                                    blank_ctx_dir.clone(),
                                    ev.position,
                                    cx,
                                );
                            }),
                        )
                        .children(file_rows),
                )
                // Footer: either active/recent transfers or subtle drag-drop upload hint
                .when(has_transfers, |this| {
                    this.child(
                        v_flex()
                            .px_2p5()
                            .py_2()
                            .gap_1p5()
                            .border_t_1()
                            .border_color(pal.subtle_line)
                            .when(has_finished_transfers, |box_el| {
                                box_el.child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(pal.ink_muted)
                                                .child("文件传输"),
                                        )
                                        .child(
                                            Button::new("arc-sftp-clear-xfer")
                                                .xsmall()
                                                .ghost()
                                                .label("清除记录")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.transfer_queue.clear_finished();
                                                    cx.notify();
                                                })),
                                        ),
                                )
                            })
                            .children(active_transfers),
                    )
                })
                .when(!has_transfers, |this| {
                    this.child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .border_t_1()
                            .border_color(pal.subtle_line)
                            .text_size(px(11.))
                            .text_color(pal.ink_muted)
                            .truncate()
                            .child(clipboard_hint.unwrap_or_else(|| {
                                "右键文件可管理 · 支持直接拖入本地文件上传".to_string()
                            })),
                    )
                }),
        )
        .into_any_element()
}
