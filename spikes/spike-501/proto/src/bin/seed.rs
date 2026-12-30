//! 產生壓測資料：N 個商品（含 JSONB Custom Fields）與 Custom Fields Schema 定義。
//!
//! 用法：cargo run --release --bin seed -- 10000

use anyhow::Result;
use rand::{rngs::StdRng, Rng, SeedableRng};
use rust_decimal::Decimal;
use serde_json::json;
use spike501_proto::pool;
use std::str::FromStr;

const STONES: [&str; 5] = ["diamond", "ruby", "jade", "gold", "pearl"];

#[tokio::main]
async fn main() -> Result<()> {
    let n: i64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000);
    let pool = pool(8).await?;

    // ---- Custom Fields Schema（M00-US-003 AC-2 的 5 種型別 + filterable + showInPos + 中文 label）----
    sqlx::query("DELETE FROM custom_field_defs")
        .execute(&pool)
        .await?;
    struct FieldDef {
        entity: &'static str,
        key: &'static str,
        label: &'static str,
        field_type: &'static str,
        enum_options: Option<serde_json::Value>,
        is_required: bool,
        filterable: bool,
        show_in_pos: bool,
    }
    let defs = vec![
        FieldDef {
            entity: "product",
            key: "gia_cert_no",
            label: "GIA 證書編號",
            field_type: "string",
            enum_options: None,
            is_required: false,
            filterable: true,
            show_in_pos: true,
        },
        FieldDef {
            entity: "product",
            key: "stone_type",
            label: "寶石類型",
            field_type: "enum",
            enum_options: Some(json!(["diamond", "ruby", "jade", "gold", "pearl"])),
            is_required: false,
            filterable: true,
            show_in_pos: true,
        },
        FieldDef {
            entity: "product",
            key: "gold_weight_g",
            label: "金重（克）",
            field_type: "number",
            enum_options: None,
            is_required: false,
            filterable: true,
            show_in_pos: false,
        },
        FieldDef {
            entity: "product",
            key: "is_certified",
            label: "已認證",
            field_type: "boolean",
            enum_options: None,
            is_required: false,
            filterable: true,
            show_in_pos: true,
        },
        FieldDef {
            entity: "product",
            key: "expiry_date",
            label: "到期日",
            field_type: "date",
            enum_options: None,
            is_required: false,
            filterable: false,
            show_in_pos: false,
        },
        FieldDef {
            entity: "client",
            key: "allergy_notes",
            label: "過敏史",
            field_type: "string",
            enum_options: None,
            is_required: false,
            filterable: false,
            show_in_pos: true,
        },
    ];
    for d in defs {
        sqlx::query(
            "INSERT INTO custom_field_defs
               (entity, key, label, field_type, enum_options, is_required, filterable, show_in_pos)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(d.entity)
        .bind(d.key)
        .bind(d.label)
        .bind(d.field_type)
        .bind(d.enum_options)
        .bind(d.is_required)
        .bind(d.filterable)
        .bind(d.show_in_pos)
        .execute(&pool)
        .await?;
    }

    // ---- 商品 ----
    sqlx::query("TRUNCATE products RESTART IDENTITY")
        .execute(&pool)
        .await?;

    let mut rng = StdRng::seed_from_u64(501_501);
    let batch = 1_000_i64;
    let mut inserted = 0_i64;
    while inserted < n {
        let take = std::cmp::min(batch, n - inserted);
        let mut rows = Vec::with_capacity(take as usize);
        for i in 0..take {
            let id = inserted + i + 1;
            let stone = STONES[rng.gen_range(0..STONES.len())];
            let certified: bool = rng.gen_bool(0.6);
            let weight = (rng.gen_range(50..5000) as f64) / 100.0;
            let cf = json!({
                "stone_type": stone,
                "gold_weight_g": weight,
                "is_certified": certified,
                "gia_cert_no": if certified { format!("GIA-{:08}", rng.gen_range(10_000_000u64..99_999_999)) } else { "".to_string() },
                "expiry_date": format!("20{:02}-{:02}-{:02}", rng.gen_range(26..30), rng.gen_range(1..13), rng.gen_range(1..29)),
            });
            rows.push((
                format!("SKU-{id:08}"),
                format!("BAR{:013}", 1_000_000_000_000u64 + id as u64),
                format!("{stone} 商品 {id}"),
                Decimal::from_str(&((rng.gen_range(1000..900_000) as f64) / 100.0).to_string())
                    .unwrap(),
                cf,
            ));
        }
        let mut qb = sqlx::QueryBuilder::new(
            "INSERT INTO products (sku, barcode, name, price, unit, custom_fields) ",
        );
        qb.push_values(rows, |mut b, (sku, barcode, name, price, cf)| {
            b.push_bind(sku)
                .push_bind(barcode)
                .push_bind(name)
                .push_bind(price)
                .push_bind("pcs")
                .push_bind(cf);
        });
        qb.build().execute(&pool).await?;
        inserted += take;
    }

    sqlx::query("ANALYZE products").execute(&pool).await?;

    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products")
        .fetch_one(&pool)
        .await?;
    println!("seeded products = {count}");
    Ok(())
}
