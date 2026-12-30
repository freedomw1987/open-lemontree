//! # lt-foundation — Open LemonTree M01-foundation
//!
//! 承載 `docs/backlog.md` → `M00-US-001`（單組織一鍵自託管與基礎系統初始化）：
//!
//! - [`config`]：必要環境變數驗證（**fail-fast**，缺項具名並以非零退出碼中止）— AC-4
//! - [`db`]：資料庫連線池、Migration 自動執行、連線健康量測 — AC-1
//! - [`setup`]：首次初始化（組織／首位超級管理員／首間門店／預設倉庫）與**防重入鎖定** — AC-2／AC-3
//! - [`auth`]：Argon2id 密碼雜湊與 JWT 簽發／驗證（僅供首位管理員登入，完整 RBAC 屬 M02-identity）
//!
//! 邊界（`docs/system-design.md` §4）：本 crate **不含**業務權限規則、主數據、AWS 資源。
//! 密碼一律以 Argon2id 雜湊儲存，明文永不落庫、永不寫入日誌。

pub mod auth;
pub mod config;
pub mod db;
pub mod setup;
