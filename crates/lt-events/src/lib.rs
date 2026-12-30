//! # lt-events — Open LemonTree 事件層骨架
//!
//! 對應 `docs/system-design.md` §5「標準事件信封（Outbox / Webhook Payload v1）」。
//! M07-plugins 的 Transactional Outbox 派送器在此契約之上建構。
//!
//! - [`envelope`]：版本化事件信封（`event_id`／`event_type`／`schema_version`／…）
//! - [`signature`]：Webhook HMAC-SHA256 簽名（`X-LT-Timestamp`／`X-LT-Signature`）
//! - [`outbox`]：與業務交易同庫寫入 Outbox 的介面（由各 Module 實作）

pub mod envelope;
pub mod outbox;
pub mod signature;

pub use envelope::EventEnvelope;
pub use signature::{sign_webhook, HEADER_SIGNATURE, HEADER_TIMESTAMP};
