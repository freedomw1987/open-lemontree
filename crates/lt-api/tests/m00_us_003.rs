//! M00-US-003（M03-catalog）AC／DoD 探針：主數據、Custom Fields、軟刪除、事件與權限。

mod common;

use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use uuid::Uuid;

async fn setup_admin(db: &common::TestDb) -> String {
    let (status, body) = common::send_json(
        db.router(),
        common::post_json("/api/v1/setup", &common::setup_payload()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "setup: {body}");
    login(db.router(), "admin@lemon.test", "Str0ng-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn login(app: Router, email: &str, password: &str) -> Value {
    let (status, body) = common::send_json(
        app,
        common::post_json(
            "/api/v1/auth/login",
            &json!({ "email": email, "password": password }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {body}");
    body
}

async fn call(
    app: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let request = if let Some(body) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    common::send_json(app, request).await
}

fn product(sku: &str, barcode: &str, custom_fields: Value) -> Value {
    json!({
        "sku": sku,
        "barcode": barcode,
        "name": format!("商品 {sku}"),
        "price": "128.50",
        "currency": "HKD",
        "unit": "件",
        "custom_fields": custom_fields
    })
}

async fn create_product(db: &common::TestDb, token: &str, input: Value) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(token),
        Some(input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create product: {body}");
    body
}

async fn define_field(db: &common::TestDb, token: &str, input: Value) -> Value {
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/custom-fields",
        Some(token),
        Some(input),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "define field: {body}");
    body
}

async fn organization_id(db: &common::TestDb) -> Uuid {
    sqlx::query_scalar("select id from organizations order by created_at limit 1")
        .fetch_one(&db.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn m03_ac1_create_product_barcode_lookup_and_unique_conflicts() {
    // Given 已登入 Super Admin（具 product:write），When 建立完整商品
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let created = create_product(&db, &admin, product("SKU-001", "4890000000017", json!({}))).await;

    // Then 商品落 DB，條碼精準查詢取得同一商品，金額以十進位字串回傳
    assert_eq!(created["sku"], "SKU-001");
    assert_eq!(created["price"], "128.5000");
    assert_eq!(created["is_active"], true);
    let (status, found) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products/barcode/4890000000017",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["id"], created["id"]);

    // 重複 SKU／條碼均由資料庫唯一約束映射 409，並保留欄位級 details
    let (status, duplicate_sku) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(product("SKU-001", "4890000000024", json!({}))),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate_sku}");
    assert_eq!(duplicate_sku["code"], "CATALOG_SKU_CONFLICT");
    assert_eq!(duplicate_sku["details"][0]["field"], "sku");
    let (status, duplicate_barcode) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(product("SKU-002", "4890000000017", json!({}))),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate_barcode}");
    assert_eq!(duplicate_barcode["code"], "CATALOG_BARCODE_CONFLICT");
    assert_eq!(duplicate_barcode["details"][0]["field"], "barcode");

    // GET／PUT 補齊 CRUD，更新後同事務寫 product.updated 事件
    let id = created["id"].as_str().unwrap();
    let (status, fetched) = call(
        db.router(),
        "GET",
        &format!("/api/v1/catalog/products/{id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fetched}");
    let mut update = product("SKU-001", "4890000000017", json!({}));
    update["name"] = json!("更新後商品");
    update["is_active"] = json!(true);
    let (status, updated) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/catalog/products/{id}"),
        Some(&admin),
        Some(update),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["name"], "更新後商品");
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?q=更新後&barcode=4890000000017&page=1&page_size=1",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let events: Vec<(String, String)> = sqlx::query_as(
        "select event_type, payload->>'name' from outbox_events where payload->>'id' = $1 order by occurred_at, event_type",
    )
    .bind(id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        [
            ("product.created".into(), "商品 SKU-001".into()),
            ("product.updated".into(), "更新後商品".into())
        ]
    );
    db.teardown().await;
}

#[tokio::test]
async fn m03_ac1_barcode_lookup_is_under_200ms_with_10000_products() {
    // Given 10,000 筆商品與 barcode unique index
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let organization_id = organization_id(&db).await;
    sqlx::query(
        "insert into products (id, organization_id, sku, barcode, name, price, currency, unit) \
         select gen_random_uuid(), $1, 'SKU-' || lpad(g::text, 5, '0'), \
         (4890000000000::bigint + g)::text, '壓測商品 ' || g, 10.00, 'HKD', '件' \
         from generate_series(1, 10000) g",
    )
    .bind(organization_id)
    .execute(&db.pool)
    .await
    .unwrap();
    let index_unique: Option<bool> = sqlx::query_scalar(
        "select i.indisunique from pg_index i \
         join pg_class idx on idx.oid = i.indexrelid \
         join pg_namespace n on n.oid = idx.relnamespace \
         where n.nspname = current_schema() and idx.relname = 'products_organization_barcode_key'",
    )
    .fetch_optional(&db.pool)
    .await
    .unwrap();
    assert_eq!(index_unique, Some(true));
    let explain_sql = format!(
        "EXPLAIN (ANALYZE, COSTS OFF) {}",
        lt_catalog::repository::PRODUCT_BY_BARCODE_SQL
    );
    let plan_rows: Vec<String> = sqlx::query_scalar(lt_core::sql::audited_dynamic(explain_sql))
        .bind("4890000009999")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    let plan = plan_rows.join("\n");
    assert!(
        plan.contains("Index Scan using products_organization_barcode_key"),
        "條碼查詢必須使用複合 unique index：{plan}"
    );
    assert!(
        !plan.contains("Seq Scan on products"),
        "條碼查詢不可對 products Seq Scan：{plan}"
    );
    println!("M03_AC1_BARCODE_PLAN={}", plan.replace('\n', " | "));

    // When 以精準條碼查第 9,999 筆，Then 整個 HTTP handler 在 200ms 內完成
    let started = Instant::now();
    let (status, found) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products/barcode/4890000009999",
        Some(&admin),
        None,
    )
    .await;
    let elapsed = started.elapsed();
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["sku"], "SKU-09999");
    assert_eq!(found["organization_id"], organization_id.to_string());
    assert!(
        elapsed.as_millis() < 200,
        "條碼查詢實測 {:?}，必須 < 200ms",
        elapsed
    );
    println!("M03_AC1_BARCODE_LOOKUP_MS={}", elapsed.as_millis());
    db.teardown().await;
}

#[tokio::test]
async fn m03_ac2_dynamic_fields_labels_pos_display_and_exact_filtering() {
    // Given 商品與客戶 Schema：字串、枚舉預設值、filterable、showInPos
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    define_field(
        &db,
        &admin,
        json!({"entity":"product","key":"gia_cert_no","label":"GIA 證書編號","field_type":"string","required":true,"filterable":true,"showInPos":true,"sort_order":1}),
    )
    .await;
    define_field(
        &db,
        &admin,
        json!({"entity":"product","key":"metal","label":"金屬材質","field_type":"enum","enum_options":["18K","PT950"],"default_value":"18K","required":true,"filterable":true,"showInPos":false,"sort_order":2}),
    )
    .await;
    define_field(
        &db,
        &admin,
        json!({"entity":"client","key":"allergy_notes","label":"過敏紀錄","field_type":"string","required":false,"filterable":true,"showInPos":true}),
    )
    .await;

    // When 建立商品（省略有預設值的 metal）與客戶
    let first = create_product(
        &db,
        &admin,
        product(
            "GIA-001",
            "GIA-BAR-001",
            json!({"gia_cert_no":"GIA-24891022"}),
        ),
    )
    .await;
    let second = create_product(
        &db,
        &admin,
        product(
            "GIA-002",
            "GIA-BAR-002",
            json!({"gia_cert_no":"GIA-OTHER","metal":"PT950"}),
        ),
    )
    .await;

    // Then JSONB 保存原值，列表／POS 只顯示「中文名稱: 值」，POS 不含 showInPos=false
    assert_eq!(first["custom_fields"]["metal"], "18K");
    let displays = first["custom_field_displays"].as_array().unwrap();
    assert_eq!(displays[0]["text"], "GIA 證書編號: GIA-24891022");
    assert_eq!(displays[1]["text"], "金屬材質: 18K");
    assert!(!displays[0]["text"]
        .as_str()
        .unwrap()
        .contains("gia_cert_no:"));
    let pos = first["pos_custom_field_displays"].as_array().unwrap();
    assert_eq!(pos.len(), 1);
    assert_eq!(pos[0]["text"], "GIA 證書編號: GIA-24891022");
    assert_eq!(second["custom_fields"]["metal"], "PT950");
    let mut second_update = product(
        "GIA-002",
        "GIA-BAR-002",
        json!({"gia_cert_no":"GIA-UPDATED","metal":"18K"}),
    );
    second_update["is_active"] = json!(true);
    let (status, updated_second) = call(
        db.router(),
        "PUT",
        &format!(
            "/api/v1/catalog/products/{}",
            second["id"].as_str().unwrap()
        ),
        Some(&admin),
        Some(second_update),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated_second}");
    assert_eq!(updated_second["custom_fields"]["metal"], "18K");
    assert_eq!(
        updated_second["custom_field_displays"][0]["text"],
        "GIA 證書編號: GIA-UPDATED"
    );

    // filterable 精準集合斷言：命中項存在，非命中項絕不存在
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?filter_key=gia_cert_no&filter_value=GIA-24891022&page=1&page_size=10",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 1);
    let ids: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [first["id"].as_str().unwrap()]);
    assert!(!ids.contains(&second["id"].as_str().unwrap()));

    let (status, client) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/clients",
        Some(&admin),
        Some(json!({"code":"C001","name":"陳小姐","contact_name":"陳小姐","phone":"91234567","email":"client@lemon.test","address":"香港","custom_fields":{"allergy_notes":"青霉素"}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{client}");
    assert_eq!(
        client["custom_field_displays"][0]["text"],
        "過敏紀錄: 青霉素"
    );
    assert_eq!(
        client["pos_custom_field_displays"][0]["text"],
        "過敏紀錄: 青霉素"
    );
    db.teardown().await;
}

#[tokio::test]
async fn m03_ac3_missing_required_field_returns_422_with_named_detail() {
    // Given gia_cert_no 是已啟用必填字串
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    define_field(
        &db,
        &admin,
        json!({"entity":"product","key":"gia_cert_no","label":"GIA 證書編號","field_type":"string","required":true,"filterable":false,"showInPos":false}),
    )
    .await;

    // When 缺必填，Then 422、指出完整欄位名與原因，且零資料寫入
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&admin),
        Some(product("MISSING-001", "MISSING-BAR-001", json!({}))),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["code"], "VALIDATION_ERROR");
    assert_eq!(body["details"][0]["field"], "custom_fields.gia_cert_no");
    assert!(body["details"][0]["message"]
        .as_str()
        .unwrap()
        .contains("必填"));
    let count: i64 = sqlx::query_scalar("select count(*) from products")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    db.teardown().await;
}

#[tokio::test]
async fn m03_ac3_rejects_wrong_number_boolean_date_enum_and_unknown_keys() {
    // Given 五種型別 Schema
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    for (key, field_type) in [
        ("weight", "number"),
        ("is_gift", "boolean"),
        ("certified_on", "date"),
        ("grade", "enum"),
    ] {
        define_field(
            &db,
            &admin,
            json!({"entity":"product","key":key,"label":format!("欄位 {key}"),"field_type":field_type,"enum_options":if field_type == "enum" {json!(["A","B"])} else {json!([])},"required":false,"filterable":false,"showInPos":false}),
        )
        .await;
    }

    // When 各送出非法型別／非法日期／枚舉外值／未知 key，Then 全部 422 且逐欄指出原因
    for (index, (key, value, reason)) in [
        ("weight", json!("12.5"), "數值"),
        ("is_gift", json!("true"), "布林"),
        ("certified_on", json!("2026-02-30"), "日期"),
        ("grade", json!("C"), "枚舉"),
        ("unregistered", json!("value"), "未註冊"),
    ]
    .into_iter()
    .enumerate()
    {
        let (status, body) = call(
            db.router(),
            "POST",
            "/api/v1/catalog/products",
            Some(&admin),
            Some(product(
                &format!("BAD-{index}"),
                &format!("BAD-BAR-{index}"),
                json!({key:value}),
            )),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{key}: {body}");
        assert_eq!(body["details"][0]["field"], format!("custom_fields.{key}"));
        assert!(
            body["details"][0]["message"]
                .as_str()
                .unwrap()
                .contains(reason),
            "{key} 應指出{reason}原因：{body}"
        );
    }
    let count: i64 = sqlx::query_scalar("select count(*) from products")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let valid = create_product(
        &db,
        &admin,
        product(
            "VALID-TYPES",
            "VALID-TYPES-BAR",
            json!({"weight":12.5,"is_gift":true,"certified_on":"2026-02-28","grade":"A"}),
        ),
    )
    .await;
    assert_eq!(valid["custom_fields"]["weight"], 12.5);
    assert_eq!(valid["custom_fields"]["is_gift"], true);
    assert_eq!(valid["custom_fields"]["certified_on"], "2026-02-28");
    assert_eq!(valid["custom_fields"]["grade"], "A");
    db.teardown().await;
}

#[tokio::test]
async fn m03_ac4_client_soft_delete_preserves_historical_order_trace() {
    // Given 客戶已有歷史銷售訂單關聯與當時聯絡資料
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (status, client) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/clients",
        Some(&admin),
        Some(json!({"code":"C-HISTORY","name":"歷史客戶","contact_name":"陳大文","phone":"23456789","email":"history@lemon.test","address":"中環","custom_fields":{}})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{client}");
    let client_id = client["id"].as_str().unwrap();
    let (status, updated) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/catalog/clients/{client_id}"),
        Some(&admin),
        Some(json!({"code":"C-HISTORY","name":"歷史客戶","contact_name":"陳大文","phone":"23456789","email":"history@lemon.test","address":"中環更新地址","custom_fields":{},"is_active":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (status, fetched) = call(
        db.router(),
        "GET",
        &format!("/api/v1/catalog/clients/{client_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fetched}");
    assert_eq!(fetched["address"], "中環更新地址");
    sqlx::query(
        "create table historical_sales_orders (id uuid primary key, client_id uuid not null references clients(id) on delete restrict, client_name text not null, client_phone text not null)",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("insert into historical_sales_orders values ($1, $2, $3, $4)")
        .bind(Uuid::new_v4())
        .bind(Uuid::parse_str(client_id).unwrap())
        .bind("歷史客戶")
        .bind("23456789")
        .execute(&db.pool)
        .await
        .unwrap();

    // When 執行 DELETE，Then 只停用、不物理刪除，預設列表隱藏但 inactive 可查
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/catalog/clients/{client_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, active_page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/clients?page=1&page_size=100",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(active_page["total"], 0);
    let (status, inactive_page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/clients?status=inactive&page=1&page_size=100",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{inactive_page}");
    assert_eq!(inactive_page["total"], 1);
    assert_eq!(inactive_page["items"][0]["is_active"], false);
    let (status, all_page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/clients?status=all&page=1&page_size=100",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{all_page}");
    assert_eq!(all_page["total"], 1, "status=all 必須包含已停用客戶");

    let trace: (String, String, String, String, bool) = sqlx::query_as(
        "select h.client_name, h.client_phone, c.name, c.phone, c.is_active from historical_sales_orders h join clients c on c.id = h.client_id where c.id = $1",
    )
    .bind(Uuid::parse_str(client_id).unwrap())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        trace,
        (
            "歷史客戶".into(),
            "23456789".into(),
            "歷史客戶".into(),
            "23456789".into(),
            false
        )
    );
    let event: Option<(String, String)> = sqlx::query_as(
        "select event_type, schema_version from outbox_events where event_type = 'client.deactivated' and payload->>'id' = $1",
    )
    .bind(client_id)
    .fetch_optional(&db.pool)
    .await
    .unwrap();
    assert_eq!(event, Some(("client.deactivated".into(), "1.0".into())));
    let event_types: Vec<String> = sqlx::query_scalar(
        "select event_type from outbox_events where payload->>'id' = $1 order by sequence",
    )
    .bind(client_id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        event_types,
        ["client.created", "client.updated", "client.deactivated"]
    );
    db.teardown().await;
}

#[tokio::test]
async fn m03_dod_custom_field_schema_crud_indexes_and_outbox_events() {
    // Given number／date filterable Schema，When 完整 Create/List/Get/Update/Delete
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let field = define_field(
        &db,
        &admin,
        json!({"entity":"product","key":"weight","label":"重量","field_type":"number","default_value":1.5,"required":false,"filterable":true,"showInPos":true,"sort_order":3}),
    )
    .await;
    let id = field["id"].as_str().unwrap();
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/custom-fields?entity=product&q=重量&page=1&page_size=10",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["showInPos"], true);
    let (status, fetched) = call(
        db.router(),
        "GET",
        &format!("/api/v1/catalog/custom-fields/{id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fetched}");
    let (status, updated) = call(
        db.router(),
        "PUT",
        &format!("/api/v1/catalog/custom-fields/{id}"),
        Some(&admin),
        Some(json!({"entity":"product","key":"weight","label":"重量（卡）","field_type":"number","default_value":2,"required":true,"filterable":true,"showInPos":false,"enabled":true,"sort_order":4})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["label"], "重量（卡）");

    // number filterable 對產品與客戶表各自產生 btree 運算式索引（本例產品實體只需產品索引）
    let index_count: i64 = sqlx::query_scalar(
        "select count(*) from pg_index i \
         join pg_class idx on idx.oid = i.indexrelid \
         join pg_namespace n on n.oid = idx.relnamespace \
         join pg_class tbl on tbl.oid = i.indrelid \
         join pg_am am on am.oid = idx.relam \
         where n.nspname = current_schema() and tbl.relname = 'products' \
         and am.amname = 'btree' \
         and pg_get_expr(i.indexprs, i.indrelid) ilike '%custom_fields%weight%numeric%'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        index_count, 1,
        "number filterable 必須自動建立 btree 運算式索引"
    );
    let gin_index: Option<String> = sqlx::query_scalar(
        "select am.amname from pg_index i \
         join pg_class idx on idx.oid = i.indexrelid \
         join pg_namespace n on n.oid = idx.relnamespace \
         join pg_am am on am.oid = idx.relam \
         where n.nspname = current_schema() and idx.relname = 'products_custom_fields_gin'",
    )
    .fetch_optional(&db.pool)
    .await
    .unwrap();
    assert_eq!(gin_index.as_deref(), Some("gin"));
    let weighted = create_product(
        &db,
        &admin,
        product("WEIGHT-001", "WEIGHT-BAR-001", json!({})),
    )
    .await;
    assert_eq!(weighted["custom_fields"]["weight"], 2);
    let (status, filtered) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?filter_key=weight&filter_value=2&page=1&page_size=10",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    assert_eq!(filtered["total"], 1);
    assert_eq!(filtered["items"][0]["id"], weighted["id"]);

    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/catalog/custom-fields/{id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let enabled: bool =
        sqlx::query_scalar("select enabled from custom_field_definitions where id = $1")
            .bind(Uuid::parse_str(id).unwrap())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(!enabled, "刪除 Schema 採停用以保留歷史欄位 label");
    let events: Vec<(String, String, String)> = sqlx::query_as(
        "select event_type, schema_version, payload->>'action' from outbox_events where event_type in ('custom_field.created', 'custom_field.updated', 'custom_field.disabled') and payload->>'id' = $1 order by sequence",
    )
    .bind(id)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 3);
    assert!(events.iter().all(|(_, version, _)| version == "1.0"));
    assert_eq!(events[0].0, "custom_field.created");
    assert_eq!(events[1].0, "custom_field.updated");
    assert_eq!(events[2].0, "custom_field.disabled");
    assert_eq!(events[0].2, "created");
    assert_eq!(events[1].2, "updated");
    assert_eq!(events[2].2, "disabled");
    db.teardown().await;
}

#[tokio::test]
async fn m03_dod_product_soft_delete_list_filter_and_event() {
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let created = create_product(&db, &admin, product("SOFT-001", "SOFT-BAR-001", json!({}))).await;
    let id = created["id"].as_str().unwrap();
    let (status, _) = call(
        db.router(),
        "DELETE",
        &format!("/api/v1/catalog/products/{id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let row: Option<(bool, bool)> =
        sqlx::query_as("select is_active, deactivated_at is not null from products where id = $1")
            .bind(Uuid::parse_str(id).unwrap())
            .fetch_optional(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, Some((false, true)));
    let (status, page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?status=inactive&q=SOFT-001&page=1&page_size=10",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 1);
    let (status, default_page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?page=1&page_size=10",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{default_page}");
    assert_eq!(default_page["total"], 0, "未指定 status 時只回 active");
    let (status, all_page) = call(
        db.router(),
        "GET",
        "/api/v1/catalog/products?status=all&page=1&page_size=10",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{all_page}");
    assert_eq!(all_page["total"], 1, "status=all 必須包含已停用商品");
    let event_count: i64 = sqlx::query_scalar("select count(*) from outbox_events where event_type = 'product.deactivated' and payload->>'id' = $1")
        .bind(id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(event_count, 1);
    db.teardown().await;
}

#[tokio::test]
async fn m03_dod_database_unique_indexes_reject_concurrent_duplicates() {
    // Given 已初始化組織；When 兩個交易同時直接插入同 SKU，Then DB 自己擋一筆
    let db = common::TestDb::new().await;
    let _admin = setup_admin(&db).await;
    let organization_id = organization_id(&db).await;
    let first = sqlx::query("insert into products (id, organization_id, sku, barcode, name, price, currency, unit) values ($1, $2, 'RACE-SKU', 'RACE-BAR-1', '甲', 1, 'HKD', '件')")
        .bind(Uuid::new_v4())
        .bind(organization_id)
        .execute(&db.pool);
    let second = sqlx::query("insert into products (id, organization_id, sku, barcode, name, price, currency, unit) values ($1, $2, 'RACE-SKU', 'RACE-BAR-2', '乙', 1, 'HKD', '件')")
        .bind(Uuid::new_v4())
        .bind(organization_id)
        .execute(&db.pool);
    let (first, second) = tokio::join!(first, second);
    assert_ne!(first.is_ok(), second.is_ok(), "同 SKU 必須只有一筆成功");
    let duplicate = first.err().or_else(|| second.err()).unwrap();
    assert_eq!(
        duplicate.as_database_error().unwrap().code().as_deref(),
        Some("23505")
    );

    // barcode 亦同樣由 unique index 擋併發，不是 application 先查後寫
    let first = sqlx::query("insert into products (id, organization_id, sku, barcode, name, price, currency, unit) values ($1, $2, 'RACE-SKU-2', 'RACE-BAR-SAME', '甲', 1, 'HKD', '件')")
        .bind(Uuid::new_v4())
        .bind(organization_id)
        .execute(&db.pool);
    let second = sqlx::query("insert into products (id, organization_id, sku, barcode, name, price, currency, unit) values ($1, $2, 'RACE-SKU-3', 'RACE-BAR-SAME', '乙', 1, 'HKD', '件')")
        .bind(Uuid::new_v4())
        .bind(organization_id)
        .execute(&db.pool);
    let (first, second) = tokio::join!(first, second);
    assert_ne!(first.is_ok(), second.is_ok(), "同 barcode 必須只有一筆成功");
    let count: i64 = sqlx::query_scalar("select count(*) from products")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 2);
    db.teardown().await;
}

#[tokio::test]
async fn m03_dod_permission_denial_returns_403_with_zero_data_change() {
    // Given 員工只有 product:read，沒有 product:write
    let db = common::TestDb::new().await;
    let admin = setup_admin(&db).await;
    let (status, role) = call(
        db.router(),
        "POST",
        "/api/v1/identity/roles",
        Some(&admin),
        Some(json!({"name":"商品瀏覽員","description":"唯讀","permissions":["product:read"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{role}");
    let ids: (Uuid, Uuid) = sqlx::query_as(
        "select s.id, w.id from stores s join warehouses w on w.store_id = s.id limit 1",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (status, _) = call(
        db.router(),
        "POST",
        "/api/v1/identity/employees",
        Some(&admin),
        Some(json!({"name":"瀏覽員","email":"viewer@lemon.test","password":"Viewer-Passw0rd!2026","role_id":role["id"],"store_ids":[ids.0],"warehouse_ids":[ids.1]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let token = login(db.router(), "viewer@lemon.test", "Viewer-Passw0rd!2026").await["token"]
        .as_str()
        .unwrap()
        .to_string();

    // When 越權建立，Then 403 且 products/outbox 都零變更；未登入讀取亦 401
    let (status, body) = call(
        db.router(),
        "POST",
        "/api/v1/catalog/products",
        Some(&token),
        Some(product("DENIED-001", "DENIED-BAR-001", json!({}))),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["code"], "AUTH_SCOPE_DENIED");
    let counts: (i64, i64) = sqlx::query_as(
        "select (select count(*) from products), (select count(*) from outbox_events)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(counts, (0, 0));
    let (status, _) = call(db.router(), "GET", "/api/v1/catalog/products", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    db.teardown().await;
}

#[test]
fn m03_dod_catalog_route_permissions_are_central_m03_subset() {
    let catalog_permissions = lt_identity::permissions::catalog()
        .into_iter()
        .find(|group| group.module == "M03")
        .expect("必須有 M03 權限群組")
        .permissions
        .into_iter()
        .map(|permission| permission.code)
        .collect::<std::collections::HashSet<_>>();
    let routes = lt_api::middleware::PROTECTED_ROUTES
        .iter()
        .filter(|route| route.path.starts_with("/api/v1/catalog/"))
        .collect::<Vec<_>>();
    assert_eq!(
        routes.len(),
        18,
        "M03 既有 16 條 + M07 兩條 custom-fields merge patch"
    );
    for route in routes {
        let permission = route.permission.expect("catalog route 必須有權限碼");
        assert!(
            catalog_permissions.contains(permission),
            "{} {} 嘅 {permission} 唔屬中央 M03 權限集合",
            route.method,
            route.path
        );
    }
}

#[test]
fn m03_dod_openapi_operations_have_security_and_matching_permissions() {
    let spec = serde_json::to_value(lt_api::openapi::build_openapi()).unwrap();
    for (path, method, permission) in [
        ("/api/v1/catalog/products", "get", "product:read"),
        ("/api/v1/catalog/products", "post", "product:write"),
        ("/api/v1/catalog/products/{id}", "get", "product:read"),
        ("/api/v1/catalog/products/{id}", "put", "product:write"),
        ("/api/v1/catalog/products/{id}", "delete", "product:write"),
        (
            "/api/v1/catalog/products/barcode/{barcode}",
            "get",
            "product:read",
        ),
        ("/api/v1/catalog/clients", "get", "client:read"),
        ("/api/v1/catalog/clients", "post", "client:write"),
        ("/api/v1/catalog/clients/{id}", "get", "client:read"),
        ("/api/v1/catalog/clients/{id}", "put", "client:write"),
        ("/api/v1/catalog/clients/{id}", "delete", "client:write"),
        ("/api/v1/catalog/custom-fields", "get", "custom_field:read"),
        (
            "/api/v1/catalog/custom-fields",
            "post",
            "custom_field:write",
        ),
        (
            "/api/v1/catalog/custom-fields/{id}",
            "get",
            "custom_field:read",
        ),
        (
            "/api/v1/catalog/custom-fields/{id}",
            "put",
            "custom_field:write",
        ),
        (
            "/api/v1/catalog/custom-fields/{id}",
            "delete",
            "custom_field:write",
        ),
    ] {
        let operation = &spec["paths"][path][method];
        assert!(
            operation.is_object(),
            "缺 OpenAPI operation: {method} {path}"
        );
        assert!(
            operation["security"][0]["bearerAuth"].is_array(),
            "{path} 缺 Bearer security"
        );
        assert_eq!(operation["x-permission"], permission, "{path} 權限碼漂移");
    }
}
