//! Transactional Outbox 寫入介面。
//!
//! 由各業務 Module（M03／M04／M05／M06／M09）在**同一筆資料庫交易**內呼叫，
//! 確保「交易成功必發事件、回滾絕不誤發」（`docs/system-design.md` §6.1）。

use crate::envelope::EventEnvelope;
use lt_core::ApiError;

/// Outbox 寫入器。
///
/// 實作必須在同一個 `sqlx::Transaction` 內寫入 `outbox_events`，
/// **不得**另開交易或直接對外派送（派送屬 M07-plugins 背景 Worker）。
pub trait EventOutbox: Send + Sync {
    /// 於當前交易追加一筆事件。
    fn append(&self, event: &EventEnvelope) -> Result<(), ApiError>;
}
