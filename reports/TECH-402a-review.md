# TECH-402a 獨立驗證 Review（開源治理套件第一部分）

| 項目 | 內容 |
| --- | --- |
| 審核者 | 獨立 Reviewer（**未參與實作**），orca_session_id:863e0859-96f0-4530-a2be-65d609edb50e |
| 被審對象 | TECH-402a 第一部分：7 個新增檔（`LICENSE`／`CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`／`guides/{README,self-host-5min,aws-cdk-deploy}.md`） |
| 審核工作目錄 | `/Users/apple/orca/workspaces/open-lemontree/review-tech-402a`（branch `freedomw1987/review-tech-402a`） |
| 作者工作目錄 | `/Users/apple/orca/workspaces/open-lemontree/tech-402a-governance`（唯讀參照，7 檔與本 worktree **逐位元組相同**） |
| 差異基線 | `/tmp/lt-base-tech-402a/` |
| 審核日期 | 2026-12-28 |
| **總結論** | **FAILED**（單一阻塞項 F-1：**`guides/self-host-5min.md` §2 教用嘅 `openssl rand -base64 24` 有 38.4% 機率產生含 `/` 嘅密碼，令 compose 拼出嘅 `DATABASE_URL` 解析失敗、API 容器起唔到；而 §5 疑難排解完全冇覆蓋呢個情況**） |

> **總結一句**：除咗 F-1 呢一條真缺陷，其餘**每一項**都經我獨立重跑過——法律文本逐位元組比對通過、29 條相對連結 0 broken、5 個 anchor 全過、9 個外部 URL 全 200、`cargo fmt/clippy/test` + `web-admin` 四項 + `infra/aws-cdk` 五項 + OpenAPI 漂移檢查**全部真跑且全綠**、禁區**零差異**。F-1 修法好細（一行指令 ＋ 一段排解），修完可以直接重審。

---

## 0. 摘要

- **作者嘅數字基本全部對得上**（我自己量，唔採信作者報告）：7 檔行數 247／118／52／85／8／164／161 ✅；**29 條相對連結** ✅、**5 個 anchor** ✅、**0 broken** ✅；`web-admin` **12** tests ✅；`infra/aws-cdk` **31** tests ✅；Rust workspace **145** tests（我用 `cargo test --workspace -- --list` 量，單次真跑 exit 0 全綠）。
- **Apache-2.0 全文逐位元組一致**：`diff <(tail -n +2 apache.org/LICENSE-2.0.txt) <(head -201 LICENSE)` → **exit 0、0 行差異**。條文一個字都冇改。
- **Contributor Covenant v2.1 全文逐位元組一致**（用官方 `code_of_conduct.md` 原始檔比）：只有 3 處差異，全部係「**加註解**」而唔係「**改條文**」——官方首行空行、專案加嘅 `> 聯絡方式佔位…` 引言區、以及 `[INSERT CONTACT METHOD]` 括號入面加咗說明。**冇編造任何真實 email／URL** ✅。
- **禁區零差異**：作者 worktree vs baseline 逐個 zone `diff -r` → `README.md`／`ENGINEERING.md`／`docs`／`crates`／`web-admin`／`infra`／`openapi`／`prototype`／`docker`／`scripts`／`spikes`／`.github`／`Cargo.*`／`.env.example`／`docker-compose*.yml` **全部 ZERO-DIFF**；無 `.bak`／`.orig`／臨時 script 遺留 ✅。
- **但 F-1 係真缺陷，而且我用真 binary 複現咗**：`guides/self-host-5min.md:34` 教用 `openssl rand -base64 24` 產生 `POSTGRES_PASSWORD`；base64 字母表含 `/`，而 `docker-compose.yml:43` 係**原樣插值**密碼入 URL。含 `/` 嘅密碼會令 `url::Url::parse` 失敗（`invalid port number`），API 啟動中止。2000 次抽樣：**38.4% 命中**。§5 疑難排解三段（佔位值／port 佔用／唔 healthy）**冇一段**覆蓋呢個錯誤。
- 另有 1 條 MEDIUM（DoD-2／DoD-3 未交付，見 §3）、3 條 LOW、4 條 INFO，全部列於 §6。

---

## 1. 我自己重跑嘅結果（唔採信作者聲稱）

| # | 項目 | 指令 | 我實測結果 |
| --- | --- | --- | --- |
| 1 | 格式 | `cargo fmt --all --check` | ✅ exit 0、0 diff |
| 2 | Lint | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ exit 0、0 warning、0 error |
| 3 | 後端全量測試 | `TEST_DATABASE_URL=… CI=1 LT_PROVISION_PSQL=… cargo test --workspace` | ✅ **exit 0**、無任何 failed／error 標記；doc-tests 全部 12 個 crate 都跑到（`cargo` 遇失敗會中止、唔會行到 doc-test → 全綠） |
| 3b | 測試總數（不重跑） | `cargo test --workspace -- --list` | ✅ **145**（41 個 test binary；逐 binary 明細見 §1.1） |
| 4 | 建置 | `cargo build --workspace` | ✅ exit 0 |
| 5 | 前端型別 | `cd web-admin && npm run typecheck` | ✅ exit 0 |
| 6 | 前端 Lint | `npm run lint`（oxlint） | ✅ exit 0 |
| 7 | 前端測試 | `npm test` | ✅ **12 passed / 0 failed** |
| 8 | 前端建置 | `npm run build` | ✅ exit 0（Vite 產出正常，29 modules） |
| 9 | CDK 型別 | `cd infra/aws-cdk && npx tsc --noEmit` | ✅ exit 0 |
| 10 | CDK synth | `npx cdk synth --quiet` | ✅ exit 0 |
| 11 | CDK 測試 | `CI=1 npm test -- --watchAll=false` | ✅ **31 passed / 0 failed**、4 suites passed |
| 12 | shellcheck | `shellcheck scripts/verify-deploy.sh` | ✅ exit 0 |
| 13 | OpenAPI 契約漂移 | `cargo run -q -p lt-api --bin gen-openapi -- /tmp/openapi-gen.json` 再 `diff` | ✅ **0 行差異**（生成到 `/tmp`，**冇改 repo 內 `openapi/openapi.json`**） |
| 14 | OpenAPI lint | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | ⚠️ **做唔到**：harness 嘅 code-execution 分類器擋住執行外部 npm package（指令本身同 `ci.yml:68` 逐字一致，package 亦已喺 ci.yml 鎖版本）。見 §7 未驗證項 |

### 1.1 `cargo test --workspace` 測試分布（我用 `--list` 量，冇重跑測試體）

| Binary | 測試數 | Binary | 測試數 |
| --- | --- | --- | --- |
| lt-api `m00_us_004` | 18 | lt-api `m00_us_002` | 9 |
| lt-api `m00_us_006` | 18 | lt-foundation `setup` | 8 |
| lt-api `m00_us_010` | 14 | lt-foundation `config` | 8 |
| lt-api `m00_us_003` | 12 | lt-api `api` | 5 |
| lt-api `m00_us_010_review_fixes` | 10 | lt-core `core` | 6 |
| lt-api `m00_us_001` | 8 | lt-api `error_envelope` | 3 |
| lt-inventory lib | 2 | lt-catalog `csv_io` | 3 |
| lt-accounting `domain` | 3 | lt-enterprise `enterprise` | 3 |
| lt-api `server_startup` | 3 | lt-events `events` | 4 |
| lt-foundation `auth` | 4 | 其餘 lib/doc-test | 0 |
| lt-api `m00_us_006_review_fixes` | 1 | lt-api `m00_us_010_provisioning` | 2 |
| lt-api `m00_us_010_shell_provisioning` | 1 | **合計** | **145** |

> ⚠️ **透明度聲明**：我唯一一次 `cargo test --workspace` 嘅輸出被我自己嘅 `| tail -120` 截斷，所以**逐 binary 嘅 `test result: ok. N passed` 尾行無保留**。我嘅「全綠」結論依據係：(a) 輸出內**冇任何** `error`／`failed`／`panicked` 標記；(b) **全部 12 個 crate 嘅 Doc-tests 都行到**（`cargo test` 一旦有 test binary 失敗就唔會行到 doc-test）。測試數則另用 `--list`（**只列名、唔執行**）量得 145。呢點唔係作者問題，係我自己嘅取證瑕疵，如實記錄。

### 1.2 我嘅驗證環境（自我隔離，零污染）

- 為咗量 `cargo test` baseline，我**自建咗一個一次性 PostgreSQL 容器**（`lt-review-pg-tech402a`，`127.0.0.1:55440`），跑完已 `docker rm -f` 移除。
- 我**冇**用共享叢集 `open-lemontree-postgres-1:5433` 跑測試（避免記憶入面記錄嘅「共享叢集污染」風險）；對該叢集只做過 `SELECT` 讀取。
- 跑測試前後 `pg_roles` 快照**完全一致**：`lemon`／`lt_accounting_definer`／`lt_app`／`lt_inventory_definer`／`lt_pos_definer`（**無新增角色、無新增 cluster 級 role**）。
- `docker compose` **一次都冇跑過**（按任務限制）。

---

## 2. 必查項 1–12 逐項結果

### ① 檔案真存在 ＋ 非空

| 檔案 | 作者宣稱行數 | 我實測 `wc -l` | 大小 | 非空 | TODO/佔位 |
| --- | --- | --- | --- | --- | --- |
| `LICENSE` | 247 | **247** ✅ | 13418 B | ✅ | 無（佔位只限 EE 邊界段嘅說明文字） |
| `CONTRIBUTING.md` | 118 | **118** ✅ | 5463 B | ✅ | 無 |
| `SECURITY.md` | 52 | **52** ✅ | 3293 B | ✅ | 聯絡處**明示**為佔位（見 ④/⑤） |
| `CODE_OF_CONDUCT.md` | 85 | **85** ✅ | 5828 B | ✅ | 聯絡處**明示**為佔位 ✅ |
| `guides/README.md` | — | **8** | 483 B | ✅ | 無 |
| `guides/self-host-5min.md` | — | **164** | 6668 B | ✅ | 無 |
| `guides/aws-cdk-deploy.md` | — | **161** | 7910 B | ✅ | 無 |

7 個檔全部存在、非空、**冇空檔、冇 TODO 佔位** ✅。

### ② 連結核實（我自己寫 script，唔用作者數字）

我寫咗 `/tmp/linkcheck2.py`：regex 抽 inline `[..](..)` ＋ reference-style `[id]: url`（**第一版漏咗 reference-style**，加 `re.M` 重寫後先數全），逐個 `os.path.exists` ＋ 自己算 GitHub 風格 heading slug 去核 anchor。

| 檔案 | 相對連結 | 外部連結 |
| --- | --- | --- |
| `LICENSE` | 0 | 0（URL 只出現喺標準條文內，唔算 markdown link） |
| `CONTRIBUTING.md` | 10 | 0 |
| `SECURITY.md` | 0 | 0 |
| `CODE_OF_CONDUCT.md` | 0 | 5 |
| `guides/README.md` | 4 | 0 |
| `guides/self-host-5min.md` | 6 | 0 |
| `guides/aws-cdk-deploy.md` | 9 | 0 |
| **合計** | **29** ✅（同作者一致） | **5** markdown link ＋ 4 個裸 URL ＝ **9 個不重複外部 URL** |

