//! DoD-2：實測 PostgreSQL JSONB Custom Fields 用 GIN 索引的查詢效能。
//!
//! 量度方式：對每組「索引配置 × 查詢」跑固定次數，記錄每次延遲（微秒），
//! 計算 p50/p95/p99；同時用 EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) 捕捉實際計畫，
//! 以證明索引真的被用到（而非「剛好很快」）。
//!
//! 用法：cargo run --release --bin bench_jsonb -- [iterations] [concurrency]

use anyhow::Result;
use spike501_proto::{pct, pool};
use std::time::Instant;

/// 一組查詢：每個查詢提供 5 個字面值變體，輪流使用以避免單一字面值的快取偏誤。
struct BenchQuery {
    name: &'static str,
    variants: Vec<&'static str>,
}

const _LIST_COLS: &str = "id, sku, name, price, custom_fields";

fn queries() -> Vec<BenchQuery> {
    vec![
        BenchQuery {
            // (1) 後台列表：等值過濾 + ORDER BY id LIMIT 20
            //     ⚠️ 注意：此形狀下 PostgreSQL 會走 pkey 有序掃描「邊掃邊過濾」，
            //     索引用唔到，所以下面另設 (2)(3)(4) 才能真正量度 GIN 的價值。
            name: "q1_list_eq_ordered_limit",
            variants: vec![
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"diamond\"}'::jsonb ORDER BY id LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"ruby\"}'::jsonb ORDER BY id LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"jade\"}'::jsonb ORDER BY id LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"gold\"}'::jsonb ORDER BY id LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"pearl\"}'::jsonb ORDER BY id LIMIT 20",
            ],
        },
        BenchQuery {
            // (2) 篩選面板：等值過濾、唔排序、只要頭 20 筆 → GIN Bitmap Index Scan 的主場
            name: "q2_filter_eq_limit20",
            variants: vec![
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"diamond\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"ruby\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"jade\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"gold\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"pearl\"}'::jsonb LIMIT 20",
            ],
        },
        BenchQuery {
            // (3) 高選擇性精準查詢：用行業自定義欄位（證書號）反查唯一一筆，無 LIMIT
            //     無索引 = 全表掃描；有 GIN = 直接命中
            name: "q3_selective_cert_lookup",
            variants: vec![
                "SELECT id, sku FROM products WHERE custom_fields @> '{\"gia_cert_no\":\"GIA-00000001\"}'::jsonb",
                "SELECT id, sku FROM products WHERE custom_fields @> '{\"gia_cert_no\":\"GIA-00000002\"}'::jsonb",
                "SELECT id, sku FROM products WHERE custom_fields @> '{\"gia_cert_no\":\"GIA-00000003\"}'::jsonb",
                "SELECT id, sku FROM products WHERE custom_fields @> '{\"gia_cert_no\":\"GIA-00000004\"}'::jsonb",
                "SELECT id, sku FROM products WHERE custom_fields @> '{\"gia_cert_no\":\"GIA-00000005\"}'::jsonb",
            ],
        },
        BenchQuery {
            // (4) 統計／報表：COUNT 全部符合的筆數，必須完整求值
            name: "q4_count_matches",
            variants: vec![
                "SELECT COUNT(*) FROM products WHERE custom_fields @> '{\"stone_type\":\"diamond\"}'::jsonb",
                "SELECT COUNT(*) FROM products WHERE custom_fields @> '{\"stone_type\":\"ruby\"}'::jsonb",
                "SELECT COUNT(*) FROM products WHERE custom_fields @> '{\"stone_type\":\"jade\"}'::jsonb",
                "SELECT COUNT(*) FROM products WHERE custom_fields @> '{\"stone_type\":\"gold\"}'::jsonb",
                "SELECT COUNT(*) FROM products WHERE custom_fields @> '{\"stone_type\":\"pearl\"}'::jsonb",
            ],
        },
        BenchQuery {
            // (5) 數值範圍過濾 custom field：GIN 幫不到，需要 btree expression index
            name: "q5_number_range",
            variants: vec![
                "SELECT id FROM products WHERE (custom_fields->>'gold_weight_g')::numeric BETWEEN 10 AND 12",
                "SELECT id FROM products WHERE (custom_fields->>'gold_weight_g')::numeric BETWEEN 20 AND 22",
                "SELECT id FROM products WHERE (custom_fields->>'gold_weight_g')::numeric BETWEEN 30 AND 32",
                "SELECT id FROM products WHERE (custom_fields->>'gold_weight_g')::numeric BETWEEN 40 AND 42",
                "SELECT id FROM products WHERE (custom_fields->>'gold_weight_g')::numeric BETWEEN 5 AND 7",
            ],
        },
        BenchQuery {
            // (6) 多欄 AND（enum + boolean）
            name: "q6_multi_field_and",
            variants: vec![
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"jade\",\"is_certified\":true}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"gold\",\"is_certified\":true}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"diamond\",\"is_certified\":false}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"ruby\",\"is_certified\":true}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"stone_type\":\"pearl\",\"is_certified\":false}'::jsonb LIMIT 20",
            ],
        },
        BenchQuery {
            // (7) custom field + 正規欄位混合過濾（後台列表的真實形狀）
            name: "q7_gin_plus_column",
            variants: vec![
                "SELECT id FROM products WHERE is_active AND price < 5000 AND custom_fields @> '{\"stone_type\":\"gold\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE is_active AND price < 3000 AND custom_fields @> '{\"stone_type\":\"jade\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE is_active AND price < 7000 AND custom_fields @> '{\"stone_type\":\"ruby\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE is_active AND price < 2000 AND custom_fields @> '{\"stone_type\":\"pearl\"}'::jsonb LIMIT 20",
                "SELECT id FROM products WHERE is_active AND price < 9000 AND custom_fields @> '{\"stone_type\":\"diamond\"}'::jsonb LIMIT 20",
            ],
        },
        BenchQuery {
            // (8) 前綴搜尋 custom field 字串：GIN 不支援 LIKE，需要 text_pattern_ops
            name: "q8_string_prefix",
            variants: vec![
                "SELECT id FROM products WHERE custom_fields @> '{\"is_certified\":true}'::jsonb AND (custom_fields->>'gia_cert_no') LIKE 'GIA-12%' LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"is_certified\":true}'::jsonb AND (custom_fields->>'gia_cert_no') LIKE 'GIA-34%' LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"is_certified\":true}'::jsonb AND (custom_fields->>'gia_cert_no') LIKE 'GIA-56%' LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"is_certified\":true}'::jsonb AND (custom_fields->>'gia_cert_no') LIKE 'GIA-78%' LIMIT 20",
                "SELECT id FROM products WHERE custom_fields @> '{\"is_certified\":true}'::jsonb AND (custom_fields->>'gia_cert_no') LIKE 'GIA-90%' LIMIT 20",
            ],
        },
        BenchQuery {
            // (9) 後台列表深頁 OFFSET（反例：示範為何要 keyset pagination）
            name: "q9_list_offset_paging",
            variants: vec![
                "SELECT id, sku, name, price, custom_fields FROM products WHERE is_active ORDER BY id LIMIT 20 OFFSET 1000",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE is_active ORDER BY id LIMIT 20 OFFSET 3000",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE is_active ORDER BY id LIMIT 20 OFFSET 5000",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE is_active ORDER BY id LIMIT 20 OFFSET 7000",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE is_active ORDER BY id LIMIT 20 OFFSET 9000",
            ],
        },
        BenchQuery {
            // (10) POS 掃碼：條碼精準查詢（M00-US-003 AC-1 要求 < 200ms）
            name: "q10_barcode_lookup",
            variants: vec![
                "SELECT id, sku, name, price, custom_fields FROM products WHERE barcode = 'BAR1000000000001'",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE barcode = 'BAR1000000000002'",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE barcode = 'BAR1000000000003'",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE barcode = 'BAR1000000000004'",
                "SELECT id, sku, name, price, custom_fields FROM products WHERE barcode = 'BAR1000000000005'",
            ],
        },
    ]
}

