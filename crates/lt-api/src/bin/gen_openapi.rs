//! `gen-openapi` — 由 Rust 路由與型別產出 OpenAPI 3.1 規格檔。
//!
//! 用法：`cargo run -p lt-api --bin gen-openapi -- openapi/openapi.json`
//! 無參數時預設寫入 `openapi/openapi.json`（相對 workspace 根執行）。

use std::path::PathBuf;

fn main() {
    let out: PathBuf = std::env::args()
        .nth(1)
        .unwrap_or_else(|| String::from("openapi/openapi.json"))
        .into();

    let spec = lt_api::openapi::build_openapi()
        .to_pretty_json()
        .expect("OpenAPI 文件必須可序列化");

    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).expect("建立輸出目錄失敗");
    }
    std::fs::write(&out, spec).expect("寫入 OpenAPI 規格檔失敗");
    println!("wrote {}", out.display());
}