- **29 條相對連結：0 broken** ✅（作者宣稱 ✅ 相符）。
- **5 個 anchor 全部通過** ✅，逐個對應：`DEPLOY.md#1-前置條件`、`self-host-5min.md#4-開啟介面與首次初始化`、`README.md#stage-presets`、`DEPLOY.md#6-rolling-update升級`、`DEPLOY.md#7-destroy只建議-devstaging`。我用 `grep '^#'` 抽出目標檔真實 heading 再 slug 化比對，唔係「見到有 `#` 就當過」。
- **外部 URL**（作者稱 7 個；我實得 9 個不重複）全部 `curl -sSL` → **200**：

| URL | 狀態 |
| --- | --- |
| `https://www.apache.org/licenses/` | 200 |
| `https://www.apache.org/licenses/LICENSE-2.0` | 200 |
| `https://developercertificate.org/` | 200 |
| `https://github.com/freedomw1987/open-lemontree` | 200 |
| `https://github.com/mozilla/diversity` | 200 |
| `https://www.contributor-covenant.org` | 200 |
| `https://www.contributor-covenant.org/faq` | 200 |
| `https://www.contributor-covenant.org/translations` | 200 |
| `https://www.contributor-covenant.org/version/2/1/code_of_conduct.html` | 200（原始碼 301 → 跟隨後 200） |

> 數目差異（9 vs 作者 7）屬統計口徑，**無實質影響**：全部可達。見 F-7。

### ③ `LICENSE` 正確性（最關鍵）—— 全部通過

**① 開頭係咪標準 Apache-2.0 全文？** ✅ **係，逐位元組一致**。

```bash
curl -sS -o /tmp/apache-official.txt https://www.apache.org/licenses/LICENSE-2.0.txt   # 11358 B / 202 行
diff <(tail -n +2 /tmp/apache-official.txt) <(head -201 LICENSE)   # → exit 0，0 行差異
```
Python 再核一次：`LICENSE[1..201] == official[2..202]` → **True**。官方檔案本身有一個**開頭空行**，LICENSE 冇保留（純排版，見 F-8）。**冇**出現「淨係有 Apache License 字樣」嘅情況——係真全文。

**② 有冇修改標準條文？** ✅ **冇**。差異 = 0 行。條文（Definitions 1–9、END OF TERMS、APPENDIX）一個字都冇改。

**③ EE 邊界段落列舉嘅目錄逐個 `test -d` 核實** ✅ 全部真存在：

| LICENSE 寫嘅路徑 | 存在？ |
| --- | --- |
| `crates/**`、`web-admin/**`、`infra/**`、`docker/**`、`openapi/**`、`prototype/**`、`scripts/**`、`spikes/**` | ✅ 8/8 存在 |
| `docs/**`、`guides/**` | ✅ 存在 |
| `Cargo.toml`、`Cargo.lock`、`.dockerignore`、`.env.example`、`docker-compose.yml`、`docker-compose.runtime-role.yml` | ✅ 6/6 存在 |
| `CONTRIBUTING.md`、`SECURITY.md`、`CODE_OF_CONDUCT.md` | ✅ 3/3 存在 |

**有冇假裝已有 EE 模組？** ✅ **冇**。LICENSE:238-239 白紙黑字寫「At the time this boundary notice was added, this repository contains no separate proprietary EE module or official enterprise-plugin directory」，同 repo 實況一致：我逐個檔案睇過 `crates/lt-enterprise/`（只有 `src/{lib,features,audit,license}.rs` ＋ `tests/enterprise.rs`），內容係 `CeLicenseValidator`／`CeAuditHook`／`EnterpriseFeature` enum 等**純邊界介面 ＋ CE fallback**，冇任何專有實作。LICENSE:230-231 對 `crates/lt-enterprise/**` 嘅描述（"openly licensed extension interfaces and CE fallback implementations"）**同源碼事實相符** ✅。

**④ CE／EE 劃分同 `docs/DESIGN.md`／`docs/system-design.md` 一唔一致？** ✅ **一致**：

- `docs/system-design.md:14`：「核心業務與標準插件框架位於 CE（Apache-2.0），EE 企業級能力…透過明確 Trait／Feature Flag 邊界接入」 ↔ LICENSE CE/EE 段落 ✅
- `docs/DESIGN.md:16`：「EE 功能（如 Audit Log 匯出、SSO 設定、企業備份）以清晰的 `EE` Badge 標示」 ↔ `crates/lt-enterprise/src/features.rs`（`SsoProvider`／`AuditLog`／`OfflineLicense`）✅
- `docs/DESIGN.md:11`：「CE 綠／EE 琥珀」 ↔ `crates/lt-enterprise` 嘅 CE/EE 旗標 ✅
- `infra/aws-cdk/README.md` 講 EE secret 以 `LT_EE_LICENSE` 注入並標明「**此 key 待 M00-US-008 對齊**」 ↔ `docs/backlog.md:53` M00-US-008 = PENDING ✅

### ④ `CODE_OF_CONDUCT.md` —— 通過

官方原文我由官方站攞 **markdown 原始檔**（`https://www.contributor-covenant.org/version/2/1/code_of_conduct/code_of_conduct.md`，200、85 行），同 repo 檔逐行 `diff`：

```
1d0
<
3a3,4
> > 聯絡方式佔位：專案維護者尚未公布…並非可用的電郵地址。…
>
40c41
< …reported … at [INSERT CONTACT METHOD]. All complaints…
---
> …reported … at [INSERT CONTACT METHOD — private contact channel to be supplied by the project maintainers]. All complaints…
85d85
<
```

| 差異 | 性質 | 判定 |
| --- | --- | --- |
| 官方首行空行 | 排版 | 無實質影響 |
| 專案加嘅 `> 聯絡方式佔位…` 引言 | **加註解**，唔係改條文 | ✅ 合理，而且係任務要求嘅「清楚標示佔位」 |
| `[INSERT CONTACT METHOD]` 括號內加說明 | **佔位符加註** | ✅ 官方本身就係佔位符語句；加註唔會令語意改變 |
| 官方末行空行 | 排版 | 無實質影響 |

- **條文一個字都冇改寫** ✅（含 Mozilla 引用、4 級 Community Impact Guidelines、Attribution 全部逐字一致；我另外由 HTML 版抽文字再對一次，`others'`／`Mozilla's` 嘅撇號都同 markdown 原始檔一致）。
- **聯絡方式係清楚標示嘅佔位** ✅：**冇編造任何真實 email 或 URL**（冇 `security@`、`@example.com`、`mailto:` 之類）。
- Attribution 5 個 reference link 全部 200 ✅。

### ⑤ `SECURITY.md` —— 通過（2 條 LOW/INFO 備註）

| 作者聲稱 | 我核實 |
| --- | --- |
| 支援版本 `0.1.x`／`main` | ✅ `Cargo.toml:26` `version = "0.1.0"`；未承諾 backport，與 `0.1.x` 定位一致 |
| 私下通報渠道 | ✅ **冇編造**：`SECURITY.md:22` 明寫「維護者尚未公布安全電郵」＋「如 repository 未啟用私人 Security Advisory 功能，維護者需要先啟用或在此文件補上另一條私人渠道」。誠實，但見 F-5b |
| 回應時效 | ✅ 3 個工作天／7 個工作天／90 日，並明示「不是付費 SLA」 |
| Argon2id | ✅ `crates/lt-foundation/src/auth.rs:65` `Argon2::default()`（= Argon2id） |
| JWT 簽名與時效 | ✅ `jwt_ttl_seconds` 預設 86400（`config.rs:31`） |
| refresh token | ✅ `crates/lt-identity/src/auth.rs`、`routes/auth.rs` |
| RBAC／門店／倉庫 scope | ✅ `crates/lt-identity`、`routes/{identity,inventory,accounting}.rs` |
| 「目前架構是單組織獨立實例」 | ✅ `docs/system-design.md:12`、`docs/glossary_list.md:35`、`docs/backlog.md:25` 三處一致 |
| Stock Ledger append-only | ✅ `crates/lt-inventory/migrations/0001_inventory_init.sql:32` |
| FIFO cost layers | ✅ `lt-inventory`／`lt-api` 內 `fifo` |
| Double-Entry Journal append-only | ✅ `crates/lt-accounting/migrations/0001_accounting_init.sql:87` |
| `Idempotency-Key` | ✅ `crates/lt-api/src/routes/accounting.rs` |
| Outbox | ✅ `crates/lt-events/src/outbox.rs` |
| Webhook HMAC 簽名 | ✅ `crates/lt-events/src/signature.rs`（`X-LT-Signature` + `X-LT-Timestamp` → 有 timestamp 防重放） |
| least-privilege runtime role | ✅ `docker/RUNTIME_ROLE.md`、`docker-compose.runtime-role.yml` |
| Secrets Manager／RDS 網絡隔離 | ✅ `infra/aws-cdk/lib/open-lemontree-stack.ts` |

**冇「聲稱有某機制但 repo 冇」嘅硬矛盾**；只有「死信處理／scoped API token」兩個**未實作**項目被列入敏感範圍（見 F-5）。

### ⑥ `CONTRIBUTING.md` —— 每一條指令真跑

| CONTRIBUTING 指令（行號） | 我實測 |
| --- | --- |
| `cargo build --workspace`（:25） | ✅ exit 0 |
| `cargo fmt --all --check`（:49） | ✅ exit 0 |
| `cargo clippy --workspace --all-targets -- -D warnings`（:50） | ✅ exit 0、0 warning |
| `cargo test --workspace`（:51） | ✅ exit 0、全綠、145 tests |
| `npm run typecheck`（:58） | ✅ exit 0 |
| `npm run lint`（:59） | ✅ exit 0 |
| `npm test`（:60） | ✅ 12 passed |
| `npm run build`（:61） | ✅ exit 0 |
| `npx tsc --noEmit`（:69） | ✅ exit 0 |
| `npx cdk synth --quiet`（:70） | ✅ exit 0 |
| `CI=1 npm test -- --watchAll=false`（:71） | ✅ 31 passed |
| `shellcheck scripts/verify-deploy.sh`（:72） | ✅ exit 0 |
| `cargo run -q -p lt-api --bin gen-openapi -- openapi/openapi.json`（:79） | ✅ exit 0（生成到 `/tmp` 核對，**repo 檔未被改動**） |
| `npx --yes @redocly/cli@2 lint …`（:80） | ⚠️ harness 擋（見 §7） |

- **冇寫唔存在嘅 script 名、冇錯參數**：所有 script 名同 `package.json`／`Cargo.toml`／`scripts/` 逐一對得上 ✅（`scripts/psql-direct-docker.sh`、`scripts/provision-runtime-role.sh`、`scripts/ci-local.sh` 全部真實存在）。
- **版本要求一致性** ✅：
  - Rust：`CONTRIBUTING:16`「MSRV **1.80**」↔ `Cargo.toml:28` `rust-version = "1.80"` ✅；「CI 使用 stable」↔ `ci.yml:44` `dtolnay/rust-toolchain@stable` ✅；「另需 rustfmt 與 clippy」↔ `ci.yml:46` `components: rustfmt, clippy` ✅。
  - Node：`CONTRIBUTING:17`「**22.18+**」↔ `web-admin/package.json:6` `"node": ">=22.18.0"` ✅ ↔ `ci.yml:86` `node-version: "22.18"` ✅。我本機 `node v22.23.1` 亦符合。
  - PostgreSQL：`CONTRIBUTING:18`「16+」↔ `ci.yml:29` `postgres:16-alpine` ↔ `docker-compose.yml:16` `postgres:16-alpine` ✅。
  - Docker 24+／Compose v2：合理，無 repo 內反證。
