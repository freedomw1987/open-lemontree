//! # lt-api — Open LemonTree API 層骨架
//!
//! 承載 TECH-401 DoD-1（API 層）與 DoD-2（OpenAPI 3.1 自動生成），
//! 以及 M00-US-001 的 `/health`（AC-1）、初始化端點（AC-2）與首位管理員登入。
//!
//! - [`app`]：組裝 Axum Router（唯一入口 [`build_router_with`]）
//! - [`state`]：共享狀態（資料庫連線池、JWT 設定；`Debug` 已去敏）
//! - [`middleware`]：request-id 產生／傳遞（亦注入錯誤信封）
//! - [`error`]：領域錯誤 → HTTP 統一錯誤信封
//! - [`openapi`]：由路由與型別自動生成 OpenAPI 3.1（[`openapi::build_openapi`]）
//! - [`routes`]：端點（M01-foundation：health／meta／setup／auth）
//!
//! Axum 依賴只出現在本 crate（ADR-0001 §7 R1）：業務 Module 不得直接依賴 axum 型別。

pub mod app;
pub mod audit;
pub mod dispatcher;
pub mod error;
pub mod middleware;
pub mod openapi;
pub mod routes;
pub mod state;

pub use app::{build_router, build_router_with};
pub use lt_identity::{AuthContext, AuthProvider, ExternalAuthProviderStub};
pub use state::AppState;
