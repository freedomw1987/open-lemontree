# 5 分鐘 Docker 自託管指南

本指南只使用 repo 現有的三個 Compose service：`postgres`、`api`、`web`。完成後可進入 Web Admin，建立組織、首位超級管理員、首間門店與預設倉庫。

> **時間口徑**：「5 分鐘」指映像已建置後，由啟動到三個服務 healthy 的目標。首次 `docker compose up -d --build` 要編譯 Rust release 及前端，README 所列時間約 **5–15 分鐘**，視機器與網絡而定；目前沒有官方預建映像，因此不應把首次 build 當成必定 5 分鐘完成。

## 1. 前置需求

- Git、Docker 24+（含 Compose v2）、`curl`、OpenSSL。
- 可用連接埠：API `8080`、Web `8081`、PostgreSQL `127.0.0.1:5433`。
- 首次建置需要下載 Docker base images、Rust crates 與 npm packages。

檢查本機工具：

```bash
git --version
docker --version
docker compose version
openssl version
curl --version
```

## 2. 取得程式與設定秘密

```bash
git clone https://github.com/freedomw1987/open-lemontree.git
cd open-lemontree
cp .env.example .env
```

分別執行以下兩條指令產生**不同**秘密：

```bash
openssl rand -hex 24   # 輸出填入 POSTGRES_PASSWORD（48 個 hex 字元）
openssl rand -hex 32   # 輸出填入 LT_JWT_SECRET（64 個 hex 字元）
```

資料庫密碼使用 hex 是因為 Compose 會把密碼原樣插入 `DATABASE_URL`；base64 字母表含 `/` 與 `+`，其中 `/` 會破壞 URL authority 並令解析失敗。hex 只含 `0-9a-f`，不需要 URL-encode。

用文字編輯器開啟 `.env`，至少替換這兩行；不要沿用 `.env.example` 的佔位值：

```dotenv
POSTGRES_PASSWORD=<貼上 openssl rand -hex 24 的輸出>
LT_JWT_SECRET=<貼上 openssl rand -hex 32 的輸出>
```

`.env` 已在 `.gitignore`，不要提交、分享或貼到 issue。其餘預設可保持不變：`POSTGRES_USER=lemon`、`POSTGRES_DB=lemon`、`API_HOST_PORT=8080`、`WEB_HOST_PORT=8081`、`POSTGRES_HOST_PORT=5433`。完整定義見 [.env.example](../.env.example)。

## 3. 啟動與檢查三個服務

首次建置並啟動：

```bash
docker compose up -d --build
docker compose ps
```

之後重啟或套用 port 設定，不需每次重新 build：

```bash
docker compose up -d
docker compose ps
```

等待 `postgres`、`api`、`web` 三個服務都顯示 `healthy`。Compose 的依賴次序是 PostgreSQL healthy → API healthy → Web healthy；API 啟動時會自動套用內嵌 migration，重複啟動不會把 migration 當全新資料初始化。

再驗證 API：

```bash
curl -fsS http://localhost:8080/health
```

HTTP 必須是 200，JSON 內 `database.status` 應為 `"ok"`。如 curl 失敗，先看下方疑難排解，不要直接重新初始化或刪除 volume。

## 4. 開啟介面與首次初始化

| 入口 | 用途 |
| --- | --- |
| <http://localhost:8081> | Web Admin；未初始化時顯示初始化精靈 |
| <http://localhost:8080/health> | API／資料庫健康檢查 |
| <http://localhost:8081/docs> | 經 Web nginx 代理的 Swagger UI |
| <http://localhost:8080/api-docs/openapi.json> | OpenAPI 3.1 JSON |

在 `http://localhost:8081` 填寫：

1. **公司名稱**及基準幣種（預設 `HKD`，須為三個大寫英文字母）。
2. **首位超級管理員**姓名、Email 與密碼（至少 12 字元；以 Argon2id 雜湊儲存）。
3. **首間門店**名稱及編號（預設 `S01`）。
4. **首個預設倉庫**名稱及編號（預設 `WH01`）。

按「完成初始化並登入後台」。前端會呼叫 `POST /api/v1/setup`，再以剛建立的管理員帳密登入。此流程只可成功一次；完成後重複呼叫 setup 會回 **403 `SETUP_ALREADY_COMPLETED`**，重新整理頁面應進入登入頁或後台，而不是再建立一間組織。

初始化與 `docker/initdb` 的 optional runtime-role script 是兩件事：前者建立業務組織與管理員，後者在未設定 `LT_APP_DB_PASSWORD` 時會 `SKIP`，不會替你建立預設管理員。