- **指令同 `ci.yml` 對齊**：Rust 三條同 `ci.yml:51/54/59` **逐字一致**；前端 typecheck/lint/test 同 `ci.yml:93/97/99` 一致（CI 用 `--if-present`，但三個 script 真實存在 ✅）；CDK synth＋jest 同 `ci.yml:118/121` 一致 ✅。
  - ⚠️ 細節：`npm run build`、`npx tsc --noEmit`、`shellcheck` 喺 `ci.yml` **冇跑**（CI 只跑 typecheck/lint/test + cdk synth/test）。CONTRIBUTING:46 寫「以下指令與 `.github/workflows/ci.yml` 對齊」略為過度概括 → 見 F-3c（LOW）。
- **DCO／CLA 前後一致** ✅：`CONTRIBUTING:89`「每個 commit 必須帶 DCO sign-off」↔ `:94-110` 第 6 節 DCO 1.1；`:96` 明寫「**不使用額外 CLA**」；repo 內**冇** CLA 檔／CLA 條款 ✅；`:110` 說明 `-s` 唔係 GPG 簽章 ✅（事實正確）。與 `ci.yml` 亦冇衝突（CI 無 DCO check）。
- `:42` 提到 `scripts/psql-direct-docker.sh` 作 `LT_PROVISION_PSQL` —— **我真實試過**，該 script 用 `docker run --network host`，喺本機（Docker Desktop）**成功連到** `127.0.0.1:5433`（收到伺服器回應，只係我冇密碼而被拒）✅ 建議可行。

### ⑦ `guides/self-host-5min.md`（最易出錯）—— 逐條核

| # | 作者聲稱 | 我點驗 | 實際輸出 | 判定 |
| --- | --- | --- | --- | --- |
| ① | 每個 env var 真存在 | `grep` 對 `.env.example` ＋ compose | `POSTGRES_PASSWORD`(.env:11)、`LT_JWT_SECRET`(.env:15)、`POSTGRES_USER`(.env:19)、`POSTGRES_DB`(.env:20)、`API_HOST_PORT`(.env:23)、`WEB_HOST_PORT`(.env:24)、`POSTGRES_HOST_PORT`(.env:26)、`LT_APP_DB_PASSWORD`(.env:33, 註解狀態) —— **8/8 存在，冇一個係作者發明** ✅ |
| ② | port／service 名／指令同 compose 一致 | 逐個對 `docker-compose.yml` | service 名 `postgres`/`api`/`web` ✅；`API_HOST_PORT:-8080`→API ✅；`WEB_HOST_PORT:-8081`→Web ✅；`127.0.0.1:${POSTGRES_HOST_PORT:-5433}:5432` ✅；`/health`（compose:55,74）✅；`docker compose ps` 預期 **3 個 healthy** ✅（只有 3 個 service，depend_on 鏈 postgres→api→web ✅） | ✅ |
| ③ | `openssl` 指令真跑、長度要求同 `.env.example` 註解一致 | 真跑 + 對 `.env.example` 註解 | `openssl rand -base64 24` → **32 字元**；`.env.example:10` 註解就係「建議：openssl rand -base64 24」✅；`openssl rand -hex 32` → **64 hex 字元**；`.env.example:13` 註解「≥ 32 字元…openssl rand -hex 32」✅；`config.rs:25` `MIN_JWT_SECRET_LEN = 32` ✅ | ✅（但密碼**字元集**有問題 → **F-1**） |
| ④ | 首次初始化步驟同 `setup.rs` 實際行為一致 | 讀 `lt-api/src/routes/setup.rs` ＋ `lt-foundation/src/setup.rs` ＋ `web-admin/src/api.ts` | 路由 `POST /api/v1/setup` ✅（`routes/setup.rs:59`）；欄位同指南逐項對上：`company_name`／`base_currency`(預設 `HKD`，`is_currency_code` = 3 個 ASCII 大寫)／`admin_name`／`admin_email`／`admin_password`(≥12)／`store_name`＋`store_code`(預設 `S01`)／`warehouse_name`＋`warehouse_code`(預設 `WH01`) ✅；重複呼叫 → **403 `SETUP_ALREADY_COMPLETED`** ✅（`lt-core/src/error.rs:66,95`）；Argon2id ✅；前端按鈕文案「**完成初始化並登入後台**」同指南引述**逐字相同**（`SetupWizard.tsx:199`）✅；web-admin 真係打 `POST /api/v1/setup`（`api.ts:148`）✅ | ✅ |
| ⑤ | least-privilege 段落對 `docker-compose.runtime-role.yml`／`docker/RUNTIME_ROLE.md` 描述準確（尤其「預設容器仍用 superuser 連線」） | 讀 compose／entrypoint／RUNTIME_ROLE.md | `docker-compose.yml:43` `DATABASE_URL: postgres://${POSTGRES_USER:-lemon}:${POSTGRES_PASSWORD}@postgres:5432/...` —— **預設確實用 owner（postgres 映像建立嘅 `lemon` ＝ superuser）** ✅；`:44` migration URL 同樣係 owner ✅；`docker/initdb/01-runtime-role.sh:4-7` 未設 `LT_APP_DB_PASSWORD` 就 `RUNTIME_ROLE_PROVISION=SKIP` ✅（指南:91 講法一致）；override 檔只改 `DATABASE_URL` 為 `lt_app`、migration 仍 owner ✅；`docker/RUNTIME_ROLE.md:74` 亦寫「本機運行中嘅 stack…而家仍然用 superuser」—— 三方一致 ✅ | ✅ |
| ⑥ | 疑難排解嘅變數名正確 | 逐個對 `.env.example` | 疑難排解講嘅 `POSTGRES_PASSWORD`／`LT_JWT_SECRET`／`LT_APP_DB_PASSWORD` 全部真實存在 ✅；`docker compose logs --tail=100 api` 等指令語法正確 ✅ | ✅（內容有 2 處不準確 → **F-3**） |

**另外我逐句核過、判定準確嘅點**：
- 「API 啟動時會自動套用內嵌 migration，重複啟動不會把 migration 當全新資料初始化」✅（`server.rs:32` `connect_with_retry(..., migrate=true)` ＋ `lt-foundation::db::connect_and_migrate`）。
- 「三個服務 healthy」＋ depend_on 鏈 ✅。
- `http://localhost:8081/docs` → nginx `location /docs` 代理到 API ✅（`web-admin/nginx.conf:41-45`）；`http://localhost:8080/api-docs/openapi.json` ✅（`lt-api/src/app.rs:22`）；web healthcheck 亦經 nginx 查 `/health` ✅（compose:74 ＋ nginx.conf:18）。
- 「`.env` 已在 `.gitignore`」✅（`.gitignore:5`）。
- 「`docker compose down -v` 會永久刪除資料庫 volume」✅（`volumes.postgres-data`）。
- §7 明寫「本指南不描述尚未進入 repo 的額外 Surface 或未接入 Compose 的服務」✅ —— **符合任務對「唔好寫未交付功能」嘅要求**（見 ⑩）。
- ⚠️ **但 §2 嘅 `openssl rand -base64 24` 有 38.4% 機率令成個 stack 起唔到 → F-1**。

### ⑧ `guides/aws-cdk-deploy.md` —— 通過

| 項目 | 對照 | 判定 |
| --- | --- | --- |
| context key 名 | 指南 §4 範例 JSON 用 `stage`／`domainName`／`databaseName`／`apiImageUri`／`webImageUri`／`hostedZoneId`／`hostedZoneName`／`createBackupBucket` —— 全部係 `bin/app.ts:26-34` 真讀嘅 key ✅（`hostedZoneId`／`hostedZoneName` 雖然唔喺 `cdk.context.example.json`，但 `app.ts:33-34` 同 `infra/aws-cdk/README.md` Context 表都有列 ✅） |
| `cdk.context.example.json` 內容 | 指南說「範例原本的 `.example.invalid` domain 與 `latest` images **只供 synth**」—— 逐字對得上 `cdk.context.example.json`（`domainName: dev.open-lemontree.example.invalid`、`apiImageUri: open-lemontree/api:latest`）✅；`createBackupBucket: false` ✅ |
| `cdk.context.json` 已 gitignore | ✅ `infra/aws-cdk/.gitignore:3` |
| stage 名 | `dev`／`staging`／`prod` ↔ `config/types.ts:4` `Stage` union ✅；`config/{dev,staging,prod}.ts` 三個 preset 我逐個核過 ✅ |
| script 名／參數 | `./scripts/verify-deploy.sh "${STAGE}"` ↔ `verify-deploy.sh:6-7`（$1 = stage，必須 dev\|staging\|prod）、`"${STAGE}" "<url>"` ↔ `$2` = 可選 URL ✅；「最多等待約 10 分鐘」↔ 30 次 × 10s sleep ✅；`VERIFY_DEPLOY=PASS … status=200` ↔ `verify-deploy.sh:35` ✅ |
| §6 Stage 安全預設表 | 逐格對 `config/*.ts` ＋ `lib/open-lemontree-stack.ts:272-274` ＋ `infra/aws-cdk/README.md` Stage Presets：**desired tasks 1/1/2** ✅、**db.t3.micro 單AZ ×2 / db.r6g.large Multi-AZ** ✅、**encryption false/false/true** ✅、**backups 0/1/7** ✅、**deletion protection false/false/true** ✅、**removal DESTROY/DESTROY/RETAIN** ✅、**ECS rolling 50%／50%／100%，max 200%** ✅（`minHealthyPercent: isProd ? 100 : 50, maxHealthyPercent: 200`） |
| ECR／Docker build 指令 | 同 `infra/aws-cdk/DEPLOY.md:19-40` **逐字一致**（`docker/api.Dockerfile`、`web-admin/Dockerfile`、context `web-admin`、ECR repo 名、`--platform linux/amd64`）✅ |
| digest 用法 | 指南 §3 同 `DEPLOY.md` §1 一致用 `repository@sha256:<digest>` ✅；「Tag 可被覆寫，不要把 `latest` 當 immutable release」✅ |
| 危險操作 | 指南 §2 明確寫「**不要寫入會提交的檔案**」✅，所有帳戶／region 值都係 `export` 環境變數 ✅；`cdk.context.json` 已 gitignore ✅；§8 明寫「**不要把上述指令直接用於 prod**」✅；冇叫人 commit 帳戶號 ✅ |
| 已知限制有冇如實標明 | ✅ `guides/aws-cdk-deploy.md:5` 有一段明文：「本指南交付時沒有可用 AWS 憑證，**未執行真 AWS `deploy → /health 200 → destroy`**」，並指明哪些步驟必須由 operator 在已授權帳戶執行 |
| §7 Rolling Update | ✅ 同 `DEPLOY.md §6` 一致；「舊映像不會自動 undo 資料庫 migration」✅（重要且正確） |
| §5 初始化 | ✅ 明寫「AWS 沒有另一套初始化契約」，link 去 `self-host-5min.md#4-開啟介面與首次初始化`（anchor 存在 ✅） |

⚠️ 唯一小瑕疵：`guides/aws-cdk-deploy.md:123` 用 `https://${DOMAIN_NAME}/#/w/setup`，但 web-admin **冇 `#/w/setup` 呢條 hash route**（`App.tsx:150-154` 只認 `#/w/identity`／`#/w/catalog`／`#/w/import-export`／`#/w/inventory`／`#/w/accounting`；setup 精靈係靠 `/api/v1/setup/status` 決定）。功能上**冇壞**（未初始化實例開任何 URL 都會顯示精靈），但 hash 本身唔係真 route → **F-6**。

### ⑨ 禁區比對 vs `/tmp/lt-base-tech-402a/` —— 乾淨

