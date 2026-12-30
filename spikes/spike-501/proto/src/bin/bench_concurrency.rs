//! DoD-3：≥50 concurrent workers 搶扣同一商品庫存 + 同步更新會計科目餘額。
//!
//! 三個情境（由 scripts/run_all.sh 依序跑）：
//!   a_same_product_ordered     50 workers 搶同一商品，庫存刻意不足（測零超賣 + 拒絕路徑）
//!   b_two_products_unordered   50 workers 跨 2 商品 + 隨機鎖序（反例：證明會死鎖）
//!   c_two_products_ordered     50 workers 跨 2 商品 + 升序鎖序（正例：證明排序有效）
//!
//! 用法：cargo run --release --bin bench_concurrency -- <scenario> [workers] [ops] [opening_qty]

use anyhow::Result;
use rand::seq::SliceRandom;
use rand::thread_rng;
use rust_decimal::Decimal;
use spike501_proto::ops::{checkout, reset_fixture, verify, Outcome};
use spike501_proto::{pct, pool, LockOrder};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

#[derive(serde::Serialize)]
struct Report {
    scenario: String,
    workers: usize,
    ops_per_worker: usize,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    deadlocks: usize,
    other_errors: usize,
    error_samples: Vec<String>,
    wall_ms: f64,
    throughput_ops_per_sec: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    invariants: spike501_proto::ops::Invariants,
    zero_oversell: bool,
    journal_balanced: bool,
    no_deadlock: bool,
    fifo_matches_1201: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let scenario = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "a_same_product_ordered".into());
    let workers: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(50);
    let ops: usize = std::env::args()
        .nth(3)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);

    let (n_products, lock_order, opening_qty, default_name) = match scenario.as_str() {
        "a_same_product_ordered" => (
            1usize,
            LockOrder::Ordered,
            Decimal::from(600),
            scenario.clone(),
        ),
        "b_two_products_unordered" => (
            2,
            LockOrder::Unordered,
            Decimal::from(300),
            scenario.clone(),
        ),
        "c_two_products_ordered" => (2, LockOrder::Ordered, Decimal::from(300), scenario.clone()),
        other => anyhow::bail!("unknown scenario {other}"),
    };
    let opening_qty: Decimal = std::env::args()
        .nth(4)
        .and_then(|s| Decimal::from_str(&s).ok())
        .unwrap_or(opening_qty);

    let out_dir = std::env::var("SPIKE_RESULTS_DIR").unwrap_or_else(|_| "results".to_string());
    let pool = pool(workers as u32 + 8).await?;

    let warehouse_id: i64 = 1;
    let product_ids: Vec<i64> = (1..=n_products as i64).collect();

    reset_fixture(
        &pool,
        warehouse_id,
        &product_ids,
        opening_qty,
        10,
        Decimal::from(100),
    )
    .await?;

    let attempts = workers * ops;
    println!("== SPIKE-501 DoD-3 併發壓測：{default_name} ==");
    println!(
        "workers={workers} ops/worker={ops} attempts={attempts} products={n_products} lock_order={} opening_qty/商品={opening_qty}",
        lock_order.as_str()
    );

    let pool = Arc::new(pool);
    let started = Instant::now();
    let mut handles = Vec::new();
    for w in 0..workers {
        let p = pool.clone();
        let pids = product_ids.clone();
        handles.push(tokio::spawn(async move {
            let mut out: Vec<Outcome> = Vec::with_capacity(ops);
            for i in 0..ops {
                // 每個 attempt 隨機決定要扣哪個商品（多商品時）；單商品時全部撞同一行
                let mut items: Vec<(i64, i64, Decimal)> = Vec::new();
                if pids.len() == 1 {
                    items.push((1, pids[0], Decimal::ONE));
                } else {
                    let mut v = pids.clone();
                    v.shuffle(&mut thread_rng());
                    for pid in v {
                        items.push((1, pid, Decimal::ONE));
                    }
                }
                let _ = (w, i);
                out.push(checkout(&p, &items, Decimal::from(1000), lock_order, false).await);
            }
            out
        }));
    }

    let mut outcomes: Vec<Outcome> = Vec::with_capacity(attempts);
    for h in handles {
        outcomes.extend(h.await?);
    }
    let wall = started.elapsed();

    let accepted = outcomes.iter().filter(|o| o.accepted).count();
    let rejected = outcomes
        .iter()
        .filter(|o| o.rejected_reason.is_some())
        .count();
    let deadlocks = outcomes.iter().filter(|o| o.deadlock).count();
    let other_errors = outcomes
        .iter()
        .filter(|o| o.error.is_some() && !o.deadlock)
        .count();

    let mut error_samples: Vec<String> = Vec::new();
    for o in &outcomes {
        if let Some(e) = &o.error {
            let short: String = e.chars().take(160).collect();
            if !error_samples.contains(&short) && error_samples.len() < 5 {
                error_samples.push(short);
            }
        }
    }

    let mut lat: Vec<u64> = outcomes
        .iter()
        .map(|o| o.latency.as_micros() as u64)
        .collect();
    lat.sort_unstable();

    let inv = verify(&pool, warehouse_id, &product_ids).await?;

    let zero_oversell = inv.stock_consistent();
    let journal_balanced = inv.journal_balanced();
    let no_deadlock = deadlocks == 0;
    let fifo_matches_1201 = inv.fifo_matches_inventory_account();

    let report = Report {
        scenario: default_name.clone(),
        workers,
        ops_per_worker: ops,
        attempts,
        accepted,
        rejected,
        deadlocks,
        other_errors,
        error_samples,
        wall_ms: wall.as_secs_f64() * 1000.0,
        throughput_ops_per_sec: attempts as f64 / wall.as_secs_f64(),
        p50_ms: pct(&lat, 0.50),
        p95_ms: pct(&lat, 0.95),
        p99_ms: pct(&lat, 0.99),
        max_ms: pct(&lat, 1.0),
        invariants: inv,
        zero_oversell,
        journal_balanced,
        no_deadlock,
        fifo_matches_1201,
    };

    println!(
        "  attempts={} accepted={} rejected(庫存不足)={} deadlocks={} other_errors={}",
        report.attempts, report.accepted, report.rejected, report.deadlocks, report.other_errors
    );
    println!(
        "  wall={:.1}ms throughput={:.1} ops/s | p50={:.2}ms p95={:.2}ms p99={:.2}ms max={:.2}ms",
        report.wall_ms,
        report.throughput_ops_per_sec,
        report.p50_ms,
        report.p95_ms,
        report.p99_ms,
        report.max_ms
    );
    for e in &report.error_samples {
        println!("  ⚠️ 非死鎖錯誤樣本：{e}");
    }
    println!(
        "  不變式：庫存結餘={} 流水合計={} 流水最少 balance_after={} | 全帳借貸差={} 不平分錄={} 科目餘額不符={}",
        report.invariants.stock_balance_qty,
        report.invariants.ledger_sum_qty,
        report.invariants.ledger_min_balance_after,
        report.invariants.global_debit_credit_diff,
        report.invariants.unbalanced_entries,
        report.invariants.account_balance_mismatches
    );
    println!(
        "  FIFO 剩餘估值={} 科目1201={} 差={}",
        report.invariants.fifo_remaining_value,
        report.invariants.acc_1201_balance,
        report.invariants.fifo_vs_1201_diff
    );
    println!(
        "  ✅零超賣={} ✅借貸全平={} ✅無死鎖={} ✅FIFO==1201={}",
        report.zero_oversell, report.journal_balanced, report.no_deadlock, report.fifo_matches_1201
    );

    std::fs::create_dir_all(&out_dir)?;
    let label = std::env::var("SPIKE_RUN_LABEL").unwrap_or_default();
    let suffix = if label.is_empty() {
        String::new()
    } else {
        format!("_{label}")
    };
    let path = format!("{out_dir}/concurrency_{default_name}_{workers}w{suffix}.json");
    std::fs::write(&path, serde_json::to_string_pretty(&report)?)?;
    println!("  結果已寫入 {path}");
    Ok(())
}
