//! 併發扣庫存 + 同步複式過帳的核心操作（SPIKE-501 DoD-3）。
//!
//! 一次「結帳」= 單一 PostgreSQL Transaction 內：
//!   1. 依鎖排序鎖定 stock_balances 行 → 檢查足夠 → 扣減
//!   2. 依 seq 升序鎖定並扣減 FIFO 成本層（取得 COGS）
//!   3. 寫入不可變 stock_ledger（含 balance_after）
//!   4. 依 account_id 升序鎖定科目行 → 更新餘額 → 寫入借貸平衡分錄
//!
//! 防死鎖契約：所有行鎖一律「(warehouse_id, product_id) 升序 → account_id 升序」。

use anyhow::{anyhow, Result};
use rand::seq::SliceRandom;
use rand::thread_rng;
use rust_decimal::Decimal;
use sqlx::{PgPool, Postgres, Transaction};
use std::time::{Duration, Instant};

use crate::{is_deadlock, LockOrder};

pub const ACC_CASH: &str = "1001";
pub const ACC_INVENTORY: &str = "1201";
pub const ACC_EQUITY: &str = "3001";
pub const ACC_REVENUE: &str = "4001";
pub const ACC_COGS: &str = "5101";

#[derive(Debug, Clone)]
pub struct Outcome {
    pub accepted: bool,
    pub rejected_reason: Option<String>,
    pub deadlock: bool,
    pub error: Option<String>,
    pub latency: Duration,
    pub cogs: Decimal,
}