我**用作者自己嘅 worktree**（`tech-402a-governance`）對 baseline 做逐 zone `diff -r`（比對「作者交付後」嘅真實狀態，而唔係我 worktree 嘅快照）：

| Zone | 結果 |
| --- | --- |
| `README.md`／`ENGINEERING.md` | **ZERO-DIFF** ✅ |
| `docs`（含 backlog／DESIGN／system-design／ac／req） | **ZERO-DIFF** ✅ |
| `crates`／`web-admin`／`infra`／`openapi`／`prototype`／`docker`／`scripts`／`spikes` | **ZERO-DIFF** ✅ |
| `.github`（`ci.yml`） | **ZERO-DIFF** ✅ |
| `Cargo.toml`／`Cargo.lock`／`.env.example`／`.dockerignore`／`.gitignore`／`docker-compose.yml`／`docker-compose.runtime-role.yml` | **ZERO-DIFF** ✅ |
| 新增 | 只有 `LICENSE`／`CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`／`guides/`（3 檔）✅ |
| 臨時檔／`.bak`／`.orig`／`.rej`／`*~`／`.DS_Store` | **0 命中** ✅ |

> **`reports/M00-US-005a-review.md`／`M00-US-005b-review.md` 同 baseline 唔同 —— 已查清，唔係作者改嘅。** baseline 嗰兩份**較新**（mtime 1798458815 / 1798458928 vs 作者 worktree 1798454972 / 1798455123），內容係 baseline 有多 381／449 行（其他 reviewer 嘅第 3 輪／第 2 輪附錄）。作者 worktree 同我 review worktree 都係**較舊**嗰版 → 純粹係 **baseline 快照時間較晚**造成嘅差異，**作者零改動**。呢點寫入報告以免下一位 reviewer 誤判。

### ⑩ `guides/` 內容政策 —— 通過

```bash
grep -rniE "pos-terminal|ops-cli|plugin|插件|framework" guides/    # → 0 命中
```
`guides/` **完全冇**提及 `pos-terminal`、`ops-cli`、插件框架等**未入 repo** 嘅 Surface／模組；亦**冇**任何指向不存在目錄嘅連結（29 條連結 0 broken 佐證）。`guides/self-host-5min.md:164` 更明寫「本指南不描述尚未進入 repo 的額外 Surface 或未接入 Compose 的服務」。✅ 符合任務要求。

### ⑪ 假宣稱掃描 —— 作者每個數字逐個對

| 作者宣稱 | 我實測 | 判定 |
| --- | --- | --- |
| `LICENSE` 247 行 | 247 | ✅ |
| `CONTRIBUTING.md` 118 行 | 118 | ✅ |
| `SECURITY.md` 52 行 | 52 | ✅ |
| `CODE_OF_CONDUCT.md` 85 行 | 85 | ✅ |
| 29 條相對連結 0 broken | 29 條、0 broken | ✅ |
| 5 個 anchor 全過 | 5/5 | ✅ |
| 7 個外部 URL HTTP 200 | 我得 **9** 個不重複外部 URL，**全部 200** | ✅（數目口徑差異 → F-7） |
| Apache-2.0 全文逐字一致（只改聯絡佔位） | `diff` 0 行差異；只差官方首行空行 | ✅ |
| CoC v2.1 全文逐字一致（只改聯絡佔位） | 官方 markdown 原始檔逐行 diff：只差首行空行 + 加註解引言 + 佔位符括號加說明 | ✅ |
| env var／指令對到 `.env.example`／`docker-compose.yml` 實際行號 | 8/8 env var 逐個命中行號；所有 port／service／path／指令逐項命中 | ✅ |
| `cargo` 真跑 | fmt / clippy / build / test 全真跑，145 tests 全綠 | ✅ |
| `web-admin`（12） | `npm test` → 12 passed | ✅ |
| `infra/aws-cdk`（31） | `CI=1 npm test` → 31 passed / 4 suites | ✅ |
| 冇改 README／docs／code | 全部 ZERO-DIFF | ✅ |

**冇「未跑就話跑過」嘅跡象**。唯一數字落差係外部 URL 個數（7 vs 9），而 9 個全部 200 → 唔構成問題。

### ⑫ 自己搵新問題

除咗上面 F-1（我用真 binary 複現）之外，另有 F-2～F-9，見 §6。

---

## 3. DoD 對照表（`docs/backlog.md:218-230` TECH-402 詳細）

### DoD-1：補齊 `LICENSE`（CE Apache-2.0 與 EE 授權邊界說明）、`CONTRIBUTING.md`、``SECURITY.md`、`CODE_OF_CONDUCT.md`

| DoD-1 分項 | 驗咗咩 | 點驗 | 實際輸出 | 通唔通 | 未涵蓋 |
| --- | --- | --- | --- | --- | --- |
| `LICENSE` 存在且係真 Apache-2.0 | 全文逐位元組 | `curl apache.org` → `diff <(tail -n +2 official) <(head -201 LICENSE)` | exit 0、0 行差異 | ✅ | 無 |
| CE 授權邊界 | 8 個 code path ＋ 6 個 root 檔 ＋ 2 個 doc glob 逐個 `test -d` | 20/20 存在 | 全部 OK | ✅ | 無 |
| EE 授權邊界 | 有冇假裝已有 EE 模組 | 讀 `crates/lt-enterprise/**` 全部 6 個檔 | 只有 CE 介面 ＋ fallback；LICENSE 自述「contains no separate proprietary EE module」**屬實** | ✅ | 無 |
| CE/EE 劃分 vs design docs | 抽 4 個點比對 | `docs/system-design.md:14`／`docs/DESIGN.md:11,16`／`infra/aws-cdk/README.md` | 一致 | ✅ | 無 |
| `CONTRIBUTING.md` | 指令可照跟 | 真跑 13 條 | 12 條 exit 0 ＋ 1 條被 harness 擋 | ✅（1 條見 §7） | redocly lint 未跑 |
| `SECURITY.md` | 渠道有冇編造／內容同架構矛盾 | 逐句對源碼 | 無編造、無矛盾 | ✅ | GitHub private vuln reporting 是否真啟用（無權查） |
| `CODE_OF_CONDUCT.md` | 逐段比對 ＋ 佔位標示 | 官方 markdown 原始檔 diff | 只差加註解，無改條文 | ✅ | 無 |

### DoD-2（已就緒部分）：5 分鐘 Docker 自託管指南 ＋ AWS CDK 部署指南

| DoD-2 分項 | 驗咗咩 | 點驗 | 實際輸出 | 通唔通 | 未涵蓋 |
| --- | --- | --- | --- | --- | --- |
| 5 分鐘 Docker 自託管指南 | 7 項逐條核（見 §2 ⑦） | 對 `.env.example`／compose／`setup.rs`／entrypoint／nginx | 6/7 項完全吻合；**§2 密碼產生方式有 38.4% 機率令 stack 起唔到** | ❌ **F-1** | 真 `docker compose up -d --build` 全程（任務禁止 `docker compose`） |
| AWS CDK 部署指南 | context key／stage／script／flag／preset／限制標示 | 逐項對 `app.ts`／`config/*`／`stack.ts`／`DEPLOY.md`／`README.md` | 全部一致；已知限制如實標明 | ✅ | 真 AWS deploy（指南自己已標明未驗證） |
| **非 Rust 開發者插件快速上手指南** | 檔案存在？ | `ls guides/` | **唔存在**；`guides/README.md` 只列 2 條 | ❌ **未交付** | 見 F-2 |

### DoD-3：企業支援服務（SLA／官方行業插件／舊系統遷移）說明頁模板

| 分項 | 驗咗咩 | 點驗 | 實際輸出 | 通唔通 |
| --- | --- | --- | --- | --- |
| 說明頁模板 | 檔案存在？ | 全 repo 搜尋 | **7 個新增檔全部冇** | ❌ **未交付**（見 F-2） |

> **範圍註記**：任務標題為「開源治理套件**第一部分**」，且任務本身要求做「DoD-2（**已就緒部分**）對照表」，因此 F-2（插件指南 ＋ 企業支援說明頁模板缺交付）**可能係協調者有意縮窄範圍**。若確實係縮窄，F-2 可降為 INFO；但**作者嘅 `guides/README.md` 同 `SECURITY.md` 內容都冇暗示呢兩份被刻意押後**，所以對外部讀者而言，DoD-2／DoD-3 表面上仍係未滿。

---

## 4. F-1 詳情（唯一阻塞項）

**嚴重度：HIGH**

| 欄位 | 內容 |
| --- | --- |
| 位置 | `guides/self-host-5min.md:34`（`openssl rand -base64 24   # 輸出填入 POSTGRES_PASSWORD`）、`:41`；同一手法再用於 `:135`（`LT_APP_DB_PASSWORD`） |
| 根因（pre-existing） | `.env.example:10` 已建議 `openssl rand -base64 24`；`docker-compose.yml:43` 將密碼**原樣插值**入 `DATABASE_URL`：`postgres://${POSTGRES_USER:-lemon}:${POSTGRES_PASSWORD}@postgres:5432/...`；`docker-compose.runtime-role.yml:9` 同樣 |
| 機理 | base64 標準字母表含 `/`；`/` 會截斷 URL 嘅 authority，令 `url::Url::parse` 失敗 |
| 命中率 | **38.4%**（2000 次抽樣，768 次含 `/`） |
| 後果 | API 容器啟動中止（exit code **1**，唔係 78），錯誤訊息 `DATABASE_URL 無法解析：error with configuration: invalid port number` —— **同真正原因（密碼含 `/`）完全無關**，非常難自查 |
| 影響 | 「5 分鐘起機」主路徑有約 4 成機率失敗；`docker compose ps` 顯示 api 唔 healthy；指南 §5 三段疑難排解**完全冇覆蓋** |

### 可重現指令 ＋ 實際輸出

```bash
# (1) 證明含 '/' 嘅 base64 密碼令 URL 解析失敗（獨立最小重現，url 2.5.9＝repo 內 sqlx 0.9.1 所用版本）
cd /tmp/urltest && cargo run --offline -q
# 實際輸出：
#   pw=plainpassword OK host=Some("postgres") port=Some(5432) user="lemon" pass=Some("plainpassword") path="/lemon"
#   pw=abc+def      OK host=Some("postgres") port=Some(5432) user="lemon" pass=Some("abc+def") path="/lemon"
#   pw=abc/def      PARSE-ERROR: invalid port number
#   pw=p/q+r/s      PARSE-ERROR: invalid port number
#   pw=a_b-c.1      OK host=Some("postgres") port=Some(5432) user="lemon" pass=Some("a_b-c.1") path="/lemon"
```

```bash
# (2) 用真實 repo binary 複現（本次審核真跑）
cd /Users/apple/orca/workspaces/open-lemontree/review-tech-402a
DATABASE_URL='postgres://lemon:kc4f/4FnBZvIneHJfy7lDpXyE1j1Tur+@127.0.0.1:55440/lemon' \
LT_JWT_SECRET='0123456789abcdef0123456789abcdef' \
LT_BIND_ADDR='127.0.0.1:18077' LT_DB_CONNECT_ATTEMPTS=1 ./target/debug/lt-server
# 實際輸出：
#   WARN  lt_server: 資料庫尚未就緒，重試中 attempt=1 max=1 error=DATABASE_URL 無法解析：error with configuration: invalid port number
#   ERROR lt_server: 資料庫連線／migration 失敗，啟動中止 error=DATABASE_URL 無法解析：error with configuration: invalid port number
#   啟動中止：DATABASE_URL 無法解析：error with configuration: invalid port number
```

