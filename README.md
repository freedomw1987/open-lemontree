# Open LemonTree

單組織多門店、可自託管的開源 ERP 核心（Rust API ＋ PostgreSQL ＋ React 前端）。
本 README 覆蓋 **M01-foundation／M00-US-001**：Docker Compose 一鍵起機與首次系統初始化。

---

## 5 分鐘自託管快速啟動

### 前置需求

| 項目 | 要求 |
| --- | --- |
| Docker | 24+（含 Docker Compose v2，`docker compose version` 可查） |
| 連接埠 | `8080`（Rust API）、`8081`（Web 前端）、`5433`（PostgreSQL，**只綁定 127.0.0.1**） |
| 網絡 | 首次建置需下載 Rust crate 與 npm 套件（**一次性**） |

### 步驟

```bash
# 1. 準備環境變數（.env 不會被提交）
cp .env.example .env

# 2. 產生 JWT 密鑰並填入 .env 的 LT_JWT_SECRET；同時設定 POSTGRES_PASSWORD
openssl rand -hex 32

# 3. 啟動（第一次會建置映像；之後啟動只需數十秒）
docker compose up -d --build

# 4. 確認三個服務都進入 healthy
docker compose ps
```

> **首次建置 vs 之後啟動**：`docker compose up -d --build` 第一次需編譯 Rust release
> 二進位與前端靜態檔（視機器而定，約 5–15 分鐘）。映像建好之後，
> `docker compose up -d` 由啟動到三個服務 healthy 只需數十秒（遠低於 5 分鐘目標）。
> 官方預建映像（`docker compose pull`）屬後續 story（TECH-402／M00-US-009）。

### 開啟介面

| 網址 | 用途 |
| --- | --- |
| <http://localhost:8081> | Web 管理後台（首次進入即為**系統初始化精靈**） |
| <http://localhost:8081/docs> | Swagger UI（API 文件，經 nginx 代理） |
| <http://localhost:8080/health> | 健康檢查（回 200 且 `database.status = "ok"`） |
| <http://localhost:8080/api-docs/openapi.json> | OpenAPI 3.1 規格 |

### 首次初始化（只可執行一次）

於 <http://localhost:8081> 的初始化精靈填入：

1. **公司名稱**與基準幣種（預設 `HKD`）
2. **首位超級管理員**姓名、Email、密碼（≥ 12 字元，以 Argon2id 雜湊儲存）
3. **首間門店**名稱與編號（預設 `S01`）
4. **首個預設倉庫**名稱與編號（預設 `WH01`）

送出後系統會自動登入並進入後台。初始化端點隨即**永久鎖定**：
再次呼叫 `POST /api/v1/setup` 一律回 `403 SETUP_ALREADY_COMPLETED`。

---

## 環境變數

| 變數 | 必要 | 預設 | 說明 |
| --- | --- | --- | --- |
| `POSTGRES_PASSWORD` | ✅ | — | PostgreSQL 密碼（compose 必要） |
| `LT_JWT_SECRET` | ✅ | — | JWT 簽名密鑰，**≥ 32 字元**；佔位值會被拒絕 |
| `DATABASE_URL` | ✅ | 由 compose 組出 | PostgreSQL 連線字串（`postgres://…`） |
| `POSTGRES_USER` / `POSTGRES_DB` | | `lemon` | 資料庫帳號／庫名 |
| `API_HOST_PORT` / `WEB_HOST_PORT` | | `8080` / `8081` | 對外連接埠（8080 被佔用時可改） |
| `POSTGRES_HOST_PORT` | | `5433` | 資料庫埠（只綁定 127.0.0.1） |
| `LT_BIND_ADDR` | | `0.0.0.0:8080` | API 容器內綁定位址 |
| `LT_JWT_TTL_SECONDS` | | `86400` | 登入有效期（秒） |
| `LT_LOG_FORMAT` / `RUST_LOG` | | `json` / `info` | 日誌格式與級別 |

**Fail-fast（AC-4）**：必要變數缺失或格式錯誤時，API 會在啟動階段
**逐項點名**問題並以退出碼 `78`（`EX_CONFIG`）中止，不會進入半啟動狀態：

```bash
$ docker compose up -d && docker compose logs api
  ✗ 缺少必要環境變數 DATABASE_URL；請於 .env 設定（可參考 .env.example）後重新啟動
  ✗ 環境變數 LT_JWT_SECRET 格式錯誤：長度必須 ≥ 32 字元（目前 12）；可用 `openssl rand -hex 32` 產生
啟動中止：環境設定驗證失敗，共 2 項（退出碼 78）。請對照 .env.example 補齊後重新啟動。
```

---

## 常用維運指令

```bash
docker compose ps                      # 服務狀態（應為 healthy）
docker compose logs -f api             # API 日誌（JSON 結構化）
docker compose restart                 # 重啟（資料保留、migration 不重跑）
docker compose down                    # 停止（保留 volume）
docker compose down -v                 # 停止並清除資料（含資料庫）

# 連進資料庫
docker compose exec postgres psql -U lemon -d lemon
```

---

## 開發

```bash
# 後端（API 於 8080；需要本機 PostgreSQL 或 compose 的 postgres）
docker compose up -d postgres
export DATABASE_URL=postgres://lemon:<POSTGRES_PASSWORD>@127.0.0.1:5433/lemon
export LT_JWT_SECRET=$(openssl rand -hex 32)
cargo run -p lt-api --bin lt-server

# 前端（Vite dev server，代理 /api 與 /health 到 API）
cd web-admin && npm ci && npm run dev
```

### 測試

```bash
# 需要真 PostgreSQL（M00-US-001 的初始化／鎖定／登入整合測試）
docker compose up -d postgres
export TEST_DATABASE_URL=postgres://lemon:<POSTGRES_PASSWORD>@127.0.0.1:5433/lemon

cargo test --workspace      # 全部測試（含整合測試）
bash scripts/ci-local.sh    # 與 CI rust job 等價
```

---

## 專案結構

| 路徑 | 內容 |
| --- | --- |
| `crates/lt-core` | 統一錯誤信封、request-id、結構化日誌、SQLx 安全查詢入口 |
| `crates/lt-foundation` | 設定驗證、資料庫與 migration、首次初始化鎖定、認證基座 |
| `crates/lt-api` | Axum 路由（`/health`、`/api/v1/setup*`、`/api/v1/auth/*`）、OpenAPI 3.1 |
| `crates/lt-events` / `crates/lt-enterprise` | 事件信封與 EE 擴展邊界（後續 Module） |
| `web-admin/` | React 19 ＋ TypeScript ＋ Vite ＋ Tailwind 管理後台 |
| `docker/`、`docker-compose.yml` | 自託管編排 |
| `docs/` | 需求、Backlog、AC、系統設計（唯讀參考） |

## 目前範圍與後續

M00-US-001 只做到「5 分鐘起機 ＋ 首次初始化 ＋ 首位管理員登入」。
以下**尚未**包含（屬後續 story）：

- 完整 RBAC 角色矩陣、員工帳號、門店／倉庫 Scope（`M00-US-002`）
- 商品目錄、倉存帳本、POS、會計、插件與 EE 功能
- AWS CDK 生產部署範本（`M00-US-009`）