struct IndexConfig {
    name: &'static str,
    ddl: Vec<&'static str>,
}

fn index_configs() -> Vec<IndexConfig> {
    vec![
        IndexConfig {
            name: "A_no_index",
            ddl: vec![
                "DROP INDEX IF EXISTS idx_products_custom_gin",
                "DROP INDEX IF EXISTS idx_products_gold_weight",
                "DROP INDEX IF EXISTS idx_products_gia_cert",
            ],
        },
        IndexConfig {
            name: "B_gin_only",
            ddl: vec![
                "DROP INDEX IF EXISTS idx_products_custom_gin",
                "DROP INDEX IF EXISTS idx_products_gold_weight",
                "DROP INDEX IF EXISTS idx_products_gia_cert",
                "CREATE INDEX idx_products_custom_gin ON products USING GIN (custom_fields jsonb_path_ops)",
            ],
        },
        IndexConfig {
            name: "C_gin_plus_expr",
            ddl: vec![
                "DROP INDEX IF EXISTS idx_products_custom_gin",
                "DROP INDEX IF EXISTS idx_products_gold_weight",
                "DROP INDEX IF EXISTS idx_products_gia_cert",
                "CREATE INDEX idx_products_custom_gin ON products USING GIN (custom_fields jsonb_path_ops)",
                "CREATE INDEX idx_products_gold_weight ON products (((custom_fields->>'gold_weight_g')::numeric))",
                "CREATE INDEX idx_products_gia_cert ON products ((custom_fields->>'gia_cert_no') text_pattern_ops)",
            ],
        },
    ]
}