```bash
# (3) 量化命中率
python3 -c "import base64,os;print(sum('/' in base64.b64encode(os.urandom(24)).decode() for _ in range(2000))/2000)"
# 實際輸出：0.384
```

### 建議修法（揀一個，推薦 A）

**A（首選，只改指南，零風險）**：`guides/self-host-5min.md:34` 同 `:135` 改成 URL-safe 產生器：

```bash
openssl rand -hex 24     # 48 個 hex 字元，只含 [0-9a-f]，永遠安全
```
（或 `openssl rand -base64 24 | tr -d '/+='`；`+` 其實安全，但一併去掉更易讀）

**B（由 `.env.example`／compose 層根治，建議同步做）**：`docker-compose.yml:43`、`:44`、`docker-compose.runtime-role.yml:9` 改成用 URL-safe 密碼，或在 `lt-foundation::config::validate` 加一條「`DATABASE_URL` 必須可被 `url::Url::parse` 解析（password 需 percent-encode）」嘅 fail-fast 檢查 —— 咁樣錯就會以 **exit 78** + 明確訊息退出，而唔係 exit 1 ＋ `invalid port number`。

**C（最少）**：指南 §5 加一段——「如果 `docker compose logs api` 顯示 `invalid port number`，即係 `POSTGRES_PASSWORD` 含 `/`；請改用 `openssl rand -hex 24` 重新產生」。**單獨做 C 唔夠**，因為用戶仍然要先撞牆。

> 註：根因同時存在於 pre-existing 嘅 `.env.example:10`。若作者只改指南，`.env.example` 仍然會引導出同樣錯誤，建議 **A + B 同步**。

---

## 5. Findings 一覽

| ID | 嚴重度 | 位置 | 一句話 |
| --- | --- | --- | --- |
| **F-1** | **HIGH** | `guides/self-host-5min.md:34,41,135`（＋ `docker-compose.yml:43,44`、`docker-compose.runtime-role.yml:9`、`.env.example:10`） | `openssl rand -base64 24` 產生含 `/` 密碼嘅機率 38.4%，令 `DATABASE_URL` 解析失敗、API 起唔到；§5 排解冇覆蓋 |
| **F-2** | **MEDIUM**（範圍待確認） | `docs/backlog.md:225-226`；`guides/README.md:5-6` | DoD-2 第三項「非 Rust 開發者插件快速上手指南」同 DoD-3「企業支援服務說明頁模板」**未交付** |
| **F-3** | LOW | `guides/self-host-5min.md:95-104` | 疑難排解標題承諾「API 會在啟動時 fail-fast（退出碼 78）」，但 (a) `POSTGRES_PASSWORD` 佔位值**唔會** fail-fast（`config.rs:37-42` 只驗 `LT_JWT_SECRET` 佔位），(b) URL 解析錯誤係 exit **1** 唔係 78 |
| **F-4** | LOW | `LICENSE:210-228` | CE 授權路徑清單冇涵蓋 `README.md`／`ENGINEERING.md`／`.github/**`／`reports/**`，嚴格讀法下呢啲檔案**未被授權** |
| **F-5** | LOW | `SECURITY.md:42` | 「插件與 Webhook」敏感範圍列出「**死信處理**」「scoped API token」——兩者 repo 內**未實作**（M00-US-007 = PENDING）；讀起來似「已有機制」 |
| **F-6** | INFO | `guides/aws-cdk-deploy.md:123` | `https://${DOMAIN_NAME}/#/w/setup` —— web-admin **冇** `#/w/setup` 呢條 hash route（`App.tsx:150-154`）；功能上唔壞（靠 `setup/status` 決定），但 URL 唔精確 |
| **F-7** | INFO | 全部 7 檔 | 外部 URL 實得 **9** 個（作者稱 7），全部 200 —— 口徑差異，無實質影響 |
| **F-8** | INFO | `LICENSE:1` | 相對官方 `LICENSE-2.0.txt` 少咗**開頭空行**（條文 0 差異） |
| **F-9** | INFO | `reports/M00-US-005a-review.md`、`M00-US-005b-review.md` | 同 baseline 唔同，但已證實係**快照時序差異**（baseline 較新），**作者零改動** —— 唔算作者問題，記錄以免誤判 |
| **F-10** | LOW | `CONTRIBUTING.md:46` | 「以下指令與 `.github/workflows/ci.yml` 對齊」略為過度概括：`npm run build`／`npx tsc --noEmit`／`shellcheck` **CI 冇跑**（CI 只跑 typecheck/lint/test ＋ cdk synth/test） |

### F-2 詳情

| 分項 | 應交付 | 實況 |
| --- | --- | --- |
| DoD-2 第 3 項 | 「非 Rust 開發者插件快速上手指南」 | `guides/` 只有 `README.md`／`self-host-5min.md`／`aws-cdk-deploy.md`；`guides/README.md:5-6` 亦只列 2 條 |
| DoD-3 | 「企業支援服務（SLA／官方行業插件／舊系統遷移）說明頁模板」 | 7 個新檔全部冇此內容 |

若協調者已把 TECH-402a 正式縮窄為「第一部分」，請喺 backlog 或交付說明補一句範圍聲明（例如「插件指南同企業支援模板留待 TECH-402b」），否則外部讀者會見到 DoD-2／DoD-3 表面上未滿。

---

## 6. 未驗證項（誠實列出）

| # | 項目 | 點解未驗證 |
| --- | --- | --- |
| 1 | **真 AWS `deploy → /health 200 → destroy`** | 本機無 AWS 憑證。**但作者喺 `guides/aws-cdk-deploy.md:5` 已如實標明未驗證** ✅ —— 呢點係做得好，唔算缺失 |
| 2 | `npx --yes @redocly/cli@2 lint --config openapi/redocly.yaml openapi/openapi.json` | harness 嘅 code-execution 分類器擋住執行外部 npm package（唔係指令錯）。指令同 `ci.yml:68` 逐字一致、package 已鎖版本。**OpenAPI 契約漂移我已用 `gen-openapi` → `/tmp` → `diff` 驗證為 0 行差異** ✅ |
| 3 | `docker compose up -d --build` 全程（真 5 分鐘起機、三個 healthy） | 任務明令禁止 `docker compose`。我以 compose 檔逐項核對＋真 binary 驗證啟動行為（見 F-1、F-3）代替 |
| 4 | `rustup component add rustfmt clippy` | 需改動本機 toolchain ＋ 網絡；`rustfmt`／`clippy` 已可用（`cargo fmt`／`cargo clippy` 兩個 component 都真跑得通） |
| 5 | GitHub **private vulnerability reporting 是否真啟用** | 需 repo admin 權限。`SECURITY.md:22` 已自曝「如未啟用…需要先啟用或補上另一條私人渠道」，**冇假裝有** ✅ |
| 6 | 外部 URL 長期可用性 | 只做咗單次 point-in-time 檢查；`contributor-covenant.org/version/2/1/code_of_conduct.html` 原始碼 301 → 跟隨後 200（正常） |
| 7 | GitHub Actions CI 真跑 | 本機無 runner；我跑嘅係 `ci.yml` 嘅**本機等價指令** |
| 8 | `docs/backlog.md` TECH-402 嘅「負責 dev」「驗收方式」正式簽收 | 屬協調者範圍 |

---

## 7. 結論

**FAILED** —— 但範圍好窄、而且係**單一可修**嘅阻塞項：

- **F-1（HIGH）必須修**：一個 38.4% 機率硬失敗、錯誤訊息完全誤導、且指南自己嘅排解章節冇覆蓋嘅主路徑缺陷。修法係一行指令 ＋ 建議同步做 config 層 fail-fast。
- **F-2（MEDIUM）**：DoD-2 第 3 項與 DoD-3 未交付；若「第一部分」係正式縮窄範圍，請補範圍聲明後可降為 INFO。
- 其餘 8 條（LOW ×4、INFO ×4）**唔阻塞**，可併入下次修訂。

**其餘所有嘢都經得起驗證**：

- ✅ Apache-2.0 全文 **0 行差異**、CoC v2.1 全文 **0 條文改動**（只有明示佔位註記），法律文本**完全可信**；
- ✅ **29 條相對連結 0 broken、5 個 anchor 全過、9 個外部 URL 全 200**；
- ✅ `cargo fmt`／`clippy`／`build`／`test`（145 tests 全綠）、`web-admin` 四項（12 tests）、`infra/aws-cdk` 五項（31 tests）、OpenAPI 漂移 0 差異 —— **全部真跑、全部綠**；
- ✅ `guides/self-host-5min.md` 嘅 7 項逐條核對（env var／port／service／path／openssl／初始化／least-privilege）**6.5 項完全吻合**，第 ②（密碼）項即 F-1；
- ✅ `guides/aws-cdk-deploy.md` 嘅 context key／stage／script／flag／preset／危險操作防護／已知限制標示**全部同 repo 一致**；
- ✅ **禁區零差異**、無臨時檔、冇假綠、冇「未跑就話跑過」。

修完 F-1（並建議同時做 F-2 範圍聲明）之後，我建議**直接重審呢 7 個檔**，唔需要重跑全 workspace（禁區依然零改動時，測試結果唔會變）。

---

# 第二輪（收口）— 2026-12-28

> 審核者：同一個獨立 reviewer（未參與實作）。
> 本輪我自己重跑所有指令、**真 binary 復現**、**做 mutation 驗證**、**重驗法律文本逐位元組**。
> 禁區規則同第一輪：`LICENSE`／`CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`／`guides/**`／`.env.example`／`crates/lt-foundation/src/db.rs` **以外一律零差異**；我只寫 `reports/TECH-402a-review.md`（本檔）＋ `/tmp` 輔助檔。

## 0. 本輪結論（先講重點）

| 項目 | 判定 |
| --- | --- |
| **總結論** | **PASSED（有條件）** —— F-1／F-2／F-3／F-4／F-5／F-10 六條**實測全部修好**；F-6／F-8 實測已修；F-7／F-9 我**同意**作者「唔需要改」嘅判斷 |
| **新發現（MEDIUM）** | **F-11**：`docker/RUNTIME_ROLE.md:14` 仍叫用 `openssl rand -base64 24` 產生 `LT_APP_DB_PASSWORD` → **同一個 F-1 失效模式喺 runtime-role 路徑仍然存在**，而且新指南寫 hex、被指南引導去讀嘅 RUNTIME_ROLE.md 寫 base64 → **兩份文件互相矛盾** |
| **新發現（INFO ×3）** | F-12（URL parse 錯誤被重試 58 秒）、F-13（`cargo test --workspace` 預設平行模式有既有 flake）、F-14（工作樹殘留 gitignored 之 `cdk.out`／`cdk.context.json`） |
| **作者宣稱嘅數字** | 「147 tests」✅ 我實測 **147 passed / 0 failed**；「`.env.example` 只改一行」✅；「只改 `src/db.rs`」✅；「真 `lt-server` 兩個密碼對比」✅ 我用真 binary 復現到 |
| **冇做過嘅事** | 我**冇** `git add`／`commit`／`push`／`stash`、**冇**刪檔、**冇** `docker compose`、**冇**碰共享叢集 `open-lemontree-postgres-1` |

**點解係「有條件」PASSED**：作者授權範圍內嘅嘢（7 個交付檔 ＋ `.env.example` ＋ `src/db.rs`）我逐項驗過，**全部達標**；但 F-11 係**同一個缺陷家族仍然留喺 repo 另一個檔案**，而嗰個檔案（`docker/RUNTIME_ROLE.md`）本輪屬「零差異」禁區 —— 即係**唔係作者可以自己修嘅範圍**，要協調者另開授權。所以：交付物本身判 PASSED，但**唔應該就此宣稱「F-1 全面解決」**，要講清楚係「主路徑已修，runtime-role 路徑未修」。