## 5. 疑難排解

### 必要變數缺失或 JWT 佔位值

API 對缺少 `DATABASE_URL`／`LT_JWT_SECRET`、JWT secret 過短或沿用佔位值，會在設定驗證階段 fail-fast（退出碼 `78`）。`POSTGRES_PASSWORD` 缺失會由 Compose 插值先拒絕；API 不會檢查它是否沿用示例文字。通過上述設定檢查後，SQLx 的資料庫 URL 解析或連線失敗則在資料庫啟動階段以退出碼 `1` 中止，不是 `78`。檢查：

```bash
docker compose ps
docker compose logs --tail=100 api
```

修正 `.env` 的 `LT_JWT_SECRET` 後再跑 `docker compose up -d`。`LT_JWT_SECRET` 至少 32 字元；建議使用上面的 32-byte hex 輸出。

### 啟動中止：DATABASE_URL 無法解析

若 API log 顯示 `DATABASE_URL 無法解析`／`invalid port number`（退出碼 `1`），常見原因是 `POSTGRES_PASSWORD` 含未編碼的 URL 特殊字元（例如 base64 的 `/`；`@`、`:` 亦有特殊含義）。請在首次啟動前改用 `openssl rand -hex 24`，或對密碼做 URL-encode 後再放入 URL。新版 API 錯誤訊息亦會直接提供這個修正提示。

若 PostgreSQL 已經初始化，更換 `.env` 密碼時必須同步變更資料庫內的帳號密碼；不要只改其中一邊，也不要為此直接刪除現有 volume。

### Port 已被佔用

只修改本機 `.env` 的 host port，不要改容器內的 API `8080`：

```dotenv
API_HOST_PORT=18080
WEB_HOST_PORT=18081
POSTGRES_HOST_PORT=15433
```

然後執行 `docker compose up -d`。上例的入口會變成 `http://localhost:18081` 與 `http://localhost:18080/health`。PostgreSQL 只綁定 `127.0.0.1`，不應為了解決衝突而暴露到公網。

### 服務不是 healthy

```bash
docker compose ps
docker compose logs --tail=100 postgres
docker compose logs --tail=100 api
docker compose logs --tail=100 web
```

先確認 PostgreSQL healthy，再處理 API，最後處理 Web；Web healthcheck 也會經 nginx 檢查 API `/health`。不要以 `docker compose down -v` 作為一般疑難排解：它會**永久刪除資料庫 volume**。

## 6. 選配：least-privilege runtime role

**預設 Compose 的 API runtime 與 migration 都沿用 PostgreSQL owner／superuser 連線；least-privilege `lt_app` runtime role 是明確 opt-in 的安全升級，不是預設狀態。** 架構與完整步驟見 [docker/RUNTIME_ROLE.md](../docker/RUNTIME_ROLE.md)，override 定義見 [docker-compose.runtime-role.yml](../docker-compose.runtime-role.yml)。

既有 volume 的升級次序是：

1. 在 `.env` 新增獨立的 `LT_APP_DB_PASSWORD`（不要與 owner password 共用；可用 `openssl rand -hex 24` 產生 48 個 URL-safe hex 字元）。
2. 對正在運行的 PostgreSQL 執行冪等 [scripts/provision-runtime-role.sh](../scripts/provision-runtime-role.sh)，不需要停止容器或刪除 volume：

   ```bash
   set -a
   . ./.env
   set +a
   ./scripts/provision-runtime-role.sh
   ```

3. 明確加 override 啟動：

   ```bash
   docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d
   docker compose ps
   docker compose logs --tail=100 api
   ```

只有 override 會把 runtime `DATABASE_URL` 改為 `lt_app`；migration 仍使用 owner URL。失敗時按 RUNTIME_ROLE.md 回退到不含 override 的 `docker compose up -d`，不要刪除 volume。

## 7. 停止與資料保留

```bash
docker compose restart   # 重啟，保留資料
docker compose down      # 停止並移除容器，保留 postgres-data volume
```

`docker compose down -v` 會連資料庫 volume 一起刪除，只可在確定要清空整個實例時使用。

本指南不描述尚未進入 repo 的額外 Surface 或未接入 Compose 的服務；後續模組文件會在相應功能落地後補上。雲端部署請改用 [AWS CDK 部署指南](aws-cdk-deploy.md)。原始快速啟動摘要亦可參考 [README.md](../README.md)。
