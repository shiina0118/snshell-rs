use gpui_kit::component::{
    Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{
    palette::ArcPalette,
    workbench::{SessionBackend, SnShellWorkbench},
};

/// Translates a GPUI `Keystroke` into xterm-256color / ConPTY VT byte sequences.
pub fn encode_keystroke_to_vt(ks: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let key = ks.key.as_str();
    let ctrl = ks.modifiers.control;
    let alt = ks.modifiers.alt;
    let shift = ks.modifiers.shift;

    // Reserve global workbench shortcuts so Ctrl+B / Ctrl+E / Ctrl+T / Ctrl+W / Ctrl+Q still work
    if ctrl && !shift && !alt && matches!(key, "b" | "e" | "t" | "w" | "q" | "v") {
        return None;
    }

    // Ctrl + letter control codes (Ctrl+C = 0x03, Ctrl+D = 0x04, Ctrl+L = 0x0C, Ctrl+Z = 0x1A, etc.)
    if ctrl && !alt && key.len() == 1 {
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
            .child("从左侧选择主机或按 Ctrl+T 新建本地 PowerShell 终端")
            .into_any_element();
    };

    let is_focused = workbench.terminal_focus.is_focused(window);
    let show_quick = workbench.config.layout.show_quick_commands;
    let show_sftp = workbench.config.layout.show_sftp_panel;
    let is_demo = matches!(active_tab.backend, SessionBackend::DemoSandbox { .. });
    let demo_host_id = match &active_tab.backend {
        SessionBackend::DemoSandbox { host_id, .. } => Some(host_id.clone()),
        SessionBackend::LiveSsh { host_id, .. } => Some(host_id.clone()),
        SessionBackend::LocalPty(_) => None,
    };
    let is_ssh = demo_host_id.is_some();

    let snap = active_tab.render_vte_snapshot(pal.is_dark);
    let scroll_offset = snap.display_offset;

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
                    let mut el = div()
                        .text_color(fg_hsla)
                        .when(sp.bold, |d| d.font_weight(FontWeight::BOLD))
                        .when(sp.is_cursor && !is_focused, |d| {
                            d.border_1().border_color(pal.accent)
                        })
                        .child(sp.text.clone());

                    if let Some(bg_rgb) = sp.bg {
                        if !sp.is_cursor || is_focused {
                            let bg_hsla = Hsla::from(Rgba {
                                r: bg_rgb[0] as f32 / 255.0,
                                g: bg_rgb[1] as f32 / 255.0,
                                b: bg_rgb[2] as f32 / 255.0,
                                a: 1.0,
                            });
                            el = el.bg(bg_hsla);
                        }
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
            Button::new(SharedString::from(format!("arc-qc-{}", qc.id)))
                .xsmall()
                .secondary()
                .label(qc.label.clone())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.send_bytes_to_active_tab(cmd.as_bytes(), cx);
                    this.terminal_focus.focus(window, cx);
                }))
                .into_any_element()
        })
        .collect();

    let edit_id_for_btn = demo_host_id.clone();
    let reconnect_id = demo_host_id;

    v_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(pal.canvas_bg)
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
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(6.))
                                    .bg(pal.pill_active)
                                    .text_size(px(11.5))
                                    .text_color(pal.amber)
                                    .child(format!("历史回溯 -{scroll_offset} 行")),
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
                        .when_some(edit_id_for_btn, |this, hid| {
                            this.child(
                                Button::new("btn-term-edit-creds")
                                    .xsmall()
                                    .outline()
                                    .selected(is_demo)
                                    .label(if is_demo {
                                        "填写凭据并真实连接"
                                    } else {
                                        "编辑凭据"
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_edit_host_modal(&hid, window, cx);
                                    })),
                            )
                        })
                        .when_some(reconnect_id.filter(|_| !is_demo), |this, hid| {
                            this.child(
                                Button::new("btn-term-reconnect")
                                    .xsmall()
                                    .ghost()
                                    .tooltip("重新发起 SSH 连接")
                                    .icon(IconName::RefreshCw)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.reconnect_ssh_tab(&hid, window, cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new("arc-paste-clipboard")
                                .xsmall()
                                .ghost()
                                .tooltip("粘贴剪贴板文本 (Ctrl+V)")
                                .icon(IconName::Copy)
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
                                    cx.notify();
                                })),
                        )
                        .when(!show_sftp && is_ssh, |this| {
                            this.child(
                                Button::new("arc-open-sftp-inline")
                                    .xsmall()
                                    .ghost()
                                    .tooltip("展开 SFTP 文件抽屉 (Ctrl+E)")
                                    .icon(IconName::Folder)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.layout.show_sftp_panel = true;
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
        )
        // Focusable direct-input VTE terminal grid canvas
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
                .on_click(cx.listener(|this, _, window, cx| {
                    this.terminal_focus.focus(window, cx);
                    cx.notify();
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if this.host_modal.is_some() {
                        return;
                    }
                    if event.keystroke.modifiers.control
                        && !event.keystroke.modifiers.alt
                        && event.keystroke.key == "v"
                    {
                        this.paste_from_clipboard(cx);
                        cx.stop_propagation();
                        return;
                    }
                    let app_cursor = this
                        .active_tab()
                        .map(|t| t.app_cursor_mode())
                        .unwrap_or(false);
                    if let Some(bytes) = encode_keystroke_to_vt(&event.keystroke, app_cursor) {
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
                .child(v_flex().size_full().children(row_elements)),
        )
        // Optional Quick Command bar
        .when(show_quick, |this| {
            this.child(
                h_flex()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .border_t_1()
                    .border_color(pal.subtle_line)
                    .children(quick_pills),
            )
        })
        .into_any_element()
}