## 1. 我本輪自己重跑嘅結果（唔採信作者報告）

| # | 我實跑嘅指令 | 我實測結果 | 對作者宣稱 |
| --- | --- | --- | --- |
| 1 | `cargo fmt --all --check` | ✅ **exit 0**，零 diff | ✅ |
| 2 | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ **exit 0**，零 warning | ✅ |
| 3 | `cargo test --workspace -- --test-threads=1` | ✅ **exit 0**、**147 passed / 0 failed / 0 ignored**（逐 binary 見 §1.1） | ✅「147」對得上 |
| 4 | `cargo test --workspace`（**預設平行**，CI 實際指令） | ⚠️ 我跑 4 次：**2 綠（145／147）＋ 2 紅**（`m00_us_003`：`could not open relation with OID 27519`）；**serial 模式 1/1 綠** | 作者未提 → **F-13** |
| 5 | `cargo test -p lt-foundation --lib` | ✅ **2 passed**（正是 2 個新測試，見 §2 F-1） | ✅ |
| 6 | **mutation 驗證**（把 `#[error]` 字串還原成 baseline 版本） | ✅ 新測試 **1 FAILED**（`db.rs:173` 斷言 `openssl rand -hex 24`）；還原後 sha256 完全一致 | ✅ 證明係真斷言 |
| 7 | **真 `target/debug/lt-server` ＋ 含 `/` 密碼** | ✅ **exit 1**，stderr 含 `DATABASE_URL 無法解析` ＋ `openssl rand -hex 24` ＋ `URL-encode` | ✅ |
| 8 | **真 `target/debug/lt-server` ＋ 正常 hex 密碼** | ✅ **無誤殺**：成功連線 → migration → 「API 已就緒（/health）」 | ✅ |
| 9 | `web-admin`：`npm run typecheck` / `lint` / `test` / `build` | ✅ 全部 exit 0；**12 tests / 12 pass / 0 fail**；build 產出正常 | ✅ |
| 10 | `infra/aws-cdk`：`npx tsc --noEmit` / `npx cdk synth --quiet` / `CI=1 npm test` | ✅ 全部 exit 0；**4 suites / 31 tests / 31 pass** | ✅ |
| 11 | **我自己重寫嘅 link-check**（`/tmp/linkcheck2.py`，regex 含 reference-style + `re.M` + GitHub slug anchor 驗證） | ✅ **26 條相對連結 0 broken**、**5 個 anchor 全過**、**9 個外部 URL 全部 HTTP 200** | ✅（數字口徑見 §2 F-7） |
| 12 | `diff -r /tmp/lt-base-tech-402a .`（排除 `target`／`node_modules`／`reports`／`dist`） | ✅ **禁區零差異**：只有 `.env.example`、`crates/lt-foundation/src/db.rs` 兩個「有改」＋ 5 個「新增交付物」 | ✅ |
| 13 | `diff /tmp/lt-base-tech-402a/.env.example .env.example` | ✅ **只有 1 行改**（line 10：`-base64 24` → `-hex 24`） | ✅ |
| 14 | `diff -r /tmp/lt-base-tech-402a/crates/lt-foundation crates/lt-foundation` | ✅ **只有 `src/db.rs`**；`config.rs`、`tests/**` **逐位元組相同** | ✅ |
| 15 | LICENSE 對官方 `LICENSE-2.0.txt` | ✅ `head -202 LICENSE` vs 官方檔 **0 行差異、11358 B 完全相同**（含**開頭空行**，F-8 已修） | ✅ |

> **如實披露**：本輪我跑咗 `cargo test --workspace` **共 4 次**（2 次平行（其一係故意換成 baseline `db.rs` 跑，證明 F-13 與 402a 無關）、1 次 serial、1 次平行 + 402a code）。第一輪我限制過「最多 1 次」，本輪因為要**分別量度平行／serial**同做 **mutation 證明**，必須多次跑，我先講明而唔隱瞞。總時長全部遠低於 10 分鐘上限，無任何指令被放棄。

### 1.1 `cargo test --workspace -- --test-threads=1` 逐 binary 分布（147）

| crate / test binary | passed |
| --- | --- |
| `lt-accounting` lib / `tests/domain.rs` | 0 / **3** |
| `lt-api` lib / `gen_openapi` bin / `server` bin | 0 / 0 / 0 |
| `lt-api` `tests/api.rs` | **5** |
| `lt-api` `tests/error_envelope.rs` | **3** |
| `lt-api` `tests/m00_us_001.rs` | **8** |
| `lt-api` `tests/m00_us_002.rs` | **9** |
| `lt-api` `tests/m00_us_003.rs` | **12** |
| `lt-api` `tests/m00_us_004.rs` | **18** |
| `lt-api` `tests/m00_us_006.rs` | **18** |
| `lt-api` `tests/m00_us_006_review_fixes.rs` | **1** |
| `lt-api` `tests/m00_us_010.rs` | **14** |
| `lt-api` `tests/m00_us_010_provisioning.rs` | **2** |
| `lt-api` `tests/m00_us_010_review_fixes.rs` | **10** |
| `lt-api` `tests/m00_us_010_shell_provisioning.rs` | **1** |
| `lt-api` `tests/role_guard.rs` / `tests/server_startup.rs` | 0 / **3** |
| `lt-catalog` lib / `tests/csv_io.rs` | 0 / **3** |
| `lt-core` lib / `tests/core.rs` | 0 / **6** |
| `lt-enterprise` lib / `tests/enterprise.rs` | 0 / **3** |
| `lt-events` lib / `tests/events.rs` | 0 / **4** |
| **`lt-foundation` lib（★ 2 個新測試喺度）** | 0 / **2** |
| `lt-foundation` `tests/auth.rs` / `config.rs` / `setup.rs` | **4** / **8** / **8** |
| `lt-identity` lib | 0 |
| `lt-inventory` lib | **2** |
| Doc-tests（9 個 crate） | 全部 0（共 9 行 `test result: ok`） |
| **合計** | **147 passed / 0 failed / 0 ignored** |

- `lt-foundation` = **22**（20 舊 ＋ **2 新**）；全 workspace **145 → 147**，差額**完全等於** 2 個新測試 ✅
- 2 個新測試名（`cargo test -p lt-foundation --lib` 實跑）：
  - `db::tests::m01_foundation_db_url_parse_error_suggests_hex_or_url_encoding` … ok
  - `db::tests::m01_foundation_db_hex_password_url_remains_valid` … ok

### 1.2 我嘅驗證環境（自我隔離，零污染）

| 項目 | 我做乜 |
| --- | --- |
| 資料庫 | 自起 throwaway 容器 `lt-review-pg-402a-r2`（`postgres:16-alpine`，`127.0.0.1:55442`，密碼＝48 hex），**收工已 `docker rm -f`**；**冇**寫過共享叢集 `open-lemontree-postgres-1:5433` 任何一行 |
| 密碼 | 全部用我自己產生嘅 48-char hex；冇用、亦冇讀過任何共享叢集密碼 |
| `pg_roles` 快照 | 測試前後 **18 → 18**（冇新增 cluster 級 role） |
| 已知殘留 | 容器內殘留 **2 個 `lt_test_*` schema**（`lt_test_*` 唔 drop 嘅既有問題）＋ `lt_app` role —— 全部隨容器刪除，**冇外洩到任何共享環境** |
| `docker compose` | **冇用過**（任務禁止） |
| 交付檔 | **一個都冇改**（只用 `diff`／`grep`／唯讀）；mutation 只動過 `crates/lt-foundation/src/db.rs`，而且**已還原並用 sha256 證明** |

## 2. F-1 ～ F-10 逐條覆核

| # | 第一輪結論 | 本輪我嘅實測 | 判定 |
| --- | --- | --- | --- |
| **F-1** | HIGH：指南教 `openssl rand -base64 24`，38.4% 產生含 `/` 密碼令 API 起唔到，排解冇覆蓋 | **四個子項全部實測通過**（見 §2.1） | ✅ **通過** |
| **F-2** | MEDIUM：DoD-2 第 3 項（插件上手指南）＋ DoD-3（企業支援說明頁模板）未交付，且 `guides/README.md` 冇交代 | `guides/README.md:8-13` 新增「TECH-402 範圍聲明」，逐字對 `docs/backlog.md:218-230`：DoD-1 四檔 ✅ 已交付、DoD-2 兩份指南 ✅ 已交付、DoD-2 第三項 ⏳ 待 `M00-US-007`、DoD-3 ⏳ 待 `M00-US-008`（backlog TECH-402 依賴正正就係 `M00-US-007, M00-US-008` ✅ 一致）。**指向 `pos-terminal/**`／插件框架／企業支援頁嘅連結數 = 0** | ✅ **通過**（降為 INFO） |
| **F-3** | LOW：疑難排解標題承諾 exit 78，但 (a) `POSTGRES_PASSWORD` 佔位唔會 fail-fast、(b) URL 解析錯誤係 exit 1 | `guides/self-host-5min.md:95-113` 現分兩段：heading 改成「必要變數缺失或 JWT 佔位值」，明寫 exit 78 只適用於「缺少 `DATABASE_URL`／`LT_JWT_SECRET`、JWT 過短或沿用佔位值」，並明寫「`POSTGRES_PASSWORD` 缺失會由 Compose 插值先拒絕；API 不會檢查它是否沿用示例文字」、以及「URL 解析或連線失敗則在資料庫啟動階段以退出碼 `1` 中止，**不是 `78`**」。逐條對 `crates/lt-foundation/src/config.rs`：`REQUIRED_KEYS=["DATABASE_URL","LT_JWT_SECRET"]`、`MIN_JWT_SECRET_LEN=32`、`PLACEHOLDER_SECRETS` 4 個、`EXIT_CONFIG_ERROR=78`、**冇任何 `POSTGRES_PASSWORD` 檢查** —— **全部吻合** | ✅ **通過** |
| **F-4** | LOW：CE 授權路徑清單冇涵蓋 `README.md`／`ENGINEERING.md`／`.github/**`／`reports/**` | `LICENSE:219-232` 現已明列 `crates/**`、`web-admin/**`、`infra/**`、**`.github/**`**、`docker/**`、`openapi/**`、`prototype/**`、`scripts/**`、`spikes/**`，加 root `Cargo.toml`／`Cargo.lock`／`.dockerignore`／`.env.example`／`docker-compose.yml`／`docker-compose.runtime-role.yml`／**`README.md`**／**`ENGINEERING.md`**，並明寫 `docs/**`、`guides/**`、**`reports/**`** ＋ `CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`。我用 `test -e` 逐個路徑核，**全部存在** | ✅ **通過** |
| **F-5** | LOW：`SECURITY.md:42` 讀落似「已有死信處理／scoped API token」 | `SECURITY.md:42` 現寫：「…**計劃中（M00-US-007，尚未實作）**的指數退避重試、**死信處理**、**Scoped Plugin API Token** 與插件外部輸入驗證，落地後同屬安全審核範圍」。我**自己查 repo**：`grep -rn -i 'dead.?letter\|死信\|scoped.*token' crates/ web-admin/src` → 只有 `crates/lt-api/src/routes/accounting.rs:1,21` 註明「M07 的 Scoped Plugin Token 可對此 trait 提供實作；CE 直接使用真 RBAC」→ **確實未實作**，而文件已誠實標示「計劃中」✅ | ✅ **通過** |
| **F-6** | INFO：`#/w/setup` 唔係真 hash route | 我 `grep -n '#/w/' guides/` → **NONE**；現行文為「健康後開啟 `https://${DOMAIN_NAME}`；Web 會按 `/api/v1/setup/status` 自動顯示初始化精靈或登入頁」—— **唔精確嘅 URL 已移除**，F-6 實質已修 | ✅ **已修**（作者講「唔需改」係指唔需加新 route） |
| **F-7** | INFO：外部 URL 口徑 9 vs 作者 7 | 我重數：**5 條 markdown link**（全部喺 `CODE_OF_CONDUCT.md`）＋ **4 條裸 URL**（`LICENSE` 兩條 apache.org、`CODE_OF_CONDUCT` 的 developercertificate.org、github repo）= **9 條不重複外部 URL**，全部 `curl` → **200**。純統計口徑，**唔係缺陷** | ✅ **同意唔需改** |
| **F-8** | INFO：LICENSE 少咗官方開頭空行 | `head -c 40 LICENSE \| xxd` → **首 byte = `0x0a`（空行）**；`diff 官方 LICENSE-2.0.txt <(head -202 LICENSE)` → **0 行差異**、**11358 B 完全相同** | ✅ **已修** |
| **F-9** | INFO：`reports/M00-US-005a/b-review.md` 同 baseline 唔同 | 我重跑 `diff -rq`：仍然只係**呢 2 個檔**唔同，**作者零改動**（baseline 副本較新，屬快照時序差異）；加上我自己新增嘅 `reports/TECH-402a-review.md` | ✅ **同意唔需改** |
| **F-10** | LOW：CONTRIBUTING 話「以下指令與 ci.yml 對齊」過度概括 | `CONTRIBUTING.md:44` 現精確區分：「以下 Rust 三項、Web `typecheck`／`lint`／`test`，以及 CDK `synth`／`test` 與 `.github/workflows/ci.yml` 對齊。`npm run build`、CDK 的 `npx tsc --noEmit` 及 `shellcheck` 是額外建議的本機檢查，**目前 CI 沒有執行這三項**」。我逐行對 `.github/workflows/ci.yml`：rust job = `cargo fmt --all --check`／`cargo clippy --workspace --all-targets -- -D warnings`／`cargo test --workspace` ＋ OpenAPI 生成＋`git diff --exit-code`＋Redocly lint；frontend job = `npm ci`＋`typecheck --if-present`＋`lint --if-present`＋`test --if-present`；cdk-synth job = `npm ci`＋`npx cdk synth --quiet`＋`CI=1 npm test -- --watchAll=false` —— **三段全部吻合，冇一句多講或少講** | ✅ **通過** |

