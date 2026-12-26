use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TerminalLineTone {
    Banner,
    PromptCommand,
    Stdout,
    Stderr,
    AccentInfo,
    Success,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalLine {
    pub tone: TerminalLineTone,
    pub text: String,
}

/// Side-effect signals emitted after executing a command in a terminal session.
#[derive(Debug, Clone, Default)]
pub struct CommandExecutionEffect {
    pub changed_remote_cwd: Option<String>,
    pub trigger_monitor_refresh: bool,
}

/// Session terminal buffer backing each open workbench tab.
#[derive(Debug, Clone)]
pub struct TerminalSessionBuffer {
    pub user: String,
    pub host_label: String,
    pub os_banner: String,
    pub cwd: String,
    pub is_local: bool,
    pub lines: Vec<TerminalLine>,
    pub history: Vec<String>,
}

impl TerminalSessionBuffer {
    pub fn new_ssh(user: &str, host_label: &str, ip: &str, os_banner: &str, initial_cwd: &str) -> Self {
        let lines = vec![
            TerminalLine {
                tone: TerminalLineTone::Banner,
                text: format!("{host_label} ({user}@{ip}) · {os_banner}"),
            },
            TerminalLine {
                tone: TerminalLineTone::Stdout,
                text: "输入 `help` 查看演示命令，或按 Ctrl+E 呼出右侧 SFTP 轻量文件面板（支持 cd 路径自动跟随）。".into(),
            },
        ];

        Self {
            user: user.to_string(),
            host_label: host_label.to_string(),
            os_banner: os_banner.to_string(),
            cwd: initial_cwd.to_string(),
            is_local: false,
            lines,
            history: Vec::new(),
        }
    }

    pub fn new_local_powershell() -> Self {
        let lines = vec![
            TerminalLine {
                tone: TerminalLineTone::AccentInfo,
                text: "⚡ snshell-rs Local ConPTY · Windows PowerShell (portable-pty + alacritty_terminal)".into(),
            },
            TerminalLine {
                tone: TerminalLineTone::Stdout,
                text: "PS D:\\snshell-rs> Ready. Type `help` or click quick commands below.".into(),
            },
        ];
        Self {
            user: "local".into(),
            host_label: "win11-workstation".into(),
            os_banner: "Windows ConPTY".into(),
            cwd: "D:\\snshell-rs".into(),
            is_local: true,
            lines,
            history: Vec::new(),
        }
    }

    pub fn prompt_prefix(&self) -> String {
        if self.is_local {
            format!("PS {}>", self.cwd)
        } else {
            let sym = if self.user == "root" { "#" } else { "$" };
            format!("{}@{}:{}{} ", self.user, self.host_label, self.cwd, sym)
        }
    }

    pub fn execute_command(&mut self, raw_cmd: &str) -> CommandExecutionEffect {
        let cmd = raw_cmd.trim();
        let mut effect = CommandExecutionEffect::default();
        if cmd.is_empty() {
            return effect;
        }

        self.history.push(cmd.to_string());
        self.lines.push(TerminalLine {
            tone: TerminalLineTone::PromptCommand,
            text: format!("{}{}", self.prompt_prefix(), cmd),
        });

        if cmd == "clear" || cmd == "cls" {
            self.lines.clear();
            return effect;
        }

        if cmd == "help" {
            self.push_stdout("内置原型交互命令: ls / ll, pwd, cd <path>, df -h, free -h, docker ps, top, uname -a, clear");
            return effect;
        }

        if cmd == "pwd" {
            self.push_stdout(&self.cwd.clone());
            return effect;
        }

        if cmd == "cd" || cmd.starts_with("cd ") {
            let arg = cmd.strip_prefix("cd").unwrap_or("").trim();
            if self.is_local {
                let next = if arg.is_empty() {
                    "D:\\snshell-rs".to_string()
                } else {
                    arg.to_string()
                };
                self.cwd = next;
            } else {
                let next = normalize_posix(&self.cwd, if arg.is_empty() { "~" } else { arg });
                self.cwd = next.clone();
                effect.changed_remote_cwd = Some(next);
            }
            return effect;
        }

        match cmd {
            "ls" | "ll" | "ls -la" => {
                self.push_stdout("drwxr-xr-x  4 root root   4096 Dec 26 18:40 .");
                self.push_stdout("drwxr-xr-x 22 root root   4096 Dec 20 09:15 ..");
                self.push_stdout("-rw-r--r--  1 root root   4892 Dec 25 11:28 config.yml");
                self.push_stdout("-rwxr-xr-x  1 ops  ops   24800 Dec 26 11:58 bootstrap.sh");
            }
            "uname -a" => {
                self.push_stdout(&format!(
                    "Linux {} 6.11.8-generic #1 SMP PREEMPT_DYNAMIC x86_64 GNU/Linux ({})",
                    self.host_label, self.os_banner
                ));
            }
            "df -h" => {
                self.push_stdout("Filesystem      Size  Used Avail Use% Mounted on");
                self.push_stdout("/dev/nvme0n1p1  120G   54G   66G  45% /");
                self.push_stdout("/dev/nvme1n1    500G  248G  252G  50% /data");
                effect.trigger_monitor_refresh = true;
            }
            "free -h" => {
                self.push_stdout("               total        used        free      shared  buff/cache   available");
                self.push_stdout("Mem:           16Gi       8.2Gi       2.4Gi       210Mi       5.4Gi       7.3Gi");
                self.push_stdout("Swap:         4.0Gi       384Mi       3.6Gi");
                effect.trigger_monitor_refresh = true;
            }
            "docker ps" => {
                self.push_stdout("CONTAINER ID   IMAGE                        STATUS          PORTS                    NAMES");
                self.push_stdout("a91f4c8d1e20   nginx:1.27-alpine            Up 14 days      0.0.0.0:80->80/tcp       edge-ingress");
                self.push_stdout("c43b0291aa77   ghcr.io/org/api-gw:v2.4.1    Up 36 hours     127.0.0.1:8080->8080/tcp api-gateway");
                self.push_stdout("f18e73b09c12   prom/node-exporter:v1.8.2    Up 14 days      127.0.0.1:9100->9100/tcp node-exporter");
            }
            "top" => {
                self.lines.push(TerminalLine {
                    tone: TerminalLineTone::Success,
                    text: "已触发左侧服务器实时监控面板最新采样快照 (CPU / 内存 / 网卡上下行 / Top 进程)。".into(),
                });
                effect.trigger_monitor_refresh = true;
            }
            other => {
                self.lines.push(TerminalLine {
                    tone: TerminalLineTone::Stdout,
                    text: format!("[原型沙箱回显] 已接收命令 `{other}`（接入真实 SSH 凭据后将透传至远端 PTY 通道）"),
                });
            }
        }

        effect
    }

    fn push_stdout(&mut self, line: &str) {
        self.lines.push(TerminalLine {
            tone: TerminalLineTone::Stdout,
            text: line.to_string(),
        });
    }
}

fn normalize_posix(current: &str, target: &str) -> String {
    if target == "~" {
        return "/root".into();
    }
    let joined = if target.starts_with('/') {
        target.to_string()
    } else if current == "/" {
        format!("/{target}")
    } else {
        format!("{current}/{target}")
    };
    let mut stack = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            seg => stack.push(seg),
        }
    }
    if stack.is_empty() {
        "/".into()
    } else {
        format!("/{}", stack.join("/"))
    }
}
