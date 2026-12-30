//! SPIKE-501 探針（回歸測試）：把 Spike 要驗證的不變式固化成可重跑斷言。
//!
//! 跑法：cargo test --release -- --test-threads=1
//! 前置：docker compose up -d && psql < sql/001_schema.sql
//!
//! 每個測試自帶 fixture（warehouse_id = 1），並用全域鎖序列化，避免互相踩到。

use rust_decimal::Decimal;
use spike501_proto::ops::{checkout, reset_fixture, verify};
use spike501_proto::{pool, LockOrder};
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

fn fixture_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

const WH: i64 = 1;

/// DoD-3 核心斷言：50 concurrent workers 搶扣同一商品，零超賣 + 借貸全平 + 無死鎖。
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn given_50_workers_on_same_product_when_stock_scarce_then_no_oversell_and_balanced() {
    let _guard = fixture_lock().lock().await;
    let workers = 50usize;
    let ops = 10usize;
    let opening = Decimal::from(100);
    let pool = pool(workers as u32 + 4)
        .await
        .expect("db 未啟動？先跑 docker compose up -d");
    reset_fixture(&pool, WH, &[1], opening, 10, Decimal::from(100))
        .await
        .unwrap();

    let pool = Arc::new(pool);
    let mut hs = Vec::new();
    for _ in 0..workers {
        let p = pool.clone();
        hs.push(tokio::spawn(async move {
            let mut ok = 0usize;
            let mut dl = 0usize;
            for _ in 0..ops {
                let r = checkout(
                    &p,
                    &[(WH, 1, Decimal::ONE)],
                    Decimal::from(1000),
                    LockOrder::Ordered,
                    false,
                )
                .await;
                if r.accepted {
                    ok += 1;
                }
                if r.deadlock {
                    dl += 1;
                }
            }
            (ok, dl)
        }));
    }
    let mut accepted = 0usize;
    let mut deadlocks = 0usize;
    for h in hs {
        let (o, d) = h.await.unwrap();
        accepted += o;
        deadlocks += d;
    }

    let inv = verify(&pool, WH, &[1]).await.unwrap();
    println!("accepted={accepted} inv={inv:?}");

    // 零超賣：不超過期初庫存，且帳實一致、無負結餘
    assert!(accepted <= 100, "超賣：accepted={accepted} > 期初 100");
    assert_eq!(
        inv.stock_balance_qty,
        opening - Decimal::from(accepted),
        "結餘 = 期初 - 成功筆數"
    );
    assert!(
        inv.stock_consistent(),
        "流水重算必須等於結餘（帳實一致），實際 {inv:?}"
    );

    // 借貸全平
    assert!(inv.journal_balanced(), "全帳借貸必須全平，實際 {inv:?}");

    // FIFO 估值 == 存貨資產科目
    assert!(
        inv.fifo_matches_inventory_account(),
        "FIFO 剩餘估值必須等於科目 1201，實際 {inv:?}"
    );

    // 無死鎖
    assert_eq!(deadlocks, 0, "升序鎖排序下不應有死鎖");
}

/// 防死鎖契約的正例：跨 2 商品 + 升序鎖序 → 零死鎖。
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn given_two_products_when_locks_ordered_then_no_deadlock() {
    let _guard = fixture_lock().lock().await;
    let workers = 50usize;
    let pool = pool(workers as u32 + 4).await.unwrap();
    reset_fixture(
        &pool,
        WH,
        &[1, 2],
        Decimal::from(200),
        10,
        Decimal::from(100),
    )
    .await
    .unwrap();

    let deadlocks = run_workers(pool.clone(), workers, 10, &[1, 2], LockOrder::Ordered).await;
    let inv = verify(&pool, WH, &[1, 2]).await.unwrap();

    assert_eq!(deadlocks, 0, "升序鎖排序下不應有死鎖");
    assert!(inv.journal_balanced(), "實際 {inv:?}");
    assert!(inv.stock_consistent(), "實際 {inv:?}");
    assert!(inv.fifo_matches_inventory_account(), "實際 {inv:?}");
}

