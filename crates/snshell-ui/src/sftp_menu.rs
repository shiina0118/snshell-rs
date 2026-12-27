use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use snshell_sftp::{RemoteEntry, RemoteFileKind};

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SftpClipboardMode {
    Copy,
    Cut,
}

#[derive(Debug, Clone)]
pub struct SftpClipboardItem {
    pub host_id: String,
    pub source_path: String,
    pub name: String,
    pub is_dir: bool,
    pub mode: SftpClipboardMode,
}

#[derive(Debug, Clone)]
pub enum SftpContextMenuTarget {
    Entry(RemoteEntry),
    BlankArea { current_dir: String },
}

#[derive(Debug, Clone)]
pub struct SftpContextMenuState {
    pub position: Point<Pixels>,
    pub target: SftpContextMenuTarget,
    pub confirming_delete: bool,
}

impl SftpContextMenuState {
    pub fn targeted_entry_path(&self) -> Option<&str> {
        match &self.target {
            SftpContextMenuTarget::Entry(entry) => Some(entry.full_path.as_str()),
            SftpContextMenuTarget::BlankArea { .. } => None,
        }
    }
}

pub enum SftpActionModal {
    Rename {
        entry: RemoteEntry,
        name_input: Entity<InputState>,
        validation_error: Option<String>,
        _subscriptions: Vec<Subscription>,
    },
    Chmod {
        entry: RemoteEntry,
        mode_bits: u16,
        mode_input: Entity<InputState>,
        recursive: bool,
        validation_error: Option<String>,
        _subscriptions: Vec<Subscription>,
    },
    CreateEntry {
        parent_dir: String,
        is_dir: bool,
        name_input: Entity<InputState>,
        validation_error: Option<String>,
        _subscriptions: Vec<Subscription>,
    },
}

fn format_symbolic_rwx(mode_bits: u16) -> String {
    let mut out = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let triad = (mode_bits >> shift) & 0o7;
        out.push(if triad & 4 != 0 { 'r' } else { '-' });
        out.push(if triad & 2 != 0 { 'w' } else { '-' });
        out.push(if triad & 1 != 0 { 'x' } else { '-' });
    }
    out
}