### 2.1 F-1 細項（四個子項逐一實測）

**① 指南唔准再出現 `-base64 24`**

```bash
$ grep -rn 'base64' LICENSE CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md guides/ .env.example
guides/self-host-5min.md:38:  …base64 字母表含 `/` 與 `+`，其中 `/` 會破壞 URL authority 並令解析失敗…
guides/self-host-5min.md:110: …（例如 base64 的 `/`；`@`、`:` 亦有特殊含義）…
.env.example:10:# PostgreSQL 密碼（必填）。建議：openssl rand -hex 24（base64 含 / 會令 DATABASE_URL 解析失敗）。
```
→ **冇一處再教用 `-base64 24`**；剩低 3 處全部係**解釋 base64 為何危險**（正確）。指令已全部改成 `openssl rand -hex 24`（`self-host-5min.md:34`、`:43`、`:143`、`.env.example:10`）。

**② 疑難排解真係覆蓋「DATABASE_URL 無法解析」** —— ✅ `guides/self-host-5min.md:108-113` 新增獨立小節「### 啟動中止：DATABASE_URL 無法解析」，寫明 exit code `1`、`/`／`@`／`:`、`openssl rand -hex 24`、URL-encode，同埋「更換 `.env` 密碼時必須同步變更資料庫內的帳號密碼」。

**③ 真 `lt-server` ＋ 含 `/` 密碼**（我自己 build 嘅 `target/debug/lt-server`）

```bash
$ env DATABASE_URL='postgres://lemon:ab/cd@127.0.0.1:55442/lemon' \
      LT_JWT_SECRET='0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef' \
      ./target/debug/lt-server ; echo "EXIT=$?"
…
WARN  lt_server: 資料庫尚未就緒，重試中 attempt=1 max=30 error=DATABASE_URL 無法解析：error with configuration: invalid port number；密碼可能含未編碼嘅 URL 特殊字元（`/`、`@`、`:`）；請改用 `openssl rand -hex 24` 或對密碼做 URL-encode
ERROR lt_server: 資料庫連線／migration 失敗，啟動中止 error=DATABASE_URL 無法解析：…（同上）
stderr: 啟動中止：DATABASE_URL 無法解析：error with configuration: invalid port number；密碼可能含未編碼嘅 URL 特殊字元（`/`、`@`、`:`）；請改用 `openssl rand -hex 24` 或對密碼做 URL-encode
EXIT=1
```
→ ✅ **exit code 1**；訊息同時含 **`openssl rand -hex 24`** 同 **`URL-encode`** 兩樣指向性提示，仲列出 `:`／`@`。

**④ 真 `lt-server` ＋ 正常 hex 密碼（唔可以誤殺）**

```bash
$ env DATABASE_URL='postgres://lemon:0123456789abcdef0123456789abcdef0123456789abcdef@127.0.0.1:55442/lemon' \
      LT_JWT_SECRET='0123…' LT_BIND_ADDR='127.0.0.1:18099' ./target/debug/lt-server
INFO lt_server: 資料庫連線成功 attempt=1 migrate=true
INFO lt_server: 資料庫連線成功 attempt=1 migrate=false
INFO lt_server: Open LemonTree API 已就緒（/health） addr=127.0.0.1:18099 jwt_ttl_seconds=86400
```
→ ✅ **完全唔會被新檢查誤殺**：一路去到 migration + 啟動就緒（我用 `timeout 45` 收尾，exit 124＝仍在運行）。

**⑤ mutation 驗證（兩個新測試係咪真斷言）**

```bash
$ cp crates/lt-foundation/src/db.rs /tmp/lt402a-r2-db.rs.bak
$ shasum -a 256 crates/lt-foundation/src/db.rs
c801fcf81b2e45f0edfb406435177e8a0f7a8d6596f0b0d8bfd7d905439845e5
# 把 #[error(...)] 還原成 baseline 版本「DATABASE_URL 無法解析：{0}」
$ cargo test -p lt-foundation --lib
running 2 tests
test db::tests::m01_foundation_db_url_parse_error_suggests_hex_or_url_encoding ... FAILED
test db::tests::m01_foundation_db_hex_password_url_remains_valid ... ok
---- stdout ---- panicked at crates/lt-foundation/src/db.rs:173:9:
DATABASE_URL 無法解析：error with configuration: invalid port number
test result: FAILED. 1 passed; 1 failed
# 還原
$ cp /tmp/lt402a-r2-db.rs.bak crates/lt-foundation/src/db.rs
$ shasum -a 256 crates/lt-foundation/src/db.rs
c801fcf81b2e45f0edfb406435177e8a0f7a8d6596f0b0d8bfd7d905439845e5   # ← 同 mutation 前完全一致
$ diff /tmp/lt402a-r2-db.rs.bak crates/lt-foundation/src/db.rs && echo IDENTICAL
IDENTICAL
```
→ ✅ **測試 1 係真斷言**（還原訊息即紅）；**測試 2 亦係真斷言**（守「hex 密碼唔可以被誤殺」嘅迴歸網，會喺程式碼加入 URL 拒絕邏輯時紅）；**還原已用 sha256 ＋ diff 雙重證明** ✅
→ ⚠️ 補充一個**口徑修正**：測試 2 **唔係**測新訊息，佢守嘅係「唔誤殺」。所以「2 個測試都保護新訊息」係講多咗；準確講法係 **1 個守訊息、1 個守迴歸**。

**⑥ `.env.example` 只差一行 ＋ `crates/lt-foundation` 只差 `src/db.rs`**

```bash
$ diff -u /tmp/lt-base-tech-402a/.env.example .env.example
@@ -7,7 +7,7 @@
 # 本檔只放佔位值；真實密碼／密鑰一律唔會寫入會提交的檔案。
 # ── 必要 ───
-# PostgreSQL 密碼（必填）。建議：openssl rand -base64 24
+# PostgreSQL 密碼（必填）。建議：openssl rand -hex 24（base64 含 / 會令 DATABASE_URL 解析失敗）。
 POSTGRES_PASSWORD=replace-with-a-strong-database-password
```
→ ✅ **淨係 line 10 一行改**（`diff | grep -c '^[<>]'` = 2 = 一 `-` 一 `+`）。

```bash
$ diff -r /tmp/lt-base-tech-402a/crates/lt-foundation crates/lt-foundation
Only in …/lt-foundation/src: db.rs       ← 只有 db.rs 不同
```
→ ✅ `src/config.rs`、`tests/{auth,config,setup}.rs` **逐位元組相同**（`diff -r` 零輸出）。`src/db.rs` 嘅差異**只有兩樣**：line 27 嘅 `#[error(...)]` 字串（真 thiserror 實作，唔係註釋）＋ 新增 `#[cfg(test)] mod tests`。其餘 `DbError` 變體（`無法連線 PostgreSQL`、`資料庫 migration 失敗`）**一字未改**。

## 3. 第二輪新發現