/// 反例（證明「鎖排序」是必要條件而非巧合）：同樣負載但隨機鎖序 → 必然出現死鎖。
///
/// 若此測試失敗（0 死鎖），代表實驗設計無效（例如併發度不足），
/// 必須調整參數重跑，不可逕自當成「鎖排序無關緊要」。
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn given_two_products_when_locks_unordered_then_deadlocks_are_observed() {
    let _guard = fixture_lock().lock().await;
    let workers = 50usize;
    let pool = pool(workers as u32 + 4).await.unwrap();
    reset_fixture(
        &pool,
        WH,
        &[1, 2],
        Decimal::from(200),
        10,
        Decimal::from(100),
    )
    .await
    .unwrap();

    let deadlocks = run_workers(pool.clone(), workers, 20, &[1, 2], LockOrder::Unordered).await;
    let inv = verify(&pool, WH, &[1, 2]).await.unwrap();

    // 即使有死鎖，被回滾的交易必須零副作用：帳仍然是平的
    assert!(inv.journal_balanced(), "死鎖回滾不得留下半筆分錄：{inv:?}");
    assert!(inv.stock_consistent(), "{inv:?}");
    assert!(inv.fifo_matches_inventory_account(), "{inv:?}");
    assert!(
        deadlocks > 0,
        "實驗無效：隨機鎖序下 0 死鎖，無法證明鎖排序的必要性（請提高併發或交易長度重跑）"
    );
}

/// JSONB GIN 索引正確性：索引掃描結果必須與全表掃描完全一致。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn given_gin_index_when_querying_then_results_match_seq_scan() {
    let _guard = fixture_lock().lock().await;
    let pool = pool(4).await.unwrap();
    sqlx::query("TRUNCATE products RESTART IDENTITY")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO products (sku, barcode, name, price, custom_fields) VALUES
         ('T-1','T-1','a', 1, '{\"stone_type\":\"jade\",\"is_certified\":true}'),
         ('T-2','T-2','b', 2, '{\"stone_type\":\"jade\",\"is_certified\":false}'),
         ('T-3','T-3','c', 3, '{\"stone_type\":\"gold\",\"is_certified\":true}')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let q = "SELECT sku FROM products WHERE custom_fields @> '{\"stone_type\":\"jade\",\"is_certified\":true}'::jsonb ORDER BY sku";
    let with_index: Vec<(String,)> = sqlx::query_as(q).fetch_all(&pool).await.unwrap();

    sqlx::query("DROP INDEX IF EXISTS idx_products_custom_gin")
        .execute(&pool)
        .await
        .unwrap();
    let without_index: Vec<(String,)> = sqlx::query_as(q).fetch_all(&pool).await.unwrap();

    sqlx::query(
        "CREATE INDEX idx_products_custom_gin ON products USING GIN (custom_fields jsonb_path_ops)",
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(with_index, without_index, "GIN 索引不得改變查詢結果");
    assert_eq!(
        with_index,
        vec![("T-1".to_string(),)],
        "containment 過濾必須精準"
    );
}

async fn run_workers(
    pool: sqlx::PgPool,
    workers: usize,
    ops: usize,
    products: &[i64],
    order: LockOrder,
) -> usize {
    use rand::seq::SliceRandom;
    let mut hs = Vec::new();
    for _ in 0..workers {
        let p = pool.clone();
        let pids = products.to_vec();
        hs.push(tokio::spawn(async move {
            let mut dl = 0usize;
            for _ in 0..ops {
                let mut v = pids.clone();
                v.shuffle(&mut rand::thread_rng());
                let items: Vec<(i64, i64, Decimal)> =
                    v.into_iter().map(|pid| (WH, pid, Decimal::ONE)).collect();
                let r = checkout(&p, &items, Decimal::from(1000), order, false).await;
                if r.deadlock {
                    dl += 1;
                }
            }
            dl
        }));
    }
    let mut deadlocks = 0usize;
    for h in hs {
        deadlocks += h.await.unwrap();
    }
    deadlocks
}