/// Renders the Arc-styled floating SFTP right-click context menu, anchored at the mouse cursor
/// and snapped safely inside the window bounds.
pub fn render_sftp_context_menu(
    workbench: &SnShellWorkbench,
    menu: &SftpContextMenuState,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let active_host_id = workbench.active_tab().map(|t| t.host_id.as_str());
    let active_dir = workbench
        .active_tab()
        .map(|t| t.sftp_dir.clone())
        .unwrap_or_else(|| "/".into());

    let clip_for_host = workbench
        .sftp_clipboard
        .as_ref()
        .filter(|clip| active_host_id == Some(clip.host_id.as_str()))
        .cloned();

    let menu_item = |id: &'static str,
                     icon_path: &'static str,
                     label: &'static str,
                     badge: Option<String>,
                     text_color: Hsla,
                     icon_color: Hsla,
                     enabled: bool| {
        h_flex()
            .id(id)
            .h(px(30.))
            .px_2p5()
            .rounded(px(6.))
            .items_center()
            .justify_between()
            .gap_2()
            .when(enabled, |this| {
                this.cursor_pointer().hover(move |s| s.bg(pal.pill_hover))
            })
            .when(!enabled, |this| this.opacity(0.45))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::empty()
                            .path(icon_path)
                            .size(px(14.))
                            .text_color(icon_color),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(text_color)
                            .truncate()
                            .child(label),
                    ),
            )
            .when_some(badge, |row, txt| {
                row.child(
                    div()
                        .flex_none()
                        .max_w(px(68.))
                        .truncate()
                        .font_family("Consolas")
                        .text_size(px(11.))
                        .text_color(pal.ink_muted)
                        .child(txt),
                )
            })
    };

    let divider = || div().h(px(1.)).my_1().mx_1().bg(pal.subtle_line);

    let card = match &menu.target {
        SftpContextMenuTarget::Entry(entry) => {
            let entry_open = entry.clone();
            let entry_cd = entry.clone();
            let entry_copy = entry.clone();
            let entry_cut = entry.clone();
            let entry_copy_path = entry.clone();
            let entry_rename = entry.clone();
            let entry_chmod = entry.clone();
            let entry_delete = entry.clone();

            let is_dir = entry.kind == RemoteFileKind::Directory;
            let paste_target_dir = if is_dir {
                entry.full_path.clone()
            } else {
                active_dir.clone()
            };
            let paste_label = if is_dir { "粘贴到该目录" } else { "粘贴" };
            let paste_badge = clip_for_host.as_ref().map(|c| match c.mode {
                SftpClipboardMode::Copy => "复制".to_string(),
                SftpClipboardMode::Cut => "移动".to_string(),
            });
            let can_paste = clip_for_host.is_some();
            let perm_badge = Some(entry.octal_mode_string());
            let confirming_del = menu.confirming_delete;

            v_flex()
                .id("sftp-context-menu-card")
                .occlude()
                .w(if confirming_del { px(208.) } else { px(190.) })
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
                // Group 1: Open / Download (+ CD in terminal for folders)
                .child(
                    menu_item(
                        "sftp-ctx-primary",
                        if is_dir {
                            "icons/folder-open.svg"
                        } else {
                            "icons/download.svg"
                        },
                        if is_dir { "打开目录" } else { "下载到本地" },
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_sftp_context_menu(cx);
                        if entry_open.kind == RemoteFileKind::Directory {
                            this.navigate_sftp(entry_open.full_path.clone(), Some(window), cx);
                        } else {
                            this.prompt_and_download_remote_file(
                                entry_open.name.clone(),
                                entry_open.full_path.clone(),
                                entry_open.size_bytes,
                                window,
                                cx,
                            );
                        }
                    })),
                )
                .when(is_dir, |menu_col| {
                    menu_col.child(
                        menu_item(
                            "sftp-ctx-cd-dir",
                            "icons/square-terminal.svg",
                            "终端进入此目录",
                            None,
                            pal.ink_primary,
                            pal.ink_secondary,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.cd_terminal_to_sftp_dir(entry_cd.full_path.clone(), window, cx);
                        })),
                    )
                })
                .child(divider())
                // Group 2: Copy / Cut / Paste / Copy Path
                .child(
                    menu_item(
                        "sftp-ctx-copy",
                        "icons/copy.svg",
                        "复制",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_sftp_clipboard(&entry_copy, SftpClipboardMode::Copy, cx);
                    })),
                )
                .child(
                    menu_item(
                        "sftp-ctx-cut",
                        "icons/scissors.svg",
                        "剪切",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_sftp_clipboard(&entry_cut, SftpClipboardMode::Cut, cx);
                    })),
                )
                .child(
                    menu_item(
                        "sftp-ctx-paste",
                        "icons/clipboard-paste.svg",
                        paste_label,
                        paste_badge,
                        pal.ink_primary,
                        pal.ink_secondary,
                        can_paste,
                    )
                    .when(can_paste, |item| {
                        let target_dir = paste_target_dir.clone();
                        item.on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.paste_sftp_clipboard_into(target_dir.clone(), cx);
                        }))
                    }),
                )
                .child(
                    menu_item(
                        "sftp-ctx-copy-path",
                        "icons/link-2.svg",
                        "复制路径",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_sftp_context_menu(cx);
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            entry_copy_path.full_path.clone(),
                        ));
                        this.show_clipboard_feedback("已复制远端路径", cx);
                    })),
                )
                .child(divider())
                // Group 3: Rename / Permissions
                .child(
                    menu_item(
                        "sftp-ctx-rename",
                        "icons/pencil-line.svg",
                        "重命名",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_sftp_rename_modal(entry_rename.clone(), window, cx);
                    })),
                )
                .child(
                    menu_item(
                        "sftp-ctx-chmod",
                        "icons/lock.svg",
                        "权限设置",
                        perm_badge,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_sftp_chmod_modal(entry_chmod.clone(), window, cx);
                    })),
                )
                .child(divider())
                // Group 4: Delete (inline 2-step confirmation matching host_panel.rs)
                .when(!confirming_del, |this| {
                    this.child(
                        menu_item(
                            "sftp-ctx-delete",
                            "icons/trash.svg",
                            "删除",
                            None,
                            pal.danger,
                            pal.danger,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(m) = &mut this.sftp_context_menu {
                                m.confirming_delete = true;
                                cx.notify();
                            }
                        })),
                    )
                })
                .when(confirming_del, |this| {
                    let confirm_text = if is_dir {
                        "确认永久删除该文件夹及内容？"
                    } else {
                        "确认永久删除该文件？"
                    };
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
                                    .child(confirm_text),
                            )
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_1()
                                    .child(
                                        Button::new("sftp-ctx-del-cancel")
                                            .xsmall()
                                            .secondary()
                                            .label("取消")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                cx.stop_propagation();
                                                if let Some(m) = &mut this.sftp_context_menu {
                                                    m.confirming_delete = false;
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("sftp-ctx-del-confirm")
                                            .xsmall()
                                            .danger()
                                            .label("确认删除")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.delete_sftp_entry(entry_delete.clone(), cx);
                                            })),
                                    ),
                            ),
                    )
                })
        }
        SftpContextMenuTarget::BlankArea { current_dir } => {
            let dir_mkdir = current_dir.clone();
            let dir_touch = current_dir.clone();
            let dir_paste = current_dir.clone();
            let dir_copy_path = current_dir.clone();
            let dir_cd = current_dir.clone();
            let dir_refresh = current_dir.clone();
            let can_paste = clip_for_host.is_some();
            let paste_badge = clip_for_host.as_ref().map(|c| match c.mode {
                SftpClipboardMode::Copy => "复制".to_string(),
                SftpClipboardMode::Cut => "移动".to_string(),
            });

            v_flex()
                .id("sftp-blank-context-menu-card")
                .occlude()
                .w(px(190.))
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
                // Group 1: Create & Upload
                .child(
                    menu_item(
                        "sftp-blank-mkdir",
                        "icons/folder-plus.svg",
                        "新建文件夹",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_sftp_create_modal(dir_mkdir.clone(), true, window, cx);
                    })),
                )
                .child(
                    menu_item(
                        "sftp-blank-touch",
                        "icons/file-plus.svg",
                        "新建文件",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_sftp_create_modal(dir_touch.clone(), false, window, cx);
                    })),
                )
                .child(
                    menu_item(
                        "sftp-blank-upload",
                        "icons/upload.svg",
                        "上传本地文件",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_sftp_context_menu(cx);
                        this.prompt_and_upload_files(window, cx);
                    })),
                )
                .child(divider())
                // Group 2: Paste & Copy Current Path
                .child(
                    menu_item(
                        "sftp-blank-paste",
                        "icons/clipboard-paste.svg",
                        "粘贴",
                        paste_badge,
                        pal.ink_primary,
                        pal.ink_secondary,
                        can_paste,
                    )
                    .when(can_paste, |item| {
                        item.on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.paste_sftp_clipboard_into(dir_paste.clone(), cx);
                        }))
                    }),
                )
                .child(
                    menu_item(
                        "sftp-blank-copy-dir",
                        "icons/link-2.svg",
                        "复制当前路径",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_sftp_context_menu(cx);
                        cx.write_to_clipboard(ClipboardItem::new_string(dir_copy_path.clone()));
                        this.show_clipboard_feedback("已复制当前目录路径", cx);
                    })),
                )
                .child(divider())
                // Group 3: Terminal CD & Refresh
                .child(
                    menu_item(
                        "sftp-blank-cd",
                        "icons/square-terminal.svg",
                        "终端进入此目录",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.cd_terminal_to_sftp_dir(dir_cd.clone(), window, cx);
                    })),
                )
                .child(
                    menu_item(
                        "sftp-blank-refresh",
                        "icons/refresh-cw.svg",
                        "刷新目录",
                        None,
                        pal.ink_primary,
                        pal.ink_secondary,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_sftp_context_menu(cx);
                        this.navigate_sftp(dir_refresh.clone(), Some(window), cx);
                    })),
                )
        }
    };

    deferred(
        div()
            .id("sftp-context-menu-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_sftp_context_menu(cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.close_sftp_context_menu(cx);
                    cx.stop_propagation();
                }),
            )
            .on_scroll(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    this.close_sftp_context_menu(cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                anchored()
                    .position(menu.position)
                    .snap_to_window_with_margin(px(8.))
                    .anchor(Anchor::TopLeft)
                    .child(card),
            ),
    )
    .with_priority(95)
    .into_any_element()
}

