use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferDirection {
    Upload,
    Download,
}

impl TransferDirection {
    pub fn arrow_label(self) -> &'static str {
        match self {
            Self::Upload => "↑ 上传",
            Self::Download => "↓ 下载",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferStatus {
    Queued,
    Transferring,
    Completed,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferItem {
    pub id: Uuid,
    pub file_name: String,
    pub remote_path: String,
    pub local_path: String,
    pub direction: TransferDirection,
    pub transferred_bytes: u64,
    pub total_bytes: u64,
    pub speed_mbps: f32,
    pub status: TransferStatus,
}

impl TransferItem {
    pub fn progress_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            return 100.0;
        }
        ((self.transferred_bytes as f32 / self.total_bytes as f32) * 100.0).clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TransferQueue {
    items: Vec<TransferItem>,
}

impl TransferQueue {
    pub fn sample_queue() -> Self {
        Self {
            items: vec![
                TransferItem {
                    id: Uuid::new_v4(),
                    file_name: "gateway-service-v2.4.tar.zst".into(),
                    remote_path: "/opt/app/releases/gateway-service-v2.4.tar.zst".into(),
                    local_path: "D:\\Downloads\\gateway-service-v2.4.tar.zst".into(),
                    direction: TransferDirection::Upload,
                    transferred_bytes: 31_457_280,
                    total_bytes: 45_088_768,
                    speed_mbps: 18.4,
                    status: TransferStatus::Transferring,
                },
                TransferItem {
                    id: Uuid::new_v4(),
                    file_name: "nginx.conf".into(),
                    remote_path: "/etc/nginx/nginx.conf".into(),
                    local_path: "D:\\Downloads\\nginx.conf".into(),
                    direction: TransferDirection::Download,
                    transferred_bytes: 4_892,
                    total_bytes: 4_892,
                    speed_mbps: 0.0,
                    status: TransferStatus::Completed,
                },
            ],
        }
    }

    pub fn items(&self) -> &[TransferItem] {
        &self.items
    }

    pub fn enqueue_download(&mut self, file_name: &str, remote_path: &str, size_bytes: u64) {
        let total = size_bytes.max(1024);
        self.items.insert(
            0,
            TransferItem {
                id: Uuid::new_v4(),
                file_name: file_name.to_string(),
                remote_path: remote_path.to_string(),
                local_path: format!("D:\\Downloads\\{file_name}"),
                direction: TransferDirection::Download,
                transferred_bytes: total / 3,
                total_bytes: total,
                speed_mbps: 24.6,
                status: TransferStatus::Transferring,
            },
        );
    }

    pub fn advance_active(&mut self) {
        for item in &mut self.items {
            if item.status == TransferStatus::Transferring {
                let step = (item.total_bytes / 5).max(512);
                item.transferred_bytes = (item.transferred_bytes + step).min(item.total_bytes);
                if item.transferred_bytes >= item.total_bytes {
                    item.status = TransferStatus::Completed;
                    item.speed_mbps = 0.0;
                }
            }
        }
    }
}
