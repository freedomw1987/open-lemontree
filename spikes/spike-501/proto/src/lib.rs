//! SPIKE-501 共用工具：連線池、百分位數、鎖排序枚舉。

pub mod ops;

use anyhow::Result;
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;

pub fn database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://lemon:lemon@127.0.0.1:55432/spike501".to_string())
}

pub async fn pool(max_connections: u32) -> Result<PgPool> {
    let p = PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(30))
        .connect(&database_url())
        .await?;
    Ok(p)
}

/// 最近秩百分位（輸入須已排序），單位與輸入一致。
pub fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[idx]
}

pub fn pct(sorted: &[u64], p: f64) -> f64 {
    percentile(sorted, p) as f64 / 1000.0 // us -> ms
}

/// 行鎖排序策略。
///
/// `Ordered`   = 架構設計要求：一律按 (warehouse_id, product_id) 升序 → account_id 升序。
/// `Unordered` = 刻意破壞排序（隨機順序），用來證明「排序」本身是防死鎖的必要條件，
///               而不是「剛好沒撞上」。若兩者死鎖數都是 0，代表實驗設計無效。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockOrder {
    Ordered,
    Unordered,
}

impl LockOrder {
    pub fn as_str(&self) -> &'static str {
        match self {
            LockOrder::Ordered => "ordered",
            LockOrder::Unordered => "unordered",
        }
    }
}

/// 是否為 PostgreSQL 死鎖（SQLSTATE 40P01）。
pub fn is_deadlock(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(db) if db.code().as_deref() == Some("40P01"))
}