#[derive(serde::Serialize)]
struct Measurement {
    index_config: String,
    query: String,
    iterations: usize,
    concurrency: usize,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    rows_returned: i64,
    plan_chain: String,
    gin_used: bool,
    target_p95_under_100ms: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let iterations: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2_000);
    let concurrency: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(16);
    let out_dir = std::env::var("SPIKE_RESULTS_DIR").unwrap_or_else(|_| "results".to_string());

    let pool = pool(concurrency as u32 + 4).await?;
    let (rows,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products")
        .fetch_one(&pool)
        .await?;

    // 準備 q3 用嘅高選擇性 marker（id 1..5 各帶一個獨一無二的證書號）
    for i in 1..=5i64 {
        let cert = format!("GIA-{i:08}");
        sqlx::query(
            "UPDATE products SET custom_fields = custom_fields || jsonb_build_object('gia_cert_no', $2::text)
             WHERE id = $1",
        )
        .bind(i)
        .bind(cert)
        .execute(&pool)
        .await?;
    }

    println!("== SPIKE-501 DoD-2 JSONB 效能壓測 ==");
    println!(
        "products = {rows} / iterations per query = {iterations} / concurrency = {concurrency}"
    );

    let mut all = Vec::new();

    for cfg in index_configs() {
        for stmt in &cfg.ddl {
            sqlx::query(*stmt).execute(&pool).await?;
        }
        sqlx::query("ANALYZE products").execute(&pool).await?;
        println!("\n--- 索引配置 {} ---", cfg.name);

        for q in queries() {
            // 計畫證據（用 ANALYZE 取真實執行計畫）
            let plan_sql = format!("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {}", q.variants[0]);
            let plan: serde_json::Value = sqlx::query_scalar(sqlx::AssertSqlSafe(plan_sql))
                .fetch_one(&pool)
                .await?;
            let (plan_chain, gin_used) = summarize_plan(&plan);

            // 暖機
            for _ in 0..20 {
                let _ = sqlx::query(q.variants[0]).fetch_all(&pool).await?;
            }

            // 併發計時
            let per_worker = iterations / concurrency;
            let mut handles = Vec::new();
            for w in 0..concurrency {
                let p = pool.clone();
                let variants = q.variants.clone();
                handles.push(tokio::spawn(async move {
                    let mut lats = Vec::with_capacity(per_worker);
                    let mut rows = 0_i64;
                    for i in 0..per_worker {
                        let sql = variants[(w + i) % variants.len()];
                        let t = Instant::now();
                        let r = sqlx::query(sql).fetch_all(&p).await.unwrap();
                        lats.push(t.elapsed().as_micros() as u64);
                        rows = r.len() as i64;
                    }
                    (lats, rows)
                }));
            }

            let mut latencies = Vec::with_capacity(iterations);
            let mut rows_returned = 0_i64;
            for h in handles {
                let (l, r) = h.await?;
                latencies.extend(l);
                rows_returned = r;
            }
            latencies.sort_unstable();

            let m = Measurement {
                index_config: cfg.name.to_string(),
                query: q.name.to_string(),
                iterations: latencies.len(),
                concurrency,
                p50_ms: pct(&latencies, 0.50),
                p95_ms: pct(&latencies, 0.95),
                p99_ms: pct(&latencies, 0.99),
                max_ms: pct(&latencies, 1.0),
                rows_returned,
                plan_chain: plan_chain.clone(),
                gin_used,
                target_p95_under_100ms: pct(&latencies, 0.95) < 100.0,
            };
            println!(
                "  {:<26} p50={:>8.3} p95={:>8.3} p99={:>8.3} max={:>8.3} ms rows={:<6} gin={:<5} plan={}",
                m.query, m.p50_ms, m.p95_ms, m.p99_ms, m.max_ms, m.rows_returned, m.gin_used, plan_chain
            );
            all.push(m);
        }
    }

    std::fs::create_dir_all(&out_dir)?;
    let path = format!("{out_dir}/jsonb_bench_{rows}_rows.json");
    std::fs::write(&path, serde_json::to_string_pretty(&all)?)?;
    println!("\n結果已寫入 {path}");

    let total = all
        .iter()
        .filter(|m| m.query != "q9_list_offset_paging")
        .count();
    let ok = all
        .iter()
        .filter(|m| m.query != "q9_list_offset_paging" && m.target_p95_under_100ms)
        .count();
    println!("P95 < 100ms 達標情況（不計 q9 深頁 OFFSET 反例）：{ok}/{total} 組合達標");
    Ok(())
}