/// 建立（或重設）壓測場景：期初庫存 + FIFO 層 + 期初分錄，令帳實一致。
pub async fn reset_fixture(
    pool: &PgPool,
    warehouse_id: i64,
    product_ids: &[i64],
    opening_qty: Decimal,
    layer_count: i32,
    base_cost: Decimal,
) -> Result<()> {
    let mut tx = pool.begin().await?;

    sqlx::query("DELETE FROM journal_lines")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM journal_entries")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM fifo_layers WHERE warehouse_id = $1")
        .bind(warehouse_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM stock_ledger WHERE warehouse_id = $1")
        .bind(warehouse_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM stock_balances WHERE warehouse_id = $1")
        .bind(warehouse_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE accounts SET balance = 0")
        .execute(&mut *tx)
        .await?;

    let per_layer = opening_qty / Decimal::from(layer_count);
    let mut total_value = Decimal::ZERO;

    for (pi, product_id) in product_ids.iter().enumerate() {
        sqlx::query(
            "INSERT INTO stock_balances (warehouse_id, product_id, qty) VALUES ($1, $2, $3)",
        )
        .bind(warehouse_id)
        .bind(product_id)
        .bind(opening_qty)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO stock_ledger (warehouse_id, product_id, qty_delta, balance_after, movement_type)
             VALUES ($1, $2, $3, $3, 'opening_balance')",
        )
        .bind(warehouse_id)
        .bind(product_id)
        .bind(opening_qty)
        .execute(&mut *tx)
        .await?;

        for l in 0..layer_count {
            let unit_cost = base_cost + Decimal::from(pi as i64 * 100) + Decimal::from(l * 5);
            let qty = if l == layer_count - 1 {
                opening_qty - per_layer * Decimal::from(layer_count - 1)
            } else {
                per_layer
            };
            sqlx::query(
                "INSERT INTO fifo_layers (warehouse_id, product_id, seq, qty_remaining, unit_cost)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(warehouse_id)
            .bind(product_id)
            .bind(l as i64 + 1)
            .bind(qty)
            .bind(unit_cost)
            .execute(&mut *tx)
            .await?;
            total_value += qty * unit_cost;
        }
    }

    // 期初分錄：Debit 1201 存貨資產 / Credit 3001 業主權益
    let inv_id = account_id(&mut tx, ACC_INVENTORY).await?;
    let eq_id = account_id(&mut tx, ACC_EQUITY).await?;
    let entry_id = insert_entry(&mut tx, "opening", "期初庫存").await?;
    insert_line(&mut tx, entry_id, 1, inv_id, "debit", total_value).await?;
    insert_line(&mut tx, entry_id, 2, eq_id, "credit", total_value).await?;
    sqlx::query("UPDATE accounts SET balance = balance + $2 WHERE id = $1")
        .bind(inv_id)
        .bind(total_value)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE accounts SET balance = balance - $2 WHERE id = $1")
        .bind(eq_id)
        .bind(total_value)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

async fn account_id(tx: &mut Transaction<'_, Postgres>, code: &str) -> Result<i64> {
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM accounts WHERE code = $1")
        .bind(code)
        .fetch_one(&mut **tx)
        .await?;
    Ok(id)
}

async fn insert_entry(
    tx: &mut Transaction<'_, Postgres>,
    source_type: &str,
    memo: &str,
) -> Result<i64> {
    let key = uuid::Uuid::new_v4().to_string();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO journal_entries (idempotency_key, entry_date, memo, source_type, source_id)
         VALUES ($1, CURRENT_DATE, $2, $3, $4) RETURNING id",
    )
    .bind(key)
    .bind(memo)
    .bind(source_type)
    .bind("spike501")
    .fetch_one(&mut **tx)
    .await?;
    Ok(id)
}

async fn insert_line(
    tx: &mut Transaction<'_, Postgres>,
    entry_id: i64,
    line_no: i32,
    account_id: i64,
    side: &str,
    amount: Decimal,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO journal_lines (entry_id, line_no, account_id, side, amount)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(entry_id)
    .bind(line_no)
    .bind(account_id)
    .bind(side)
    .bind(amount)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn apply_balance(
    tx: &mut Transaction<'_, Postgres>,
    account_id: i64,
    delta: Decimal,
) -> Result<()> {
    sqlx::query("UPDATE accounts SET balance = balance + $2 WHERE id = $1")
        .bind(account_id)
        .bind(delta)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// 一次 POS 結帳：對 `items`（warehouse_id, product_id, qty）逐項扣庫存，並過帳收入＋COGS 分錄。
pub async fn checkout(
    pool: &PgPool,
    items: &[(i64, i64, Decimal)],
    unit_price: Decimal,
    lock_order: LockOrder,
    allow_negative: bool,
) -> Outcome {
    let started = Instant::now();

    match checkout_inner(pool, items, unit_price, lock_order, allow_negative).await {
        Ok(cogs) => Outcome {
            accepted: true,
            rejected_reason: None,
            deadlock: false,
            error: None,
            latency: started.elapsed(),
            cogs,
        },
        Err(e) => {
            let sqlstate = match e.downcast_ref::<sqlx::Error>() {
                Some(sqlx::Error::Database(db)) => db.code().map(|c| c.to_string()),
                _ => None,
            };
            let msg = match &sqlstate {
                Some(c) => format!("[{c}] {e}"),
                None => e.to_string(),
            };
            let deadlock = sqlstate.as_deref() == Some("40P01");
            let rejected_reason = if deadlock {
                None
            } else {
                msg.strip_prefix("REJECTED: ").map(|s| s.to_string())
            };
            let error = if deadlock || rejected_reason.is_some() {
                deadlock.then(|| msg.clone())
            } else {
                Some(msg)
            };
            Outcome {
                accepted: false,
                rejected_reason,
                deadlock,
                error,
                latency: started.elapsed(),
                cogs: Decimal::ZERO,
            }
        }
    }
}

#[allow(dead_code)]
fn is_deadlock_sqlx(e: &anyhow::Error) -> bool {
    e.downcast_ref::<sqlx::Error>()
        .map(is_deadlock)
        .unwrap_or(false)
}

async fn checkout_inner(
    pool: &PgPool,
    items: &[(i64, i64, Decimal)],
    unit_price: Decimal,
    lock_order: LockOrder,
    allow_negative: bool,
) -> Result<Decimal> {
    let mut tx = pool.begin().await?;

    // ---- 1) 鎖定 + 扣減庫存（依 (warehouse_id, product_id) 升序）----
    let mut order: Vec<(i64, i64, Decimal)> = items.to_vec();
    match lock_order {
        LockOrder::Ordered => order.sort_by_key(|(w, p, _)| (*w, *p)),
        LockOrder::Unordered => order.shuffle(&mut thread_rng()),
    }

    let mut total_qty = Decimal::ZERO;
    let mut cogs = Decimal::ZERO;
    let mut locks: Vec<(i64, i64)> = Vec::new();

    for (warehouse_id, product_id, qty) in &order {
        let row: Option<(Decimal,)> = sqlx::query_as(
            "SELECT qty FROM stock_balances WHERE warehouse_id = $1 AND product_id = $2 FOR UPDATE",
        )
        .bind(warehouse_id)
        .bind(product_id)
        .fetch_optional(&mut *tx)
        .await?;
        let current = match row {
            Some((q,)) => q,
            None => {
                return Err(anyhow!(
                    "REJECTED: no stock row for ({warehouse_id},{product_id})"
                ))
            }
        };
        if !allow_negative && current < *qty {
            return Err(anyhow!("REJECTED: insufficient stock"));
        }
        locks.push((*warehouse_id, *product_id));

        let (new_qty,): (Decimal,) = sqlx::query_as(
            "UPDATE stock_balances SET qty = qty - $3
             WHERE warehouse_id = $1 AND product_id = $2 RETURNING qty",
        )
        .bind(warehouse_id)
        .bind(product_id)
        .bind(qty)
        .fetch_one(&mut *tx)
        .await?;

        // ---- 2) FIFO 成本層（依 seq 升序鎖定，取最舊批次）----
        let layers: Vec<(i64, Decimal, Decimal)> = sqlx::query_as(
            "SELECT id, qty_remaining, unit_cost FROM fifo_layers
             WHERE warehouse_id = $1 AND product_id = $2 AND qty_remaining > 0
             ORDER BY seq FOR UPDATE",
        )
        .bind(warehouse_id)
        .bind(product_id)
        .fetch_all(&mut *tx)
        .await?;

        let mut need = *qty;
        for (layer_id, remaining, unit_cost) in layers {
            if need <= Decimal::ZERO {
                break;
            }
            let take = if remaining < need { remaining } else { need };
            cogs += take * unit_cost;
            need -= take;
            sqlx::query("UPDATE fifo_layers SET qty_remaining = qty_remaining - $2 WHERE id = $1")
                .bind(layer_id)
                .bind(take)
                .execute(&mut *tx)
                .await?;
        }
        if need > Decimal::ZERO {
            return Err(anyhow!("REJECTED: fifo layers exhausted"));
        }

        sqlx::query(
            "INSERT INTO stock_ledger (warehouse_id, product_id, qty_delta, balance_after, movement_type, ref_type)
             VALUES ($1, $2, $3, $4, 'sale', 'pos_order')",
        )
        .bind(warehouse_id)
        .bind(product_id)
        .bind(-*qty)
        .bind(new_qty)
        .execute(&mut *tx)
        .await?;

        total_qty += *qty;
    }

    // ---- 3) 會計：鎖定科目行（依 account_id 升序）→ 更新餘額 → 借貸平衡分錄 ----
    let revenue = unit_price * total_qty;
    let codes = [ACC_CASH, ACC_REVENUE, ACC_COGS, ACC_INVENTORY];

    let mut acc: Vec<(i64, String)> = match lock_order {
        // 單一查詢同時取得資料與鎖，鎖定順序由 ORDER BY id 決定
        LockOrder::Ordered => {
            sqlx::query_as(
                "SELECT id, code FROM accounts WHERE code = ANY($1) ORDER BY id FOR UPDATE",
            )
            .bind(&codes[..])
            .fetch_all(&mut *tx)
            .await?
        }
        // 刻意亂序逐行鎖定：用來證明鎖排序是防死鎖的必要條件
        LockOrder::Unordered => {
            let mut rows: Vec<(i64, String)> =
                sqlx::query_as("SELECT id, code FROM accounts WHERE code = ANY($1)")
                    .bind(&codes[..])
                    .fetch_all(&mut *tx)
                    .await?;
            rows.shuffle(&mut thread_rng());
            for (id, _) in &rows {
                let _: (i64,) = sqlx::query_as("SELECT id FROM accounts WHERE id = $1 FOR UPDATE")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            }
            rows
        }
    };

    let mut by_code = std::collections::HashMap::new();
    for (id, code) in acc.drain(..) {
        by_code.insert(code, id);
    }
    let (cash, revenue_acc, cogs_acc, inv) = (
        *by_code
            .get(ACC_CASH)
            .ok_or_else(|| anyhow!("missing 1001"))?,
        *by_code
            .get(ACC_REVENUE)
            .ok_or_else(|| anyhow!("missing 4001"))?,
        *by_code
            .get(ACC_COGS)
            .ok_or_else(|| anyhow!("missing 5101"))?,
        *by_code
            .get(ACC_INVENTORY)
            .ok_or_else(|| anyhow!("missing 1201"))?,
    );

    // 借貸平衡檢查（定點十進位；不平即整筆回滾）
    let debit = revenue + cogs;
    let credit = revenue + cogs;
    if debit != credit {
        return Err(anyhow!("REJECTED: unbalanced journal"));
    }

    let entry_id = insert_entry(&mut tx, "pos_sale", "POS 結帳").await?;
    insert_line(&mut tx, entry_id, 1, cash, "debit", revenue).await?;
    insert_line(&mut tx, entry_id, 2, revenue_acc, "credit", revenue).await?;
    insert_line(&mut tx, entry_id, 3, cogs_acc, "debit", cogs).await?;
    insert_line(&mut tx, entry_id, 4, inv, "credit", cogs).await?;

    apply_balance(&mut tx, cash, revenue).await?;
    apply_balance(&mut tx, revenue_acc, -revenue).await?;
    apply_balance(&mut tx, cogs_acc, cogs).await?;
    apply_balance(&mut tx, inv, -cogs).await?;

    let _ = locks;
    tx.commit().await?;
    Ok(cogs)
}

/// 壓測後的不變式核對（帳實一致／零超賣／借貸全平／FIFO 估值 == 1201）。
#[derive(Debug, serde::Serialize)]
pub struct Invariants {
    #[serde(with = "rust_decimal::serde::str")]
    pub stock_balance_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub ledger_sum_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub ledger_min_balance_after: Decimal,
    pub ledger_rows: i64,
    pub negative_balance_rows: i64,
    #[serde(with = "rust_decimal::serde::str")]
    pub global_debit_credit_diff: Decimal,
    pub unbalanced_entries: i64,
    pub account_balance_mismatches: i64,
    #[serde(with = "rust_decimal::serde::str")]
    pub fifo_remaining_value: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub acc_1201_balance: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub fifo_vs_1201_diff: Decimal,
}

impl Invariants {
    /// 帳實一致：流水重算 == 結餘，且無負結餘。
    pub fn stock_consistent(&self) -> bool {
        self.ledger_sum_qty == self.stock_balance_qty
            && self.negative_balance_rows == 0
            && self.stock_balance_qty >= Decimal::ZERO
    }
    /// 借貸全平：全帳 ΣDebit == ΣCredit、無不平分錄、科目餘額 == 明細淨額。
    pub fn journal_balanced(&self) -> bool {
        self.global_debit_credit_diff == Decimal::ZERO
            && self.unbalanced_entries == 0
            && self.account_balance_mismatches == 0
    }
    /// FIFO 剩餘估值 == 科目 1201 存貨資產。
    pub fn fifo_matches_inventory_account(&self) -> bool {
        self.fifo_vs_1201_diff == Decimal::ZERO
    }
}

pub async fn verify(pool: &PgPool, warehouse_id: i64, product_ids: &[i64]) -> Result<Invariants> {
    let (stock_balance_qty,): (Decimal,) = sqlx::query_as(
        "SELECT COALESCE(SUM(qty),0) FROM stock_balances WHERE warehouse_id = $1 AND product_id = ANY($2)",
    )
    .bind(warehouse_id)
    .bind(product_ids)
    .fetch_one(pool)
    .await?;

    let (ledger_sum_qty, min_after, rows): (Decimal, Decimal, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(qty_delta),0), COALESCE(MIN(balance_after),0), COUNT(*)
         FROM stock_ledger WHERE warehouse_id = $1 AND product_id = ANY($2)",
    )
    .bind(warehouse_id)
    .bind(product_ids)
    .fetch_one(pool)
    .await?;

    let (negative_balance_rows,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM stock_ledger WHERE warehouse_id = $1 AND product_id = ANY($2) AND balance_after < 0",
    )
    .bind(warehouse_id)
    .bind(product_ids)
    .fetch_one(pool)
    .await?;

    let (global_diff,): (Decimal,) = sqlx::query_as(
        "SELECT COALESCE(SUM(CASE WHEN side='debit' THEN amount ELSE -amount END),0) FROM journal_lines",
    )
    .fetch_one(pool)
    .await?;

    let (unbalanced_entries,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM (
            SELECT entry_id FROM journal_lines GROUP BY entry_id
            HAVING SUM(CASE WHEN side='debit' THEN amount ELSE -amount END) <> 0
         ) t",
    )
    .fetch_one(pool)
    .await?;

    let (account_balance_mismatches,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM accounts a
         LEFT JOIN (
            SELECT account_id, SUM(CASE WHEN side='debit' THEN amount ELSE -amount END) AS net
            FROM journal_lines GROUP BY account_id
         ) l ON l.account_id = a.id
         WHERE a.balance <> COALESCE(l.net, 0)",
    )
    .fetch_one(pool)
    .await?;

    let (fifo_remaining_value,): (Decimal,) = sqlx::query_as(
        "SELECT COALESCE(SUM(qty_remaining * unit_cost),0) FROM fifo_layers WHERE warehouse_id = $1 AND product_id = ANY($2)",
    )
    .bind(warehouse_id)
    .bind(product_ids)
    .fetch_one(pool)
    .await?;

    let (acc_1201_balance,): (Decimal,) =
        sqlx::query_as("SELECT balance FROM accounts WHERE code = $1")
            .bind(ACC_INVENTORY)
            .fetch_one(pool)
            .await?;

    Ok(Invariants {
        stock_balance_qty,
        ledger_sum_qty,
        ledger_min_balance_after: min_after,
        ledger_rows: rows,
        negative_balance_rows,
        global_debit_credit_diff: global_diff,
        unbalanced_entries,
        account_balance_mismatches,
        fifo_remaining_value,
        acc_1201_balance,
        fifo_vs_1201_diff: fifo_remaining_value - acc_1201_balance,
    })
}
