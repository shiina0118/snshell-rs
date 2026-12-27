use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Live pixel & cell geometry measured on the inner terminal grid canvas.
#[derive(Debug, Clone, Copy)]
pub struct TerminalViewportMetrics {
    pub bounds: Bounds<Pixels>,
    pub cell_width: f32,
    pub cell_height: f32,
    pub cols: u16,
    pub rows: u16,
}

impl Default for TerminalViewportMetrics {
    fn default() -> Self {
        Self {
            bounds: Bounds::default(),
            cell_width: 8.4,
            cell_height: 20.0,
            cols: 118,
            rows: 30,
        }
    }
}

fn measure_monospace_cell_width(window: &Window) -> f32 {
    let sample = SharedString::from("MMMMMMMMMM");
    let run = TextRun {
        len: sample.len(),
        font: font("Consolas"),
        color: gpui_kit::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(sample, px(14.), &[run], None);
    let w = shaped.width.as_f32() / 10.0;
    if w.is_finite() && w > 2.0 {
        w
    } else {
        8.4
    }
}

/// Translates a GPUI `Keystroke` into xterm-256color SSH PTY VT byte sequences.
pub fn encode_keystroke_to_vt(ks: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let key = ks.key.as_str();
    let ctrl = ks.modifiers.control;
    let alt = ks.modifiers.alt;
    let shift = ks.modifiers.shift;

    // Reserve global workbench shortcuts so Ctrl+B / Ctrl+E / Ctrl+T / Ctrl+W / Ctrl+Q still work
    if ctrl && !shift && !alt && matches!(key, "b" | "e" | "t" | "w" | "q") {
        return None;
    }

    // Ctrl + letter control codes (Ctrl+C = 0x03, Ctrl+D = 0x04, Ctrl+L = 0x0C, Ctrl+V = 0x16, etc.)
    if ctrl && !shift && !alt && key.len() == 1 {
        let ch = key.as_bytes()[0].to_ascii_lowercase();
        if ch.is_ascii_lowercase() {
            return Some(vec![ch - b'a' + 1]);
        }
    }

    let seq: Option<&[u8]> = match key {
        "enter" => Some(b"\r"),
        "backspace" => Some(b"\x7f"),
        "tab" => {
            if shift {
                Some(b"\x1b[Z")
            } else {
                Some(b"\t")
            }
        }
        "escape" => Some(b"\x1b"),
        "space" => Some(b" "),
        "up" => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        "down" => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        "right" => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        "left" => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        "home" => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        "end" => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        "insert" => Some(b"\x1b[2~"),
        "delete" => Some(b"\x1b[3~"),
        "pageup" => Some(b"\x1b[5~"),
        "pagedown" => Some(b"\x1b[6~"),
        "f1" => Some(b"\x1bOP"),
        "f2" => Some(b"\x1bOQ"),
        "f3" => Some(b"\x1bOR"),
        "f4" => Some(b"\x1bOS"),
        "f5" => Some(b"\x1b[15~"),
        "f6" => Some(b"\x1b[17~"),
        "f7" => Some(b"\x1b[18~"),
        "f8" => Some(b"\x1b[19~"),
        "f9" => Some(b"\x1b[20~"),
        "f10" => Some(b"\x1b[21~"),
        "f11" => Some(b"\x1b[23~"),
        "f12" => Some(b"\x1b[24~"),
        _ => None,
    };

    if let Some(bytes) = seq {
        if alt {
            let mut out = Vec::with_capacity(bytes.len() + 1);
            out.push(0x1b);
            out.extend_from_slice(bytes);
            return Some(out);
        }
        return Some(bytes.to_vec());
    }

    if !ctrl {
        if let Some(ch_str) = &ks.key_char
            && !ch_str.is_empty()
        {
            if alt {
                let mut out = Vec::with_capacity(ch_str.len() + 1);
                out.push(0x1b);
                out.extend_from_slice(ch_str.as_bytes());
                return Some(out);
            }
            return Some(ch_str.as_bytes().to_vec());
        }
        if key.len() == 1 {
            let mut ch = key.as_bytes()[0];
            if shift && ch.is_ascii_lowercase() {
                ch = ch.to_ascii_uppercase();
            }
            if alt {
                return Some(vec![0x1b, ch]);
            }
            return Some(vec![ch]);
        }
    }

    None
}

/// Renders the live VTE 24-bit TrueColor terminal grid inside the Arc floating rounded canvas.
pub fn render_terminal_pane(
    workbench: &SnShellWorkbench,
    pal: ArcPalette,
    window: &Window,
    cx: &mut Context<SnShellWorkbench>,
) -> AnyElement {
    let Some(active_tab) = workbench.active_tab() else {
        return v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .text_size(px(13.5))
            .text_color(pal.ink_muted)
            .child("从左侧选择主机或按 Ctrl+T 新建 SSH 连接")
            .into_any_element();
    };

    let is_focused = workbench.terminal_focus.is_focused(window);
    let show_quick = workbench.config.layout.show_quick_commands;
    let show_sftp = workbench.config.layout.show_sftp_panel;
    let host_id = active_tab.host_id.clone();

    let current_tab_dims = active_tab.dimensions();
    let snap = active_tab.render_vte_snapshot(pal.is_dark);
    let scroll_offset = snap.display_offset;
    let has_selection = snap.has_selection;
    let clipboard_toast = workbench.active_clipboard_feedback().map(str::to_string);

    let active_tunnels: Vec<String> = active_tab
        .tunnels
        .items()
        .iter()
        .filter(|t| t.active)
        .map(|t| format!("{}→{}", t.rule.bind_port, t.rule.target_port))
        .collect();

    // Render VTE grid rows as crisp 14px monospace runs
    let row_elements: Vec<AnyElement> = snap
        .rows
        .iter()
        .map(|row| {
            if row.spans.is_empty() {
                return div().h(px(20.)).w_full().into_any_element();
            }
            let spans: Vec<AnyElement> = row
                .spans
                .iter()
                .map(|sp| {
                    let fg_hsla = Hsla::from(Rgba {
                        r: sp.fg[0] as f32 / 255.0,
                        g: sp.fg[1] as f32 / 255.0,
                        b: sp.fg[2] as f32 / 255.0,
                        a: 1.0,
                    });
                    let show_unfocused_ring = sp.is_cursor && !sp.is_selected && !is_focused;
                    let mut el = div()
                        .text_color(fg_hsla)
                        .when(sp.bold, |d| d.font_weight(FontWeight::BOLD))
                        .when(show_unfocused_ring, |d| {
                            d.border_1().border_color(pal.accent)
                        })
                        .child(sp.text.clone());

                    if let Some(bg_rgb) = sp.bg
                        && (sp.is_selected || !sp.is_cursor || is_focused)
                    {
                        let bg_hsla = Hsla::from(Rgba {
                            r: bg_rgb[0] as f32 / 255.0,
                            g: bg_rgb[1] as f32 / 255.0,
                            b: bg_rgb[2] as f32 / 255.0,
                            a: 1.0,
                        });
                        el = el.bg(bg_hsla);
                    }
                    el.into_any_element()
                })
                .collect();

            h_flex()
                .h(px(20.))
                .items_center()
                .whitespace_nowrap()
                .children(spans)
                .into_any_element()
        })
        .collect();

    // Quick command pills (sends real command + `\r` straight to PTY / SSH!)
    let quick_pills: Vec<AnyElement> = workbench
        .config
        .inventory
        .quick_commands
        .iter()
        .map(|qc| {
            let cmd = qc.command.clone();
            let tip = format!("点击发送: {}", qc.command.trim_end());
            Button::new(SharedString::from(format!("arc-qc-{}", qc.id)))
                .xsmall()
                .secondary()
                .tooltip(tip)
                .label(qc.label.clone())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.send_bytes_to_active_tab(cmd.as_bytes(), cx);
                    this.terminal_focus.focus(window, cx);
                }))
                .into_any_element()
        })
        .collect();

    let reconnect_id = host_id;

    // Zero-cost layout measurement probe driving dynamic cols × rows resize & mouse cell hit-testing
    let metrics_slot = workbench.viewport_metrics.clone();
    let wb_weak = cx.entity().downgrade();
    let cell_w = measure_monospace_cell_width(window);
    let viewport_probe = canvas(
        move |bounds, window, _cx| {
            let avail_w = bounds.size.width.as_f32();
            let avail_h = bounds.size.height.as_f32();
            if avail_w >= 40.0 && avail_h >= 40.0 {
                let cell_h = 20.0_f32;
                let new_cols = ((avail_w / cell_w).floor() as u16).clamp(20, 500);
                let new_rows = ((avail_h / cell_h).floor() as u16).clamp(5, 200);
                let mut need_resize = current_tab_dims != (new_cols, new_rows);
                if let Ok(mut guard) = metrics_slot.lock() {
                    if (guard.cols, guard.rows) != (new_cols, new_rows) {
                        need_resize = true;
                    }
                    *guard = TerminalViewportMetrics {
                        bounds,
                        cell_width: cell_w,
                        cell_height: cell_h,
                        cols: new_cols,
                        rows: new_rows,
                    };
                }
                if need_resize {
                    window.on_next_frame(move |_window, cx| {
                        let _ = wb_weak.update(cx, |this, cx| {
                            this.apply_terminal_viewport_resize(new_cols, new_rows, cx);
                        });
                    });
                }
            }
        },
        |_, _, _, _| {},
    )
    .size_full();

    v_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        // Top header bar inside floating canvas
        .child(
            h_flex()
                .h(px(38.))
                .px_4()
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(pal.subtle_line)
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(IconName::SquareTerminal)
                                .size(px(14.))
                                .text_color(pal.accent),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.ink_primary)
                                .child(active_tab.descriptor.subtitle.clone()),
                        )
                        .when(scroll_offset > 0, |this| {
                            this.child(
                                div()
                                    .id("btn-term-scroll-bottom")
                                    .cursor_pointer()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(6.))
                                    .bg(pal.pill_active)
                                    .hover(move |s| s.bg(pal.pill_hover))
                                    .text_size(px(11.5))
                                    .text_color(pal.amber)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.scroll_active_terminal_to_bottom(cx);
                                        this.terminal_focus.focus(window, cx);
                                    }))
                                    .child(format!("历史回溯 -{scroll_offset} 行 · 回到底部")),
                            )
                        })
                        .when_some(clipboard_toast, |this, msg| {
                            this.child(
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
                        }),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .when(!active_tunnels.is_empty(), |this| {
                            this.child(
                                h_flex()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(99.))
                                    .bg(pal.field_bg)
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Icon::new(IconName::Network)
                                            .size(px(12.))
                                            .text_color(pal.emerald),
                                    )
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(11.5))
                                            .text_color(pal.ink_secondary)
                                            .child(active_tunnels.join(", ")),
                                    ),
                            )
                        })
                        .child(
                            Button::new("btn-term-reconnect")
                                .xsmall()
                                .ghost()
                                .tooltip("重新发起 SSH 连接")
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.reconnect_ssh_tab(&reconnect_id, window, cx);
                                })),
                        )
                        .when(has_selection, |this| {
                            this.child(
                                Button::new("arc-copy-selection")
                                    .xsmall()
                                    .primary()
                                    .tooltip("复制选中内容 (Ctrl+C / Ctrl+Shift+C / 右键)")
                                    .icon(IconName::Copy)
                                    .label("复制选中")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.copy_terminal_selection(true, window, cx);
                                        this.terminal_focus.focus(window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("arc-paste-clipboard")
                                .xsmall()
                                .ghost()
                                .tooltip(
                                    "粘贴剪贴板 (Ctrl+Shift+V / 右键；普通命令行下支持 Ctrl+V)",
                                )
                                .icon(Icon::empty().path("icons/clipboard-paste.svg"))
                                .label("粘贴")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.paste_from_clipboard(cx);
                                    this.terminal_focus.focus(window, cx);
                                })),
                        )
                        .child(
                            Button::new("arc-toggle-snippets")
                                .xsmall()
                                .ghost()
                                .selected(show_quick)
                                .label("快捷指令")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.layout.show_quick_commands =
                                        !this.config.layout.show_quick_commands;
                                    let _ = this.config.save_default();
                                    cx.notify();
                                })),
                        )
                        .when(!show_sftp, |this| {
                            this.child(
                                Button::new("arc-open-sftp-inline")
                                    .xsmall()
                                    .ghost()
                                    .tooltip("展开 SFTP 文件抽屉 (Ctrl+E)")
                                    .icon(IconName::Folder)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.layout.show_sftp_panel = true;
                                        let _ = this.config.save_default();
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
        )
        // Focusable direct-input VTE terminal grid canvas (mouse drag selection + auto-resize)
        .child(
            div()
                .id("arc-live-vte-canvas")
                .track_focus(&workbench.terminal_focus)
                .cursor_text()
                .flex_1()
                .min_h_0()
                .px_4()
                .py_3()
                .font_family("Consolas")
                .text_size(px(14.))
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        this.terminal_focus.focus(window, cx);
                        let (view_row, col) = this.pixel_to_terminal_cell(event.position);
                        if event.click_count >= 3 {
                            this.is_selecting_terminal = false;
                            this.selection_origin_px = None;
                            this.select_terminal_line_at(view_row, cx);
                        } else if event.click_count == 2 {
                            this.is_selecting_terminal = false;
                            this.selection_origin_px = None;
                            this.select_terminal_word_at(view_row, col, cx);
                        } else if event.modifiers.shift {
                            this.is_selecting_terminal = true;
                            this.selection_origin_px = Some(event.position);
                            this.extend_terminal_selection_at(view_row, col, true, cx);
                        } else {
                            this.is_selecting_terminal = true;
                            this.selection_origin_px = Some(event.position);
                            this.begin_terminal_selection_at(view_row, col, cx);
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                    if !this.is_selecting_terminal {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.is_selecting_terminal = false;
                        this.selection_origin_px = None;
                        return;
                    }
                    let dragged_past_threshold =
                        this.selection_origin_px.is_some_and(|origin| {
                            let dx = (event.position.x - origin.x).as_f32();
                            let dy = (event.position.y - origin.y).as_f32();
                            (dx * dx + dy * dy) >= 25.0
                        });
                    let (view_row, col) = this.pixel_to_terminal_cell(event.position);
                    this.extend_terminal_selection_at(
                        view_row,
                        col,
                        dragged_past_threshold,
                        cx,
                    );
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseUpEvent, _, _cx| {
                        this.is_selecting_terminal = false;
                        this.selection_origin_px = None;
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _: &MouseDownEvent, window, cx| {
                        this.terminal_focus.focus(window, cx);
                        this.is_selecting_terminal = false;
                        this.selection_origin_px = None;
                        if this.active_tab_has_selection() {
                            this.copy_terminal_selection(true, window, cx);
                        } else {
                            this.paste_from_clipboard(cx);
                        }
                    }),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if this.host_modal.is_some()
                        || this.group_modal.is_some()
                        || this.quick_cmd_modal.is_some()
                        || this.sftp_modal.is_some()
                    {
                        return;
                    }
                    let ks = &event.keystroke;
                    let key = ks.key.as_str();
                    let ctrl = ks.modifiers.control;
                    let shift = ks.modifiers.shift;
                    let alt = ks.modifiers.alt;

                    // 1. Explicit Copy shortcuts: Ctrl+Shift+C or Ctrl+Insert
                    if (ctrl && shift && !alt && key.eq_ignore_ascii_case("c"))
                        || (ctrl && !shift && !alt && key == "insert")
                    {
                        this.copy_terminal_selection(true, window, cx);
                        cx.stop_propagation();
                        return;
                    }

                    // 2. Smart Ctrl+C: copy active selection if present; otherwise send SIGINT (\x03)
                    if ctrl && !shift && !alt && key == "c" && this.active_tab_has_selection() {
                        this.copy_terminal_selection(true, window, cx);
                        cx.stop_propagation();
                        return;
                    }

                    // 3. Explicit Paste shortcuts: Ctrl+Shift+V or Shift+Insert (works everywhere, including vim)
                    if (ctrl && shift && !alt && key.eq_ignore_ascii_case("v"))
                        || (!ctrl && shift && !alt && key == "insert")
                    {
                        this.paste_from_clipboard(cx);
                        cx.stop_propagation();
                        return;
                    }

                    // 4. Smart Ctrl+V: paste in normal shell; pass 0x16 through to vim/TUI in ALT_SCREEN!
                    if ctrl && !shift && !alt && key == "v" {
                        let in_alt_screen = this
                            .active_tab()
                            .map(|t| t.alt_screen_mode())
                            .unwrap_or(false);
                        if !in_alt_screen {
                            this.paste_from_clipboard(cx);
                            cx.stop_propagation();
                            return;
                        }
                    }

                    let app_cursor = this
                        .active_tab()
                        .map(|t| t.app_cursor_mode())
                        .unwrap_or(false);
                    if let Some(bytes) = encode_keystroke_to_vt(ks, app_cursor) {
                        this.send_bytes_to_active_tab(&bytes, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                    let lines_delta = match event.delta {
                        ScrollDelta::Lines(pt) => (pt.y * 3.0).round() as i32,
                        ScrollDelta::Pixels(pt) => (pt.y.as_f32() / 20.0).round() as i32,
                    };
                    if lines_delta != 0 {
                        this.scroll_active_terminal(lines_delta, cx);
                    }
                }))
                .child(
                    div()
                        .relative()
                        .size_full()
                        .child(div().absolute().inset_0().child(viewport_probe))
                        .child(
                            v_flex()
                                .absolute()
                                .inset_0()
                                .overflow_hidden()
                                .children(row_elements),
                        ),
                ),
        )
        // Optional Quick Command bar (with inline Manage Quick Commands button)
        .when(show_quick, |this| {
            this.child(
                h_flex()
                    .px_4()
                    .py_2()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .border_t_1()
                    .border_color(pal.subtle_line)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
                            .items_center()
                            .flex_wrap()
                            .when(quick_pills.is_empty(), |row| {
                                row.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(pal.ink_muted)
                                        .child("暂无快捷指令"),
                                )
                            })
                            .children(quick_pills),
                    )
                    .child(
                        Button::new("arc-manage-quick-cmds")
                            .xsmall()
                            .ghost()
                            .tooltip("添加 / 编辑 / 删除快捷指令")
                            .icon(IconName::Settings2)
                            .label("管理")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_quick_commands_modal(window, cx);
                            })),
                    ),
            )
        })
        .into_any_element()
}