/// 由 EXPLAIN JSON 走訪計畫樹，回傳「節點鏈 + 是否用到 GIN 索引」。
fn summarize_plan(plan: &serde_json::Value) -> (String, bool) {
    fn walk(node: &serde_json::Value, chain: &mut Vec<String>, gin: &mut bool) {
        let node_type = node["Node Type"].as_str().unwrap_or("?");
        let mut label = node_type.to_string();
        if let Some(idx) = node["Index Name"].as_str() {
            label = format!("{node_type}[{idx}]");
            if idx.contains("gin") {
                *gin = true;
            }
        }
        if node_type == "Sort" {
            if let Some(k) = node["Sort Key"].as_array() {
                label = format!(
                    "Sort({})",
                    k.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
        }
        chain.push(label);
        if let Some(children) = node["Plans"].as_array() {
            if let Some(first) = children.first() {
                walk(first, chain, gin);
            }
        }
    }
    let mut chain = Vec::new();
    let mut gin = false;
    walk(&plan[0]["Plan"], &mut chain, &mut gin);
    let exec = plan[0]["Execution Time"]
        .as_str()
        .map(|s| s.to_string())
        .or_else(|| {
            plan[0]["Execution Time"]
                .as_f64()
                .map(|f| format!("{f:.3}"))
        })
        .unwrap_or_else(|| "?".into());
    (format!("{} exec={exec}ms", chain.join(" > ")), gin)
}
