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
            return if self.status == TransferStatus::Completed {
                100.0
            } else {
                0.0
            };
        }
        ((self.transferred_bytes as f32 / self.total_bytes as f32) * 100.0).clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TransferQueue {
    items: Vec<TransferItem>,
}

impl TransferQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[TransferItem] {
        &self.items
    }

    pub fn begin_transfer(
        &mut self,
        id: Uuid,
        file_name: String,
        remote_path: String,
        local_path: String,
        direction: TransferDirection,
        total_bytes: u64,
    ) {
        self.items.insert(
            0,
            TransferItem {
                id,
                file_name,
                remote_path,
                local_path,
                direction,
                transferred_bytes: 0,
                total_bytes,
                speed_mbps: 0.0,
                status: TransferStatus::Transferring,
            },
        );
        if self.items.len() > 24 {
            self.items.truncate(24);
        }
    }

    pub fn update_progress(
        &mut self,
        id: Uuid,
        transferred_bytes: u64,
        total_bytes: u64,
        speed_mbps: f32,
    ) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.transferred_bytes = transferred_bytes;
            if total_bytes > 0 {
                item.total_bytes = total_bytes;
            }
            item.speed_mbps = speed_mbps;
            if item.status == TransferStatus::Queued {
                item.status = TransferStatus::Transferring;
            }
        }
    }

    pub fn complete_transfer(&mut self, id: Uuid) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.transferred_bytes = item.total_bytes;
            item.status = TransferStatus::Completed;
        }
    }

    pub fn fail_transfer(&mut self, id: Uuid, reason: String) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = TransferStatus::Failed(reason);
            item.speed_mbps = 0.0;
        }
    }

    pub fn clear_finished(&mut self) {
        self.items
            .retain(|i| matches!(i.status, TransferStatus::Queued | TransferStatus::Transferring));
    }
}
