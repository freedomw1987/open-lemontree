//! # lt-core — Open LemonTree 核心域骨架
//!
//! 本 crate 承載跨 Module 的**核心契約**（TECH-401 DoD-1）：
//!
//! - [`error`]：統一錯誤回應格式（Error Envelope，見 `docs/system-design.md` §5）
//! - [`logging`]：結構化日誌（`tracing`，可切換 JSON／人類可讀）
//! - [`sql`]：SQLx 0.9 安全查詢限制的唯一入口
//!
//! ## SPIKE-501 帶入骨架的硬約束（未實作業務邏輯，只在此立規）
//!
//! 以下兩點由 `spikes/spike-501/ADR-0001-rust-tech-stack.md` §6 實測確立，
//! 屬**必要設計而非可選優化**，後續對應 story（M00-US-003 / M00-US-004 / M00-US-010）
//! 必須遵守：
//!
//! 1. **數值／日期型 `filterable` 自定義欄位必須用 btree 運算式索引，唔可以只靠 GIN。**
//!    10 萬級商品實測：數值範圍過濾 GIN 完全幫唔到（102.82ms → 101.97ms），
//!    加 btree 運算式索引後降至 14.29ms（否則 P95 破 100ms 目標）。
//!    `string`／`enum`／`boolean` 用 GIN（`jsonb_path_ops`）；`number`／`date` 用 btree 運算式索引。
//! 2. **多行鎖必須固定升序鎖序**：`(warehouse_id, product_id)` 升序 → `account_id` 升序。
//!    反例實測隨機鎖序 975/1000 死鎖（97.5%）、吞吐崩 86 倍；
//!    升序鎖序 0 死鎖。CI 須保留「隨機鎖序 → 必然觀察到死鎖」的反例測試守護排序。
//!
//! ## SQLx 0.9 限制
//!
//! `sqlx::query*()` 只接受 `&'static str` 或 [`sqlx::AssertSqlSafe`]。
//! 動態 SQL 一律經 [`sql::audited_dynamic`] 明確標示「已人手審計、無注入風險」。

pub mod error;
pub mod logging;
pub mod setup;
pub mod sql;

pub use error::{ApiError, ErrorCode, ErrorDetail, ErrorEnvelope};