/// Renders the Arc-styled modal dialog for SFTP Rename, Permissions (chmod), and Create Folder/File.
pub fn render_sftp_action_modal(
    modal: &SftpActionModal,
    pal: ArcPalette,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let field_label = |txt: &'static str| {
        div()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(pal.ink_secondary)
            .child(txt)
    };

    let (title_icon_path, title_text, card_width, body): (&'static str, &'static str, f32, AnyElement) =
        match modal {
            SftpActionModal::Rename {
                entry,
                name_input,
                validation_error,
                ..
            } => {
                let body = v_flex()
                    .gap_3()
                    .child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(pal.subtle_line)
                            .bg(pal.field_bg)
                            .font_family("Consolas")
                            .text_size(px(11.5))
                            .text_color(pal.ink_muted)
                            .truncate()
                            .child(entry.full_path.clone()),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(field_label("新名称 *"))
                            .child(Input::new(name_input).small().cleanable(true)),
                    )
                    .when_some(validation_error.clone(), |d, err| {
                        d.child(div().text_size(px(12.)).text_color(pal.danger).child(err))
                    })
                    .child(
                        h_flex()
                            .pt_1()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("sftp-rename-cancel")
                                    .small()
                                    .secondary()
                                    .label("取消")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_sftp_modal(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("sftp-rename-submit")
                                    .small()
                                    .primary()
                                    .label("确认重命名")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_sftp_modal(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element();
                ("icons/pencil-line.svg", "重命名", 420.0, body)
            }
            SftpActionModal::CreateEntry {
                parent_dir,
                is_dir,
                name_input,
                validation_error,
                ..
            } => {
                let (icon, title, label) = if *is_dir {
                    ("icons/folder-plus.svg", "新建文件夹", "文件夹名称 *")
                } else {
                    ("icons/file-plus.svg", "新建文件", "文件名称 *")
                };
                let body = v_flex()
                    .gap_3()
                    .child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(pal.subtle_line)
                            .bg(pal.field_bg)
                            .font_family("Consolas")
                            .text_size(px(11.5))
                            .text_color(pal.ink_muted)
                            .truncate()
                            .child(format!("位置: {parent_dir}")),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(field_label(label))
                            .child(Input::new(name_input).small().cleanable(true)),
                    )
                    .when_some(validation_error.clone(), |d, err| {
                        d.child(div().text_size(px(12.)).text_color(pal.danger).child(err))
                    })
                    .child(
                        h_flex()
                            .pt_1()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("sftp-create-cancel")
                                    .small()
                                    .secondary()
                                    .label("取消")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_sftp_modal(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("sftp-create-submit")
                                    .small()
                                    .primary()
                                    .label("立即创建")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_sftp_modal(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element();
                (icon, title, 420.0, body)
            }
            SftpActionModal::Chmod {
                entry,
                mode_bits,
                mode_input,
                recursive,
                validation_error,
                ..
            } => {
                let bits = *mode_bits;
                let is_dir = entry.kind == RemoteFileKind::Directory;
                let is_recursive = *recursive;
                let rwx_preview = format_symbolic_rwx(bits);

                let rows_spec: [(&'static str, &'static str, u16, u16, u16); 3] = [
                    ("owner", "所有者 (Owner)", 0o400, 0o200, 0o100),
                    ("group", "用户组 (Group)", 0o040, 0o020, 0o010),
                    ("other", "其他用户 (Other)", 0o004, 0o002, 0o001),
                ];

                let matrix_rows: Vec<AnyElement> = rows_spec
                    .into_iter()
                    .map(|(key, row_label, r_bit, w_bit, x_bit)| {
                        let perm_toggle =
                            |id: String, label: &'static str, mask: u16, active: bool| {
                                Button::new(SharedString::from(id))
                                    .xsmall()
                                    .outline()
                                    .selected(active)
                                    .label(label)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.toggle_sftp_chmod_bit(mask, window, cx);
                                    }))
                            };
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(124.))
                                    .text_size(px(12.5))
                                    .text_color(pal.ink_secondary)
                                    .child(row_label),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(perm_toggle(
                                        format!("chmod-{key}-r"),
                                        "读取 (4)",
                                        r_bit,
                                        bits & r_bit != 0,
                                    ))
                                    .child(perm_toggle(
                                        format!("chmod-{key}-w"),
                                        "写入 (2)",
                                        w_bit,
                                        bits & w_bit != 0,
                                    ))
                                    .child(perm_toggle(
                                        format!("chmod-{key}-x"),
                                        "执行 (1)",
                                        x_bit,
                                        bits & x_bit != 0,
                                    )),
                            )
                            .into_any_element()
                    })
                    .collect();

                let presets: [(&'static str, u16); 4] = [
                    ("644", 0o644),
                    ("755", 0o755),
                    ("600", 0o600),
                    ("777", 0o777),
                ];
                let preset_buttons: Vec<AnyElement> = presets
                    .into_iter()
                    .map(|(label, val)| {
                        let active = (bits & 0o777) == val && (bits >> 9) == 0;
                        Button::new(SharedString::from(format!("chmod-preset-{label}")))
                            .xsmall()
                            .outline()
                            .selected(active)
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_sftp_chmod_preset(val, window, cx);
                            }))
                            .into_any_element()
                    })
                    .collect();

                let meta_line = if entry.owner.is_empty() {
                    format!("{} · 当前 {}", entry.full_path, entry.permissions)
                } else {
                    format!(
                        "{} · {} · {}",
                        entry.full_path, entry.permissions, entry.owner
                    )
                };

                let body = v_flex()
                    .gap_3()
                    .child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(pal.subtle_line)
                            .bg(pal.field_bg)
                            .font_family("Consolas")
                            .text_size(px(11.5))
                            .text_color(pal.ink_muted)
                            .truncate()
                            .child(meta_line),
                    )
                    // 3x3 permission matrix
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(pal.subtle_line)
                            .bg(pal.field_bg)
                            .children(matrix_rows),
                    )
                    // Octal value + symbolic preview + quick presets
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(field_label("八进制权限"))
                                    .child(
                                        div()
                                            .w(px(82.))
                                            .font_family("Consolas")
                                            .child(Input::new(mode_input).small()),
                                    )
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(12.))
                                            .text_color(pal.ink_muted)
                                            .child(rwx_preview),
                                    ),
                            )
                            .child(h_flex().items_center().gap_1().children(preset_buttons)),
                    )
                    // Optional recursive toggle for directories
                    .when(is_dir, |col| {
                        col.child(
                            h_flex()
                                .id("chmod-recursive-toggle")
                                .cursor_pointer()
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(7.))
                                .border_1()
                                .border_color(pal.subtle_line)
                                .bg(pal.field_bg)
                                .items_center()
                                .justify_between()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(SftpActionModal::Chmod { recursive, .. }) =
                                        &mut this.sftp_modal
                                    {
                                        *recursive = !*recursive;
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(pal.ink_secondary)
                                        .child("递归应用到所有子目录与文件 (chmod -R)"),
                                )
                                .child(
                                    div()
                                        .w(px(18.))
                                        .h(px(18.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(if is_recursive {
                                            pal.accent
                                        } else {
                                            pal.subtle_line
                                        })
                                        .when(is_recursive, |d| d.bg(pal.pill_active))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(is_recursive, |d| {
                                            d.child(
                                                Icon::new(IconName::Check)
                                                    .size(px(12.))
                                                    .text_color(pal.ink_primary),
                                            )
                                        }),
                                ),
                        )
                    })
                    .when_some(validation_error.clone(), |d, err| {
                        d.child(div().text_size(px(12.)).text_color(pal.danger).child(err))
                    })
                    .child(
                        h_flex()
                            .pt_1()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("sftp-chmod-cancel")
                                    .small()
                                    .secondary()
                                    .label("取消")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_sftp_modal(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("sftp-chmod-submit")
                                    .small()
                                    .primary()
                                    .label("应用权限")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_sftp_modal(window, cx);
                                    })),
                            ),
                    )
                    .into_any_element();
                ("icons/lock.svg", "修改权限", 468.0, body)
            }
        };

    deferred(
        div()
            .id("sftp-action-modal-backdrop")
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
                    this.close_sftp_modal(window, cx);
                    cx.stop_propagation();
                } else if ev.keystroke.key == "enter" {
                    this.submit_sftp_modal(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                v_flex()
                    .id("sftp-action-modal-card")
                    .occlude()
                    .cursor_default()
                    .w(px(card_width))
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
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        Icon::empty()
                                            .path(title_icon_path)
                                            .size(px(15.))
                                            .text_color(pal.ink_primary),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal.ink_primary)
                                            .child(title_text),
                                    ),
                            )
                            .child(
                                Button::new("sftp-modal-close-x")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_sftp_modal(window, cx);
                                    })),
                            ),
                    )
                    .child(body),
            ),
    )
    .with_priority(100)
    .into_any_element()
}
