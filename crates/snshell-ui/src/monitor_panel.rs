use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::{palette::ArcPalette, workbench::SnShellWorkbench};

/// Renders the high-legibility single-line bottom micro-telemetry strip (`12px` Consolas).
pub fn render_micro_status_bar(workbench: &SnShellWorkbench, pal: ArcPalette) -> AnyElement {
    let Some(active_tab) = workbench.active_tab() else {
        let groups = workbench.config.inventory.groups.len();
        let hosts = workbench.config.inventory.hosts.len();
        let open_tabs = workbench.tabs.len();
        return h_flex()
            .h(px(28.))
            .px_4()
            .justify_between()
            .items_center()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(6.5))
                            .h(px(6.5))
                            .rounded(px(99.))
                            .bg(pal.emerald),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal.ink_secondary)
                            .child("工作台就绪"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(pal.ink_muted)
                            .child(format!(
                                "· {groups} 个分组 · {hosts} 台主机{}",
                                if open_tabs > 0 {
                                    format!(" · {open_tabs} 个活跃会话")
                                } else {
                                    String::new()
                                }
                            )),
                    ),
            )
            .child(
                div()
                    .font_family("Consolas")
                    .text_size(px(12.))
                    .text_color(pal.ink_muted)
                    .child("输入 user@host:port 或选择左侧主机发起 SSHv2 会话"),
            )
            .into_any_element();
    };

    let state = active_tab.current_connection_state();
    let dot_color = if state.is_online() {
        pal.emerald
    } else if state.is_connecting() {
        pal.amber
    } else {
        pal.danger
    };

    let left_cluster = h_flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(7.))
                .h(px(7.))
                .rounded(px(99.))
                .bg(dot_color),
        )
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal.ink_secondary)
                .child(state.status_text()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(pal.ink_muted)
                .child(active_tab.transport_summary()),
        );

    let right_cluster: AnyElement = if let Some(snap) = active_tab.current_snapshot() {
        let cpu = snap.cpu.usage_percent;
        let mem_pct = snap.memory.usage_percent();
        let mem_used_gb = snap.memory.used_mb as f32 / 1024.0;
        let mem_total_gb = snap.memory.total_mb as f32 / 1024.0;
        let (rx, tx) = snap
            .network
            .first()
            .map(|n| (n.rx_kbps, n.tx_kbps))
            .unwrap_or((0.0, 0.0));
        let disk_pct = snap
            .disks
            .first()
            .map(|d| d.usage_percent())
            .unwrap_or(0.0);

        let cpu_color = if cpu > 80.0 {
            pal.danger
        } else if cpu > 60.0 {
            pal.amber
        } else {
            pal.ink_secondary
        };

        let sep = || {
            div()
                .text_size(px(12.))
                .text_color(pal.ink_muted.opacity(0.6))
                .child("·")
        };

        h_flex()
            .font_family("Consolas")
            .text_size(px(12.))
            .items_center()
            .gap_2p5()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cpu_color)
                    .child(format!("CPU {:>4.1}%", cpu)),
            )
            .child(sep())
            .child(
                div()
                    .text_color(pal.ink_secondary)
                    .child(format!("MEM {:.1}/{:.0}G ({:.0}%)", mem_used_gb, mem_total_gb, mem_pct)),
            )
            .child(sep())
            .child(
                div()
                    .text_color(pal.ink_muted)
                    .child(format!("LOAD {:.2}", snap.cpu.load_avg[0])),
            )
            .child(sep())
            .child(
                div()
                    .text_color(pal.emerald)
                    .child(format!("↓ {:.0} KB/s", rx)),
            )
            .child(
                div()
                    .text_color(pal.accent)
                    .child(format!("↑ {:.0} KB/s", tx)),
            )
            .child(sep())
            .child(
                div()
                    .text_color(pal.ink_muted)
                    .child(format!("DISK {:.0}%", disk_pct)),
            )
            .into_any_element()
    } else {
        div()
            .font_family("Consolas")
            .text_size(px(12.))
            .text_color(pal.ink_muted)
            .child("xterm-256color · UTF-8 · 直接点击终端画布即可键盘输入")
            .into_any_element()
    };

    h_flex()
        .h(px(28.))
        .px_4()
        .justify_between()
        .items_center()
        .child(left_cluster)
        .child(right_cluster)
        .into_any_element()
}