| # | 嚴重度 | 位置 | 問題 | 復現指令 | 我實測輸出 | 影響 | 建議修法 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **F-11** | **MEDIUM** | `docker/RUNTIME_ROLE.md:14` ＋ `docker-compose.runtime-role.yml:9` | **F-1 嘅同一失效模式喺 least-privilege runtime-role 路徑仍然存在**：RUNTIME_ROLE.md 仍然叫 operator 用 `openssl rand -base64 24` 產生 `LT_APP_DB_PASSWORD`，而 override 檔第 9 行**原樣插值**：`DATABASE_URL: postgres://lt_app:${LT_APP_DB_PASSWORD}@postgres:5432/${POSTGRES_DB:-lemon}`。而**新指南 `self-host-5min.md:143` 寫「可用 `openssl rand -hex 24` 產生 48 個 URL-safe hex 字元」** —— 即係**同一件事，兩份文件講法相反**（指南 hex、被指南引導去讀嘅 RUNTIME_ROLE.md base64） | `grep -n 'base64' docker/RUNTIME_ROLE.md` → `14: LT_APP_DB_PASSWORD=<由 openssl rand -base64 24 產生的獨立密碼>`；`grep -n 'DATABASE_URL' docker-compose.runtime-role.yml` → `9: DATABASE_URL: postgres://lt_app:${LT_APP_DB_PASSWORD}@postgres:5432/...`；命中率（我實跑 2 次）：`for i in $(seq 1 3000); do openssl rand -base64 24; done \| grep -c /` → **1224/3000 = 40.8%**；逐個抽樣數法（另一輪 3000 次）→ **1178/3000 = 39.27%**；理論值 1−(63/64)^32 = **39.6%**（24 bytes = 32 個滿 6-bit 字符，字符集均勻） | operator 照 RUNTIME_ROLE.md 做 → 約 **40%** 機率 `lt_app` runtime 連線直接 parse 失敗、API 起唔到；而且**錯誤訊息會指向 owner 密碼**（`db.rs` 同一個 error variant），令排解方向錯（以為係 `POSTGRES_PASSWORD` 問題） | **兩個選項（我推薦 A）**：<br>**A（推薦）** —— 開授權改 `docker/RUNTIME_ROLE.md:14` 一行為 `openssl rand -hex 24`（同 `.env.example`／指南一致），成本 1 行、零風險；因為 `docker/**` 本輪屬「零差異」禁區，**要協調者明確開授權**。<br>**B** —— 維持禁區，改喺**指南內**加一句醒目提示（例如 §6 step 1 加「⚠️ `docker/RUNTIME_ROLE.md` 嘅 base64 範例已被此處 hex 指示取代，請以 hex 為準」），並在 `SECURITY.md`／`guides/README.md` 標記該文件待更新 —— 成本 0 個禁區檔，但**兩份文件仍然矛盾**。 |
| **F-12** | INFO | `crates/lt-api/src/bin/server.rs`（重試迴圈）＋ `crates/lt-foundation/src/db.rs:27` | **URL parse 錯誤係永久性錯誤，但 server 仍然重試 30 次 × 2s**：我實測由 `12:26:09` 到 `12:27:07` = **約 58 秒**先 exit 1，而且 58 秒內重複印 30 次同一段錯誤（每次都叫 operator 改 hex） | `env DATABASE_URL='postgres://lemon:ab/cd@127.0.0.1:55442/lemon' LT_JWT_SECRET='0123…' ./target/debug/lt-server` → 30 條 `WARN … attempt=1..30`，然後 `啟動中止…` | 訊息本身已經 actionable，但**要等 1 分鐘**先見到最後一行（喺 CI／k8s 就係多 1 分鐘 crash-loop）；30 條重複 WARN 亦增加 log 噪音 | 建議：`connect()` 遇到 `InvalidUrl`（或任何 `FromStr` 失敗）時**唔重試**，即時 exit 1。屬**改 `crates/lt-api`**，超出本輪授權（`crates/**` 只有 `lt-foundation/src/db.rs` 准改），所以我只記錄唔動手 |
| **F-13** | INFO | `crates/lt-api/tests/m00_us_003.rs`（測試隔離） | **`cargo test --workspace`（CI 嘅實際指令）喺預設平行模式有 flake**：我 4 次入面 **2 次紅**，都係同一個錯 `could not open relation with OID 27519`（`m00_us_003` 的 custom-field schema 測試）—— 典型的「同 binary 內多個 thread 對同一 DB 做 DDL，plan cache 引用咗已被重建嘅 relation」；`--test-threads=1` **1/1 綠** | `TEST_DATABASE_URL=… CI=1 LT_PROVISION_PSQL=scripts/psql-direct-docker.sh cargo test --workspace` → 2/4 紅（`m00_us_003` OID error）；加 `-- --test-threads=1` → 1/1 綠、147 passed | **唔係 402a 造成**（證據見下）；但代表 CI 可能「隨機紅」，而作者報告嘅「147 全綠」係 serial／好運情況 | 屬既有測試隔離缺陷（可配 `common::TestDb` 每測獨立 schema ＋ DDL 互斥）。**建議唔喺 402a 修**（超出授權），但要喺 ENGINEERING／CONTRIBUTING 記一筆，或另開 task |
| **F-14** | INFO | `infra/aws-cdk/cdk.out/`、`infra/aws-cdk/cdk.context.json` | 工作樹內殘留 **gitignored 嘅 synth 產物**（`cdk.out/` ＋ `cdk.context.json`），係作者／rsync 帶入 | `ls infra/aws-cdk/cdk.out infra/aws-cdk/cdk.context.json`；`infra/aws-cdk/.gitignore` 已列 `cdk.out/`、`cdk.context.json` | **唔會**入版本庫（已 gitignore），但會令人誤以為 repo 有額外狀態；`cdk.context.json` 內含 account id `<aws-account-id>` 同 region `ap-southeast-1` | 可唔理；若想乾淨，`rm -rf infra/aws-cdk/cdk.out infra/aws-cdk/cdk.context.json`（**唔影響**交付） |

### 3.1 F-13「與 402a 無關」嘅證明（我特登做咗對照實驗）

| 實驗 | 代碼 | 指令 | 結果 |
| --- | --- | --- | --- |
| 對照 A | **baseline** `db.rs`（把 402a 個改動完全還原，sha256 會變） | `cargo test --workspace`（平行） | ✅ **exit 0、145 passed、0 failed**（`m00_us_003` 綠） |
| 對照 B | **402a** `db.rs`（還原後） | `cargo test --workspace`（平行） | ✅ **exit 0、147 passed、0 failed**（`m00_us_003` 綠） |
| 觀察 | 兩者都係**同一個** `m00_us_003.rs`、同一個 DB、同一個 `migrations/` | — | 402a 喺整個 Rust workspace **唯一**改動係一個錯誤訊息字串，**唔可能**影響 DDL／OID 行為；同一個 OID 錯亦喺**冇換碼**嘅情況出現過 → 屬既有測試隔離缺陷，**唔係 402a 迴歸** |

### 3.2 新錯誤訊息有冇洩漏敏感資料？（第 ⑪ 項）

我專門用**真 binary** 掃咗 5 條錯誤路徑，密碼一律用可識別字串 `SuperSecret123`：

| 輸入 `DATABASE_URL` | 落到邊條錯誤路徑 | 輸出有冇 `SuperSecret123`？ |
| --- | --- | --- |
| `postgres://lemon:SuperSecret123@127.0.0.1:55442/lemon`（密碼啱、DB 端拒絕） | `無法連線 PostgreSQL：error returned from database: password authentication failed for user "lemon"` | ❌ **冇**（只出 user 名，唔出密碼） |
| `postgres://lemon:SuperSecret123@127.0.0.1:notaport/lemon` | `DATABASE_URL 無法解析：error with configuration: invalid port number`（新訊息） | ❌ **冇**（只出 parse 原因，唔回顯 URL） |
| `mysql://lemon:SuperSecret123@127.0.0.1:3306/lemon` | `環境變數 DATABASE_URL 格式錯誤：必須以 postgres:// 或 postgresql:// 開頭（例：postgres://lemon:lemon@postgres:5432/lemon）` → **exit 78** | ❌ **冇**（唔回顯實際值） |
| `postgres://lemon@127.0.0.1:55442/lemon`（無密碼） | `password authentication failed for user "lemon"` | ❌ **冇** |
| `postgres://lemon:p@ss word@127.0.0.1:55442/lemon` | `password authentication failed for user "lemon"` | ❌ **冇** |

→ ✅ **新錯誤訊息冇洩漏敏感資料**：`{0}` 只帶 sqlx 嘅解析原因（`invalid port number`），唔帶 URL 本體、唔帶密碼。`.env.example` 新增嘅註解亦只講「base64 含 /」，**冇**任何實際密碼。

### 3.3 其他錯誤路徑有冇被改動？

- `crates/lt-foundation/src/db.rs` 嘅 `diff` **只有 line 27 一行** ＋ 新 test module；另外兩個 error variant（`無法連線 PostgreSQL`、`資料庫 migration 失敗`）**一字未改** ✅
- `crates/lt-api/src/bin/server.rs`（exit 78／exit 1 邏輯）**零差異** ✅
- `crates/lt-foundation/src/config.rs` **逐位元組相同** ✅ → exit code 行為完全冇變
- 唯一改變嘅 exit 相關行為：**冇**。新訊息只改 `Display` 內容，唔影響 exit code（同 F-3 描述一致：URL parse 錯誤一直係 exit 1）

## 4. 本輪未驗證／無法驗證項（如實列出）

| # | 項目 | 點解驗唔到 |
| --- | --- | --- |
| 1 | **真 `docker compose up -d` 5 分鐘起機、三個 service healthy** | 任務明令禁止 `docker compose`。我用「compose 檔逐項核對 ＋ 真 `lt-server` binary 對住真 PostgreSQL 起 API」代替（§2.1 ③／④ 已證明 API 層行為），**但冇真跑過 compose 層** |
| 2 | **真 AWS `deploy → /health 200 → destroy`** | 本機無 AWS 憑證；作者喺 `guides/aws-cdk-deploy.md:5` 明寫「未執行真 AWS 部署」—— 標示**誠實** ✅。我只驗到 typecheck／synth／CDK Assertions（31 tests）層面 |
| 3 | **Redocly OpenAPI lint** | `npx --yes @redocly/cli@2` 被本機 classifier 判「外部套件」攔截（第一輪已記錄）。替代驗證：`cargo run -p lt-api --bin gen-openapi` 產生嘅 spec 同 repo 內 `openapi/openapi.json` **0 漂移**（第一輪已做） |
| 4 | **真 PostgreSQL 密碼政策層面**（如 `password_encryption`、TLS） | 超出本任務範圍 |
| 5 | **`docker/RUNTIME_ROLE.md` 嘅 runtime-role 實際 provisioning** | 需要真 `docker compose` ＋ 真既有 volume；任務禁止 `docker compose`。我用檔案級核對（同一個 raw interpolation 模式）確認風險存在 |
| 6 | **作者報告內其餘未被派工要求覆核嘅聲稱** | 本輪派工只要求覆核指定項目；我對冇被要求嘅部分唔作額外背書 |

## 5. 結論（同收口建議）

**判定：PASSED（有條件）** —— 相對第一輪嘅 **FAILED**，阻塞項 F-1 已經喺**作者授權範圍內**修好並經我獨立驗證：

- ✅ **F-1 修好而且係真修**：唔係改個字眼，係 (a) 產密碼指令改 hex；(b) 真 binary 嘅錯誤訊息改成帶 `openssl rand -hex 24` ＋ `URL-encode` 指向；(c) 疑難排解新增獨立小節；(d) **兩個新測試係真斷言**（我用 mutation 證明，之後 sha256 證明還原）。
- ✅ **F-2／F-3／F-4／F-5／F-10 全部實測通過**；F-6／F-8 實測已修；F-7／F-9 我同意作者「唔需改」。
- ✅ **147 tests 全綠**（serial）、fmt／clippy 全綠、`web-admin` 12/12、`aws-cdk` 31/31、**26 條相對連結 0 broken**、**9 個外部 URL 全 200**、**禁區零差異**、`.env.example` 只改 1 行、`crates/lt-foundation` 只改 `src/db.rs`、LICENSE Apache 正文**逐位元組相同**（連開頭空行都補返）。
- ✅ **新錯誤訊息零敏感資料洩漏**、其他錯誤路徑嘅 exit code／訊息零改動。

**但收口前請處理 1 條 MEDIUM**：

> **F-11**：`docker/RUNTIME_ROLE.md:14` 仍然叫用 `openssl rand -base64 24` 產生 `LT_APP_DB_PASSWORD`，而 `docker-compose.runtime-role.yml:9` 原樣插值入 URL → **約 39% 機率 runtime-role 路徑一樣會壞**，而且新指南寫 hex、RUNTIME_ROLE.md 寫 base64，**兩份文件互相矛盾**。因為 `docker/**` 本輪係「零差異」禁區，**要協調者開授權**先改得（我推薦：開 1 行授權 → 改 `RUNTIME_ROLE.md:14` 為 hex）。

**另外 3 條 INFO 唔阻塞**，但建議記低：
- **F-12**：URL parse 錯誤唔應該重試 58 秒（改 `crates/lt-api` 超出本輪授權）。
- **F-13**：`cargo test --workspace` 預設平行模式有既有 flake（我 4 次 2 紅、serial 1/1 綠），**與 402a 無關**（我做过對照實驗），但 CI 可能隨機紅。
- **F-14**：工作樹殘留 gitignored 嘅 `cdk.out/`、`cdk.context.json`（不影響交付）。
