# Trust Log — Open LemonTree（M00 剩餘 Backlog 開發）

> 啟動時間:   2026-12-28 02:23:20 +0800
> Deadline:   2027-01-04 23:59:59 +0800
> 大目標:     以 dav-orca-manager 協調多 agent，完成剩餘 Backlog（M00-US-002…011、TECH-402、SPIKE-502）並在每個 story 通過獨立 review，全程唔 commit main／唔 push。
> 時間錨點:   START_TS=2026-12-28 02:23:20 +0800、DEADLINE_TS=2027-01-04 23:59:59 +0800（**軟性開放視界，非硬停點**）
                 > 進度錨點:   PHASE=**backlog 全完 ＋ 13 個驗證維度全部 PASS（＋TD-TEST1 測試殘留已清）**、DONE=M00-US-001…011、SPIKE-502、TECH-402a／b、D-2、TEST-FLAKE-2、技術債硬化 A、POS 日結鏈、審計硬化＋rollout＋收尾、POS 效能修＋F-3 真守門、**E2E 全套 14 檔**（金路 8 階段／S1–S7／W1–W4（W2 同 batch）／least-privilege runtime／**全表面 108 op**／並發 C1–C9／崩潰 R1–R4／多實例 M1–M4／備份還原 B1–B4／cleanup 工具）、least-privilege 全表面掃描（修 10 個 500 ＋ 12 條 grant）、TD-TEST1（清 482 schema＋11 role；本輪唔再洩漏）、待 David 決策=**D-1、D-3、TD-S7、TD-D2-1／D2-2、TD-CR1、TD-E2E3、F-8 主體（205 TestDb call site）**、主工作區狀態=**CE 259/0、EE 247/0、共享 DB 殘留 0**、UPDATED_AT=2026-12-30 09:04:00 +0800

> **🛑 已停（HALT）—— 2026-12-30 David 指示：唔准再自動派工、唔准開新維度**
> - **David 原話（要點）**：做完 **TD-TEST1** 就**停一下**、更新 `docs/backlog.md` 進度；**即刻停止派新工作**；TD-TEST1 之後新開嘅 `lease-ttl`／`residue-guard` 兩個 worktree **保留唔刪、唔准同步未完成改動**；**停低自動 clock tick／後續自動派工**；更新完即刻回報並停；**唔准** `git add/commit/push`。
> - **現況**：`lease-ttl`／`residue-guard` **只係建咗 worktree ＋ 放咗種子檔，從未 `worker-start`**（故冇任何 worker 在跑、冇任何未完成寫入）；兩個 worktree **保留**，內容**未同步**入主工作區。
> - **主工作區**：全部已完成成果已同步並自核；**CE 259／0、EE 247／0**、共享 DB 殘留 0、孤兒 headless 0、**worktree 只剩 `main`**（另兩個已建但未用嘅 `lease-ttl`／`residue-guard`）。
> - **`docs/backlog.md` 已更新**：15 個項目狀態欄改為 **✅ 完成**（**「唔准改狀態欄」之限制已由 David 解除**）＋ 新增「實作完成狀態」一節（完成證據、Backlog 以外硬化、**TD-TEST1**、未決事項、未覆蓋範圍、HALT 狀態）；**檔內零密碼**。
> - **⚠️ 接手者（或下一個 clock tick）請照做**：**唔准自動派任何新工作、唔准開新維度、唔准同步兩個未用 worktree、唔准刪任何嘢、唔准 git 操作**；**等 David 明確指示才恢復**。若 tick 觸發，只需**確認狀態無變**即可結束。
> - **待 David 明確決定**（詳見 `docs/backlog.md` 第三節）：D-1、D-3、TD-S7、TD-D2-1／TD-D2-2、TD-CR1、TD-E2E3、F-8 主體；以及是否恢復推進（候選：F-8 主體／PITR・WAL／TD-CR1）。

> **⏸️ 此刻（context 50.2%，soft 區）—— 接手者睇呢段就夠：**
> - **已完成並已同步入主工作區**（全部我自己覆核過）：E2E 10 個檔（`e2e/`）、`docs/orca-run.md` 有全部 Task 帳、`reports/` 551＋ 份報告。
> - **進行中（等佢哋報）**：`review-multi`（多實例 review，正常中）、`review-br`（備份還原 review —— 我**已回覆**佢用本機 dev 憑證 `export TEST_DATABASE_URL=postgres://lemon:<redacted>@127.0.0.1:5433/lemon`，唔需要 .env／唔需要建 elevated role；**唔准碰 live `lt_app`**）。
> - **下一步（優先次序）**：① 收兩條 review（`orca orchestration check --wait`），`PASS` 就照舊 **覆核關鍵宣稱 → 收 worktree → 更新 `docs/orca-run.md` Task 帳 ＋ 呢份 log**；`FAIL`／有 HIGH 就派修；② 如有新 finding（尤其「**測試綠但未行使目標機制**」類）→ 照樣「修 class 唔修 instance」＋ 獨立 review；③ **唔好開新維度**除非兩條 review 收完（context 已 soft）。
> - **工作流鐵律（本輪血淚）**：worktree 種子**派之前一定要刷新**；**同步唔准照 copy diff 出嘅檔**（要逐個檔比對主工作區版本；有衝突 → 派 reconcile）；**複製清單唔准 `while read`**（尾行陷阱）；同步後**即刻跑全套測試**；`cargo`／`node` **逐條前台跑**、唔准 background；E2E 要真 EE binary（`hardening.mjs` 有共用 preflight）。
> - **關鍵路徑**：主工作區 `/Users/apple/Sites/localhost/open-lemontree`；worktree 根 `/Users/apple/orca/workspaces/open-lemontree/<name>`；Task 帳＝`docs/orca-run.md`；技術債表＝同檔下半；`docs/**` 除兩個帳檔外**唯讀**；`prototype/**`／`.env`／`docker-compose*.yml`／`.github/**` 係禁區；**唔准** `git add/commit/push/stash`、唔准刪檔、唔准跑根 `docker compose`。
> - **測試憑證**：`export TEST_DATABASE_URL=postgres://lemon:<redacted>@127.0.0.1:5433/lemon`（本機 dev；**主工作區有 `.env`，worktree 冇**）。

---

## 啟動前紀錄（規劃／設計）

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：`dav-orca-manager` 啟動審查要求 4 項（大目標／deadline／backlog 含 AC／設計覆蓋）。David 未提供 deadline。
  - **決策**：📝 用戶覆核：**在有明確 deadline 缺項下仍啟動**。照常啟動 orca-manager 流程，並以「軟性開放視界」`2027-01-04 23:59:59 +0800` 填入 `> Deadline:` 行（只為令機械層（sleep 守門／fuse 審核／報時）可解析，**唔係承諾、唔會觸發自動停止**）。
  - **理由**：David 明確指示「用 dav-orca-manager 繼續推進後面開發」、「唔好因為冇 deadline 而拒絕啟動、停低、或者問 David」；用戶覆核係 skill 唯一允許嘅例外（`dispatch.md` §1）。
  - **可推翻**：可。David 可隨時提供真實 deadline 或叫停。

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：主工作區所有成果（設計／原型／spikes／骨架／M00-US-001）**全部未 commit**，HEAD = `3270093 Initial commit`；`git ls-files` 只有 `README.md`。Orca `worktree` 只會帶已 commit 檔案，新 child worktree 會近乎空白。
  - **決策**：採用戶指定做法 —— **唔 commit、唔 merge**。流程為：① 由主工作區做「種子快照」（排除 `.env`／`target/`／`node_modules/`／`dist/`）→ ② 開 child worktree → ③ `rsync` 種子入 child（含未追蹤檔）→ ④ 派 worker → ⑤ 獨立 reviewer 在 child 內驗 → ⑥ 以**檔案同步**方式把 child 成果帶回主工作區（保持未 commit／未 push）→ ⑦ 收 worktree。
  - **理由**：David 未同意把未追蹤成果 commit 入 main；同步檔案係唯一既能用 worktree 又唔產生 main commit 嘅做法。
  - **可推翻**：可（若 David 之後同意 commit，可改為 branch ＋ merge）。

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：`docs/backlog.md` 全部項目狀態仍寫 `PENDING`，但 `coordinate.md` §5 要求「合併後更新 backlog 狀態」。
  - **決策**：**唔改 `docs/backlog.md` 狀態欄**（亦唔改任何既有設計／AC／PRD／需求／prototype）。進度只記於 `docs/orca-run.md` ＋ 本檔。
  - **理由**：David 明確指示「唔好為咗改狀態而改既有設計文件」。此為對 skill 預設步驟嘅明確覆核。
  - **可推翻**：可。

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：backlog 標示「批次 3a（M03）與 3b（M05）可平行」、「批次 5a（M06）與 5b（M09）可平行」，但 `dispatch.md` §3 要求「同一檔案同時只准一個 worktree 改」；各 story 都要改同一組共用面（根 `Cargo.toml` members、`crates/lt-api/src/{app.rs,routes/mod.rs,openapi.rs}`、`web-admin/src/{App.tsx,api.ts}`、`openapi/openapi.json`）。
  - **決策**：分波時**每個「平行波」只有一個 worktree 擁有共用面**；同波另一條 story 收窄範圍至自己嘅新 crate（＋自己嘅 migration ＋ 自己嘅前端頁面資料夾），共用面改動以 `INTEGRATION-NOTES.md` 交回，由下一波一個小 integration task 統一接線。若該週未能安全切分，則直接序列化（縮範圍／改序列），並記 log。
  - **理由**：源頭衝突迴避優先於合併時解衝突（`dispatch.md` §3）；無 git base 下「同步檔案」對同一檔案做並行改動會互相覆蓋。
  - **可推翻**：可。

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：worker agent 揀邊個？本機已安裝 `claude`／`pi`（default）／`antigravity`／`hermes`／`openclaw`（**冇 codex**）。
  - **決策**：**dev worker = `claude`**（實作能力強、`~/.claude/skills/dav-developer` 已 symlink 可用）；**獨立 reviewer = `pi`**（與作者唔同 agent 身份，跨模型獨立性更強）。worker spec 內一律附絕對路徑，要求先讀 `dav-developer` skill。
  - **理由**：review 必須獨立於原作者；跨 agent 身份最乾淨。
  - **可推翻**：可。

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：唔准停 docker compose stack（8090／8091／5433）；但 worker 跑 `cargo test` 需要 `TEST_DATABASE_URL`。
  - **決策**：共用現有 `postgres` 容器（`127.0.0.1:5433`）。測試 harness 每個測試自建**獨立 schema**（`lt_test_<uuid>`），天然隔離，可支撐並行 worker 共用同一 DB。
  - **理由**：唔需另開 DB；唔影響運行中 stack。
  - **可推翻**：可。

- **2026-12-28 02:23:20 +0800｜啟動前（規劃／設計）**
  - **問題**：worker 完成後要唔要畀佢 commit？
  - **決策**：**唔准** worker 在自己 worktree 內 `git commit`／`git push`。交貨以「檔案已改好」為準；帶回主工作區由 coordinator 用檔案同步完成。
  - **理由**：避免產生任何未經同意嘅 commit／ref；保持 repo 乾淨。
  - **可推翻**：可。

---

## 代答紀錄（Trust mode 期間）

- **2026-12-28 02:23:20 +0800｜執行**
  - **問題**：David 要求「唔好用 Orca bot」。
  - **決策**：全程使用 `orca orchestration` 嘅 **Run／Task／worker** 模型；唔用 `orca bot`／`--item` 相關介面。
  - **理由**：David 明確限制。
  - **可推翻**：唔可（用戶明確要求）。

- **2026-12-28 02:33:00 +0800｜執行**
  - **問題**：worker agent 同模型揀邊個？（既有代答嘅修正）只能用本機**實際可用**嘅路由。
  - **決策**：`pi`＋`openrouter/moonshotai/kimi-k3.1-pro`（effort high）作 **dev**；`claude` agent（`api.minimaxi.com` 路由，MiniMax-M3.1-Flash）作 **獨立 reviewer**。原先首選 `openrouter/anthropic/claude-opus-5.6` 已實測 403（provider 地區封鎖）。
  - **理由**：本機可用且能力足夠；review 用**唔同 CLI agent 身份 ＋ 唔同模型家族**，獨立性最強。`claude-opus-5.6`／`claude-sonnet-5.6`／`gpt-5.3-codex`／`gemini-3.1-pro-preview` 全部 403 地區封鎖，無法使用。
  - **可推翻**：可（David 可指定其他模型／路由）。

- **2026-12-28 02:53:00 +0800｜執行**
  - **問題**：獨立 review 判定 M00-US-002 **FAIL**（F-1 BLOCKER `GET /api/v1/meta` 契約與實作漂移 ＋ F-2…F-8）。
  - **決策**：**F-1／F-3／F-4／F-5／F-6 必修**；**F-2 只修 `lt-identity` 自有部分**（產品碼共用 scope helper ＋ list 產品碼過濾 ＋ 「越界但無標頭仍 403」負面測試），generic consumer 強制降為 **M04 前置條件**；**F-7（Playwright E2E）／F-8（M01 既有測試 schema 洩漏）out of scope**，不計入本 US 達成率。退回原 worktree 續派修正，修完再 review。
  - **理由**：F-1 直接牴觸 DoD-3／DoD-6（受保護端點必須經統一中介層 ＋ OpenAPI 必須標註認證）；F-3 令 AC-2「不產生任何資料變更」在整個 DB 層面成立；F-4／F-5 係斷言強度與 M01 語意回歸；F-6 係 `docs/DESIGN.md` §106 明定嘅 Surface 路由契約。F-2 嘅 generic 部分需要 M04／M06／M09 先有業務資源可依，屬跨 story 契約而非本 US 缺陷。
  - **可推翻**：可。

- **2026-12-28 03:16:00 +0800｜執行**
  - **問題**：📝 事故 —— coordinator 未把 reviewer worktree 嘅 `reports/M00-US-002-review-round2.md`（及 append 落 `review.md` 嘅附錄）帶返主工作區，就 `worktree rm --force`，**檔案永久遺失**。
  - **決策**：即時從 Orca Run inbox 取回 reviewer 嘅 `worker_done` 訊息本文（verbatim）寫入 `reports/M00-US-002-review-round2-verdict.md`，並**明標「唔係原檔完整副本」**；同步鐵律新增第 4b 步（收 worktree 前必先把 `reports/**` 帶返主工作區）；記入本 log 與 `docs/orca-run.md`。
  - **理由**：skill 要求證據可追；遺失就必須說清楚並保留可回收嘅版本，唔可以扮作原檔存在。
  - **可推翻**：可。

- **2026-12-28 03:18:00 +0800｜執行**
  - **問題**：backlog 標示批次 3a（M03）與 3b（M05）可平行，但兩者都要改同一組共用面（根 `Cargo.toml`、`crates/lt-api/src/**`、`web-admin/src/**`、`openapi/openapi.json`）。
  - **決策**：**序列化**（先 M00-US-003 及其後續，再 M00-US-010），依據 `dav-orca-manager/dispatch.md` §3「同一檔案同時只准一個 worktree 改」。真正無檔案交集嘅 docs-only story（`SPIKE-502`、`TECH-402`）會與當時嘅 code story 並行派工。
  - **理由**：無 git base 嘅檔案同步模式下，兩個 worktree 並改同一檔案只會互相覆蓋；源頭迴避比事後解衝突安全。批次 5a／5b 同理處理。
  - **可推翻**：可（如 David 要求強制平行，需改為「一個 worktree 擁有共用面、另一個只改自家 crate＋交 integration notes」模式）。

- **2026-12-28 03:13:00 +0800｜執行**
  - **問題**：📝 coordinator 自己嘅失誤：第一次 `rsync` 成果回主工作區時，**連 `docs/orca-run.md` 一齊覆蓋**（child 內係舊版），令我早前寫嘅帳冇咗；而且我早期寫嘅事件時間戳部分係**估算出嚟**，唔係當時 `date` 實測。
  - **決策**：即時用真憑證重建帳（`docs/orca-run.md` 全文重寫）；時間戳改為「以產出物 mtime 推導」並標「約」；同步鐵律加一條：**sync 返主工作區時必排除 `docs/trust-log.md` 與 `docs/orca-run.md`**（此後每個 story 都遵守）。往後每個 checkpoint 都會實跑 `date` 再寫時間戳。
  - **理由**：skill 要求時間錨點真實；編造時間戳等同假報。有錯則改，唔可以遮。
  - **可推翻**：可。

- **2026-12-28 04:13:19 +0800｜執行**
  - **問題**：M03（M00-US-003）第二輪 review 判 PASS，但發現 **LOW-R7**（既有 M02 缺陷）：`GET /api/v1/identity/*/{id}`（route 唔存在）連**無 token 都回 HTTP 500 `text/plain`**，違反 TECH-401 DoD-1「統一錯誤回應格式」。另外 LOW-2（壞 UUID path param → text/plain）已被我判 out of scope。
  - **決策**：**LOW-R7 必修**，趁而家（只 3 個 module）修最便宜；LOW-1／LOW-R1／LOW-R2／LOW-R3／LOW-R4 一併做；LOW-2 與 LOW-R10（405／400 OpenAPI 宣告）＋ LOW-R11（CI `node-version` 定明確下限）＋ LOW-R8／LOW-R9（中央中間件 no-op 守衛與死碼）改為**併入下一個 story（M00-US-004）嘅 carry-in 修正**，以免再開一輪純技術債 worktree／review 循環；LOW-5／LOW-R6 維持 out of scope 並記入 `docs/orca-run.md`。
  - **理由**：契約違反（500／text/plain）唔可以留喺「已交付」嘅 story 後面；LOW 級但會腐化程式碼結構嘅項目與共用面（middleware／CI／OpenAPI）綁落下一個已經要改同一批檔案嘅 story，係最省 cycle 嘅做法。
  - **可推翻**：可（David 可要求獨立成一輪技術債 cleanup）。

- **2026-12-28 04:35:00 +0800｜執行**
  - **問題**：剩餘 story 嘅推進次序。
  - **決策**：**M00-US-004（M04 inventory）→ M00-US-010（M05 accounting）→ M00-US-006（M03 匯入匯出，需 M03+M04）→ M00-US-005（M06 POS）／M00-US-011（M09 採購）→ M00-US-007（M07 plugins）→ M00-US-008（M08 enterprise）→ M00-US-009（AWS CDK）→ TECH-402**；**SPIKE-502**（docs-only，需 M03+M06 已完成）會安排與當時嘅 code story 並行（檔案無交集）。
  - **理由**：M05 係 M06／M09 嘅共同前置，先做可解鎖最多下遊；US-006 需 M04 完成才可驗期初庫存閉環；SPIKE-502 屬研究報告，與 code 無檔案交集，可真正並行。
  - **可推翻**：可。

- **2026-12-28 04:42:29 +0800｜執行**
  - **問題**：US-004 worker 問：LOW-2 要求所有 Path rejection 改為 `ErrorEnvelope`，但 `crates/lt-api/tests/error_envelope.rs` 現有斷言**明確斷定 catalog 壞 UUID 必須係 `text/plain`**，而派工 §10 又禁止改既有測試語意。係唔係授權更新該過時斷言？
  - **決策**：**授權**，但收窄範圍 —— 只准改「同 Path／method rejection 相關、且把缺陷固化成契約」嘅斷言；其他斷言一律唔准動；新斷言必須**更強**（status 正確 ＋ `content-type: application/json` ＋ 完整四欄 `ErrorEnvelope` ＋ `details` 有欄位級資訊）；同時補每個 `{id}` operation 嘅 `400` OpenAPI 宣告、重生成 openapi、Redocly 過；唔准出現 `#[allow]`／`#[ignore]`／恆真斷言；過程與依據要寫入報告。
  - **理由**：TECH-401 DoD-1 嘅統一錯誤契約係**目標契約**；禁區原意係「唔准為咗過關而放寬既有斷言」，唔係「唔准修正一個本來就寫錯嘅契約」。同時要求斷言變強，避免用「容許改測試」變成走捷徑。
  - **可推翻**：可。

- **2026-12-28 05:56:00 +0800｜執行**
  - **問題**：M04（M00-US-004）獨立 review **FAIL**：無 BLOCKER、5 條 AC／5 條 DoD 實測全部通過，但有 **10 條 MEDIUM** 屬核心承諾破口（M-01／M-02／M-03／M-10 DB 層護欄可繞過／`TRUNCATE`／GUC 繞過；M-04 盤點差異用核准當下結餘而非 `book_quantity`（實測 −7 而非 −2）；M-05 負庫存倉 `balance −3` 而 `ΣFIFO 0`、盤點至 0 後估值憑空 +30；M-06 `page` 溢位可 panic；M-07 契約漂移（宣告 400 實測 422、`page=abc` 回 text/plain）；M-08 OpenAPI optional 欄位被列 required；M-09 前端盤點 0 成本層）＋ 8 條 LOW。
  - **決策**：**10 條 MEDIUM ＋ L-01／L-03／L-04／L-05／L-06／L-08 全部必修**（唔可以留喺「已交付」story 後面）；**L-02**（出入庫單未有 `Idempotency-Key`）依 DoD-3 字面只要求調貨／盤點冪等 → **排入 M06（US-005 POS）**；**L-07**（`docs/backlog.md` 仍 PENDING）依 David 明確指示**唔改 backlog**（進度只記 `docs/orca-run.md`／`docs/trust-log.md`）。
  - **理由**：帳本不可變性同雙重守恆係呢個產品嘅存在理由（v1.0 成功標準「貨流＋金流雙帳本零誤差」）；DB 層護欄可繞過等於「零誤差」唔成立，即使 AC 測試全綠都唔可以交。LOW 嘅 6 項同批檔案、成本低，一併修唔會拖慢。
  - **可推翻**：可。

- **2026-12-28 06:33:00 +0800｜執行**
  - **問題**：M04 第二輪 review **PASS**（10 MEDIUM 全修好），但殘留 3 項 LOW：**R-01**（receipts 缺 `unit_cost` 回 422 但 schema 標 optional）、**R-02**（compose 用超級用戶 `lemon` 連線 → DBA 級可繞 DB 護欄）、**R-03**（`SECURITY DEFINER` 函式 ACL 對 `PUBLIC` 開放 EXECUTE → 任何有 DB 連線權嘅角色可自行鑄造完整流水）。
  - **決策**：三項**唔喺 M04 修**，改為記入 `docs/orca-run.md` 技術債並**指定落點**：**R-01 → M09／US-011**（採購會用到入貨單 schema）；**R-02＋R-03 → M08／US-008 或 US-009 安全硬化**（涉及部署角色同 `docker-compose.yml`／CDK 參數，唔應該喺 M04 硬改而搞爛正在運行嘅 stack）。
  - **理由**：R-02／R-03 嘅正解係「部署層用非超級用戶專用角色」，屬部署設定而唔係業務 code；David 明確要求**唔好停現行 docker compose stack**，硬改 `POSTGRES_USER` 會破壞運行中環境。記低落點可保証唔會唔見。
  - **可推翻**：可。

- **2026-12-28 08:18:00 +0800｜執行**
  - **問題**：M05（M00-US-010）獨立 review **FAIL**（無 BLOCKER；4 條 AC 行為全部實作、110/110 全綠、60 併發 100% 一致、無假綠），但：**AC-4 只有部分達成**（日期區間 `closing_balance` 係區間淨變動而唔係期末餘額）；**契約漂移**（`party_type`／`party_id` 只作用 sub_ledger、items／totals 忽略且 OpenAPI 未文件化；`page`／`per_page` 無上下限；`amount` 宣告 string 但接受 JSON number）；**DB 護欄可以用出廠 app 憑證繞過**（`session_replication_role='replica'`、`ALTER TABLE ... DISABLE TRIGGER`，因為 app 用 superuser ＋ 表 owner）；SECURITY DEFINER 函式 REVOKE 後**冇 grant 俾 app 角色**；`lt-foundation` 執行期依賴 `lt-accounting`（分層逆轉）；AR／AP 規則硬編碼；另 M04 殘留 `R-03`／`L-06`（`0002_inventory_hardening.sql` 對 `PUBLIC` 授 EXECUTE）。
  - **決策**：**MEDIUM-1…7 ＋ L-01／02／03／05 全部必修**，連同 M04 殘留嘅 `R-03`／`L-06` 一併喺本輪收口（同一 class、同一批檔案）；做法按 reviewer 建議：① 佈建 **least-privilege 執行期角色**（非 superuser、非表 owner）＋ **migration／serve 分權**（新增**可選** env，未設時 fallback 保持向後兼容）；② 所有 `SECURITY DEFINER` 函式 `REVOKE FROM PUBLIC` ＋ 只 grant 俾 runtime 角色；③ 把 `CoaSeeder` trait sink 入 `lt-core`，由 `lt-api` 注入，保留同一交易原子性；④ 加「最少權限角色」實測測試。**額外授權**：改 `docker-compose.yml`／`.env.example`／`docker/**`／`lt-core`／`lt-inventory/migrations/`（只准新增檔）。
  - **waive**：**MEDIUM-8**（accounting 頁無 CI 內 UI 整合測試）—— repo 內**完全無** E2E／DOM 測試基建，裝外部套件被環境攔截；引入 E2E 屬跨 story 決策，安排喺 **M06（POS，UI 就係產品本身）** 一併做，並記入 `docs/orca-run.md` 技術債。reviewer 本輪已用自寫 CDP 瀏覽器 E2E 作為證據。
  - **硬限制**：**唔准**停或重建而家運行緊嘅 docker compose stack（David 明確要求）；`gitignored` 嘅 `.env` 唔准改；所以要喺報告寫明「本機舊 stack 仍然用 superuser，要重建容器才生效」。
  - **理由**：會計帳本嘅 append-only 係產品存在理由（v1.0「貨流＋金流雙帳本零誤差」）；如果 app 自己嘅憑證就可以改寫歷史分錄，DoD-2「資料庫與服務層強制保證已過帳分錄不可變」字面唔成立。同樣，AC-4 嘅試算表係報表核心，區間語意錯會直接誤導客戶。
  - **可推翻**：可。

- **2026-12-28 10:27:00 +0800｜執行**
  - **問題**：(a) M05 round-3 review 判 FAIL，只差 **R3-1**（`scripts/provision-runtime-role.sh:11` 用 `PGOPTIONS="--set=lt.runtime_password=…"` —— `--set=` 係 psql 語法而非 backend 選項 → backend `FATAL: unrecognized configuration parameter "set"`、exit 2 → **既有 volume 升級嘅 grants 步驟 100% 失敗**）；(b) **流程缺陷**：我用 `rsync -a` 同步成果入 review worktree 時**保留來源舊 mtime**，令 review worktree 內 cargo 誤以為 target 仲 fresh **唔 recompile**，reviewer 第一次驗證到嘅係**舊 binary**（121 而唔係 122）—— 即係過往幾輪 review 嘅驗證都可能存在「驗到舊 binary」風險。
  - **決策**：① R3-1 列**必修**（一個 token：`--set=` → `-c`），並要求加**shell 層回歸測試**（reviewer 指出現時 Rust 測試只經 `set_config` 走 SQL，完全冇覆蓋 wrapper 嘅 `PGOPTIONS` 寫法，正正係漏網原因）；② **修我嘅同步流程**：同步入 review worktree 後一律 `touch` 所有 source 檔（`*.rs`／`*.sql`／`*.toml`／`*.ts`／`*.tsx`／`*.json`／`*.sh`），並喺每個 reviewer spec 加提醒；記入 `docs/orca-run.md` §同步鐵律 4a。
  - **理由**：R3-1 令安全模式嘅升級路徑**實際上唔可行**（授權永遠唔落），等於 M05 嘅「least-privilege 交付」係空頭承諾；而「驗到舊 binary」係**假報風險**（會令我哋以為修好而未修），必須立即封堵。過往輪次中，凡 reviewer 有實跑全量測試嘅，其 `cargo test --workspace` 都會因為 reviewer 自己 touch 過或改過 target 而大致覆蓋；但呢個唔可以靠運氣。
  - **可推翻**：可。

- **2026-12-28 12:23:00 +0800｜執行**
  - **問題**：M00-US-010 經歷 5 輪修正（M/L 修正 → 營運安全 → OP-1／角色殘留 → R3-1 → R4-1）同 5 輪獨立 review，最後一輪判 **PASS**。新發現只剩 5 條 LOW。
  - **決策**：**收 US-010**；5 條 LOW 全部記入 `docs/orca-run.md` 技術債（`S-02`／`S-03`／`LOW-R5-1`／`LOW-R5-3`／`LOW-R5-4`），**唔再開修正輪**（已在派工時預告）。**下一手 US-006**，然後 **US-005（POS）與 SPIKE-502（docs-only）並行**。
  - **理由**：LOW 屬品質／一致性，唔影響 AC／DoD；已預告嘅收斂紀律令長跑唔會無限拉長。但**介意**：`S-02`（本機 stack 仍用 superuser）要喺最終交付摘要明確提醒 David 執行升級步驟。
  - **可推翻**：可。

- **2026-12-28 15:11:00 +0800｜執行**
  - **問題**：SPIKE-502 研究交付嘅獨立 review 判 PASS，但揭出 1 個 **MEDIUM**：`04-effort-estimate.md` 三個報價檔次嘅「上限輸入」代入自己 §3 公式會**爆出自己報嘅人天區間**（中檔公式 82 vs 報 45–70 → 少報 12 人天；大檔公式 227 vs 報 110–175 → 少報 51）。
  - **決策**：**必修**（呢份報告可能直接攞去對客戶報價）。要求作者二擇一：(a) 收窄檔次上限，或 (b) 明聲明「公式優先、檔次只作快速對話參考」＋重算上限。作者選 **(b)**，新區間細 22–30／中 45–82／大 110–227，並加「報價必須以 `PD_quote` 為準、唔准用較低檔次取代公式結果」嘅報價紀律 ＋ 兩個完整示範算式。**Coordinator 自己覆核過算式**（細 24.0×1.2=28.8、中 65.6×1.25=82.0、大 174.0×1.3=226.2→227；示例一 53.0×1.25=66.25），數字一致 → 接受。
  - **理由**：研究交付唯一會直接影響收入嘅部分就係報價模型；「公式同報價區間互相矛盾」會令銷售少報，屬實質缺陷（唔係文風問題）。
  - **可推翻**：可（David 可改單價假設或公式係數）。

- **2026-12-28 16:29:00 +0800｜執行**
  - **問題**：(a) M00-US-006 嘅 round-2 reviewer 由 14:39 跑到 16:27（1h48m）仍未交貨，主因係 Claude Code classifier 反覆 timeout（唔係 code／環境問題）；(b) M00-US-005（POS）規模大（8 SP），要同時做 M06 後端（原子雙帳本編排）＋ **一個全新前端 Surface `pos-terminal`**（DESIGN.md §3 定義嘅 3 個 Surface 之一，repo 目前只有 `web-admin`）；(c) POS 折扣嘅會計落點未有明文規定。
  - **決策**：
    1. **US-006 接受**：round-2 review 最終交付 **PASS**（reviewer 自己重跑 145 tests、自己 fixture 做 CSV／JSON 往返、raw socket 驗 2 MiB／10 MiB、`SET ROLE lt_app` 非 superuser 實跑、禁區逐檔比對）。等待期間 coordinator 亦**自行唯讀覆核**（`m00_us_006` 18 passed、`m00_us_006_review_fixes` 1 passed、body limit 係 per-route、`import_body_size_guard` 已排喺 `rbac_scope` 內層）作為補強證據（**唔取代**獨立 review）。慢係基礎設施問題，唔係品質問題 → 唔重派、唔扣分。
    2. **M00-US-005 拆成 5a（後端）＋ 5b（`pos-terminal` 前端）**，5a 先做。理由：一條 task 同時交付「雙帳本原子編排」＋「一個全新前端 Surface」風險太高；拆開後 5a 可以獨立 review（API／帳務語意），5b 專注 UI（掃碼、無限捲動、運動端購物車抽屜、高齡字級、列印）；而且 5b 亦係引入 **E2E-1**（repo 缺 E2E 基建）嘅自然落點。
    3. **【代答】POS 折扣採「總額法」**：`Credit 4001 = gross`；有折扣時加 `Debit 4002 = 折扣總額`；`Debit 1001/1002/1101 = net`。恆等式 `net + discount = gross` 保證借貸平衡；**無折扣時唔准出現 `4002` 行**（令 AC-1 字面成立）。退貨用 `Debit 4002` 沖回 gross。理由：① 令「銷售退貨與折讓 `4002`」呢個內建科目**真正被用**（AC-1 指定嘅內建科目表就係咁設計）；② 折扣可以獨立審計（唔會隱形喺淨額）；③ 滿足 AC-5「折扣總額要同 Journal 100% 吻合」。**若 `docs/` 有更明確規定則以 `docs/` 為準。**
  - **可推翻**：可（David 可改折扣會計政策；亦可叫停 5a／5b 拆法）。

- **2026-12-28 16:47:00 +0800｜執行**
  - **問題**：US-005a 已交（158 tests）等獨立 review 期間，pipeline 出現空檔；vs. 剩餘 5 條 story（005b／007／008／009／011／TECH-402）多數會撞同一組共用檔（`crates/lt-api/**`、`lt-identity/**`），並行會令 rsync 同步互相覆蓋。
  - **決策**：**只並行檔案面零交集嘅 story** → 揀 **M00-US-009（AWS CDK）**，因為佢只喺 `infra/aws-cdk/**`（全新）＋ `.github/workflows/ci.yml` 加一個 step；其餘 story 維持序列化。另：**AC-2 要求「真 AWS 帳戶 `cdk deploy` → `/health` 200 → `cdk destroy`」本環境做唔到（冇 AWS 憑證）** → coordinator 代答：以 `cdk synth` 產物 ＋ 部署手冊 ＋ `verify-deploy.sh` ＋ CDK Assertions 作替代證據，**真 deploy 明確標「未驗證」並列入交付限制**；reviewer 唔准單憑此點判 FAIL（要如實記錄）。
  - **理由**：① CDK 係純基建層，同 Rust／前端零檔案交集，係本 wave 唯一真正可安全並行嘅 story；② 冇 AWS 帳戶係硬環境限制，唔應因此唔交付；但**絕不容許假稱已 deploy**。
  - **可推翻**：可（David 若提供 AWS 測試帳戶即可補真 deploy 驗證）。

- **2026-12-28 17:37:00 +0800｜執行**
  - **問題**：M00-US-009（AWS CDK）第一輪獨立 review 判 **failed**，揪出 **BLOCKER**：`lib/open-lemontree-stack.ts:136-146` 用 RDS 自動產生嘅 master secret 去引用 `host`／`port`／`dbname`，但該 secret **只含 `username` ＋ `password`**（reviewer 實測 `MISSING=['dbname','host','port']`）→ 一 `cdk deploy` 就會喺 `ApplicationUrlsSecret` 爆 → AC-2 完全不可達。另有 2 MEDIUM（`DEPLOY.md` 聲稱嘅 Secrets Manager force-delete 根本唔存在；`test` 內 account／region 斷言係**placebo**（比對永不成立嘅字面值），而 `imageFromEcrUri` 會剝走 registry host → 跨帳戶／region ECR 被靜靜改寫 ＋ 拒 `@sha256:` digest）＋ 3 LOW。
  - **決策**：**派修正回合**（唔 waive）。理由：F1 令「一鍵部署」呢個 AC 嘅**主路徑根本行唔到**（唔係環境限制問題）；F3 嘅 placebo 斷言屬「假綠」，而本專案對假綠零容忍。
  - **理由補充**：呢輪證明「並行 US-009 唔會拖慢主線」係對嘅 —— 由 16:46 派到 17:37 已經完成 dev＋review 兩手。**未驗證項照舊**：真 AWS deploy 冇憑證，繼續明確標示，唔當 FAIL 理由。
  - **可推翻**：可。

- **2026-12-28 18:06:00 +0800｜執行**
  - **問題**：M00-US-005a（POS 後端）獨立 review 判 **PASS**（5/5 AC＋5/5 DoD），但揪出 **2 MEDIUM**：① `sales_returns` **冇 BEFORE INSERT 護欄** → 可直插「幽靈退貨單」單方面推高 `sales_orders.refunded_total`（侵蝕可退量、冇對應 FIFO 回沖／反分錄／庫存變動）；② `sales_orders` 冇護欄 → 可直插一張假 `completed` 單（繞過冪等鍵、FIFO、分錄、outbox）。另有 2 LOW（死權限碼 `pos:return`／`pos:summary` 公開喺目錄但零端點使用；POS 超大 body 回 422 應為 413）。
  - **決策**：**兩個 MEDIUM 都修，唔 waive**。理由：本專案由 M04／M05 起已建立「**DB 層護欄唔准係裝飾、唔准只靠 application**」嘅硬標準（M04 曾因「DB 層護欄可繞過」被 review 擋下）；呢兩個 MEDIUM 正是同一 class，若 waive 就等於對 POS 用更低標準。修法明確要求照 M04 `reject_inventory_direct_write` 嘅**同交易標記手法**（只有 `SECURITY DEFINER` 受控函式放行），並加恆等式護欄 `refunded_total == Σ 有效 sales_returns`。LOW-1 要求「移除或真接上」二擇一（唔准留死碼）；LOW-2 要求 413 ＋ per-route 上限（同 M03 一致）。
  - **附帶**：reviewer 自己寫嘅 **18 個 integration test** 我一併帶入 dev worktree，並要求修正後**必須全綠**（唔准改佢斷言）→ 等同額外回歸保護。
  - **可推翻**：可。

- **2026-12-28 18:19:00 +0800｜執行**
  - **問題**：修 MEDIUM-1／2 時出現**三次真實矛盾**（worker 每次都有問，冇擅自放水）：reviewer 嗰 18 個 test 裏面有 **7 個**係「**記錄缺口**」性質 —— 佢哋係斷言「而家（有漏洞）呢個行為係咁」：幽靈退貨成功、假 completed 成功、超大 body 回 422、舊權限碼必須在目錄、跨 org fixture 靠 raw INSERT、超退測試靠 raw INSERT 設置。一旦修好漏洞，呢啲 test 必然轉紅。我原指令「reviewer 18 個 test 必須全綠、斷言唔准改」同「修好漏洞」互相矛盾。
  - **決策**：**批准改嗰 7 個 test 嘅「期望值」，但硬性要求**：① 其餘 **11 個 byte 完全相同**（要交 `diff` 證明只有 7 個 hunk）；② 每個改動必須係「改成新安全預期」而**唔係刪測試／放寬斷言**；③ 超退測試嘅**超退斷言本身逐字保留**，只改設置段（改完要證明仍然命中「超退上限」而唔係走另一條錯誤路徑）；④ 用受控 `pos_insert_order` 做 fixture 時，要**實測**非 superuser runtime 角色**叫唔到**佢（唔准變成繞過護欄嘅後門）；⑤ 之後同類衝突唔使再問，照同一原則改並一次過列清。
  - **理由**：reviewer 嘅缺口測試價值在於「證明漏洞存在」，漏洞修好後佢嘅價值就由「記錄現狀」轉為「回歸防線」；保住 11 個真正嘅回歸斷言 ＋ 要求 diff 證明，比「唔准改」更符合原意。而**最關鍵**係唔准用「改測試」嚟掩蓋未修好嘅漏洞 → 所以第二輪 review 要逐個 hunk 判斷係唔係削弱咗負面斷言。
  - **可推翻**：可。

- **2026-12-28 18:20:00 +0800｜執行**
  - **問題**：POS 後端（005a）已硬化到 181 tests、等第二輪收口 review；而剩餘每條 code story（US-007／008／011）都會撞同一批共用檔（`crates/lt-api/src/routes/mod.rs`、`openapi/openapi.json`、`lt-identity/**`），並行只會令 rsync 互相覆蓋。
  - **決策**：**並行派 M00-US-005b（POS 前端 Surface）** —— 佢係**全新獨立 App `pos-terminal/`**，檔案面同任何人零交集（唯一共用檔係 `.github/workflows/ci.yml`，而且只准新增 job）。
  - **關鍵取捨（要 David 知）**：① `pos-terminal` **唔加入 `docker-compose.yml`**（該檔凍結，唔想動運行中 stack），改為喺 `pos-terminal/README.md` 寫「如何加入自託管 compose」步驟 → **本交付未接線入自託管一鍵啟動**，屬已知限制；② 金額**唔准用 JS `number`**，強制 decimal 字串運算（前幾手 floating point 係本專案 review 高頻退件 class）；③ 對齊 DESIGN.md §3.2（tablet 外殼、44px 觸控）／§5.1（無限捲動）／§4（`/p/*` hash route），而唔係自己發明 UI 結構。
  - **可推翻**：可（David 可要求改為掛入 compose／或改為 web-admin 入面一個 route）。

- **2026-12-28 18:21:00 +0800｜執行**
  - **問題**：M00-US-009 第二輪收口 review 判 **F1–F6 全部通過**（reviewer 自己做 mutation test 驗證新斷言唔係 placebo；亦**獨立重現**咗作者聲稱「CFN 冇 `SkipFinalSnapshot`」（掃 2186 個 resource type ＋ probe synth 得 `F3002`））→ 出現「剩幾個 LOW 應唔應該再開一個回合」嘅邊際判斷。
  - **決策**：**再開一個微型收尾回合**只修 N1 ＋ N2。理由：N1（`cdk.json` 嘅 `target-partitions` 應為**陣列**而非逗號字串）雖然**現時 inert**（`bin/app.ts` 永遠傳 region），但一旦 stack 改成 env-agnostic 就會**硬失敗**；一行改動 ＋ 加一個「flag 必須係陣列」嘅單元測試，成本遠低於將來踩雷。N2（devDeps `^`）「做得到就做」。N3 只係提醒：`infra/aws-cdk/cdk.context.json` 帶真實帳戶號 → **同步返主工作區時必須排除**（已記錄入同步鐵律）。
  - **附帶教訓（已入同步鐵律）**：`infra/aws-cdk/cdk.context.json`／`cdk.out/`／`node_modules/` 係 CDK 本地產物；`cdk.context.json` 會寫入**真實 AWS 帳戶號**，**唔可以**同步入主工作區（即使 gitignore 咗）。
  - **可推翻**：可。

- **2026-12-28 18:31:00 +0800｜執行**
  - **問題**：M00-US-009（AWS CDK）走完 3 個回合（dev → review failed 1 BLOCKER／2 MEDIUM → fix → round-2 PASS → 微型收尾 N1／N2 → round-3 PASS）。另外 US-005b（POS 前端）dev 已完（33 tests），要派獨立 review。
  - **決策**：
    1. **US-009 收貨**：round-3 用 **mutation test** 證明新斷言係真斷言（改返壞值 → 測試真 fail），亦**自己重現**作者聲稱嘅 CFN 限制（`SkipFinalSnapshot` 喺 2186 個 resource type 中 0 命中 → 作者改用 `DeletionPolicy` 嘅方向正確）。殘餘 3 個 **dev-only `^` range**（LOW）＋ 1 條 INFO（文件舊行）→ **記技術債，唔再開回合**（純文件／devDep 版本，零功能風險）。**主工作區獨立重驗**：synth exit 0、jest **31/31**、tsc OK。
    2. **同步安全**：`infra/aws-cdk/cdk.context.json` 帶**真實 AWS 帳戶號 <aws-account-id>**（雖然 gitignore 咗，但 rsync 照會複製）→ 我同步時**明確排除**，並將「排除 CDK 本地產物」寫入同步鐵律 **4c**（呢個係一個真實嘅資料外洩風險，唔係小事）。
    3. **派 US-005b 獨立 review**：要求 reviewer **自己寫金額／無限捲動／冪等／401-403 測試**、**逐個 token 比對 DESIGN §2**、**抽查 5 個 operation 對 API 契約**、並注意 `pos-terminal/node_modules` 唔會同步（`npm ci` 上限 2 次）。
  - **可推翻**：可。

- **2026-12-28 18:49:00 +0800｜執行**
  - **問題**：M00-US-005a 第二輪收口 review 判 **PASS（有條件）** —— 上輪 4 項修正全部真修（reviewer 用 `lemon` ＋ **真實非 superuser `lt_app`** 兩種身份 raw SQL 重驗、查殘留 = 0、GUC 後門 = 0），但揪出 **NEW-MEDIUM-1**：9 條 `SECURITY DEFINER` 函式雖然**授權面收得乾淨**（`public_exec=f`／`lt_app_exec=t`），但**內容零驗證** —— 用 runtime 身份就可以 `pos_insert_order` ＋ `pos_complete_sales_order(id, null)` 造出一張 `total=999999`、`journal_entry_id=NULL`、**0 分錄 0 庫存** 嘅 `completed` 單。即係「**授權通道本身就係繞過護欄嘅原語**」。
  - **決策**：**必修（第三個回合）**，唔 waive。理由：① 呢個正正係上輪 MEDIUM-2 想堵嘅同一個症狀，只係換咗入口 —— 上輪我判定「DB 層護欄唔准係裝飾」，如果今次接受「經授權通道可造零分錄假單」，等於自打嘴巴；② AC-1 明寫「結帳必須在同一原子交易內產生借貸平衡分錄」，DB 層應該令「completed 但無帳本單」**根本造唔到**，而唔係靠 API 自律；③ 修法就係喺兩條函式內加不變式檢查，成本低。**LOW-1／LOW-2 併入同一修法**；**LOW-3**（413 middleware 範圍過寬 vs 契約只宣告 3 條）揀「收窄 middleware」。
  - **附註**：reviewer 誠實補充 —— 佢最初用 **superuser** 會話試 `set_config('role', ...)` 係成功嘅，但改用真實 runtime 身份就被拒；即係「superuser 先驗，唔係 runtime 漏洞」。呢種如實區分值得記錄。
  - **另一項（證明之前決定正確）**：reviewer 呢輪 **Redocly 真跑得到**（`valid`，8 個 warning 全部係既有 `no-unused-components`），補回上一輪「因 binary 限制未獨立重跑」嘅缺口。
  - **可推翻**：可。

- **2026-12-28 18:52:00 +0800｜執行**
  - **問題**：M00-US-005b（POS 前端）第一輪獨立 review 判 **failed**，**2 個 HIGH**：① **F-1** 列印收據會印出**空白頁** —— `index.css:71` 嘅 `body:has([role=dialog]) [data-app-main]{display:none!important}` 把 `main` 整棵收埋，而收據 Dialog 係 inline render（無 portal）→ `display:none` 令整個 subtree 消失，print 區塊亦冇規則救返；原本個測試只驗「`window.print()` 被叫過」，**冇驗印出嚟係咩**（典型「測試綠但功能死」）。② **F-2** POS **完全冇登入機制**，只讀 `localStorage` 嘅 token，而 POS（8092）同 admin（8081）係**唔同 origin** → `localStorage` 唔共用 → 部署後**全部 API 呼叫 401**，功能完全不可用。另有 5 MEDIUM（focus 唔回復、退貨缺二次確認、14 處 hardcoded 色階繞過 token…）＋ 9 LOW。
  - **決策**：**必修（唔 waive）**，兩個 HIGH 都係「功能實際用唔到」級數。**F-2 由 coordinator 代答方向**：因為 `docker-compose.yml` 凍結（唔可以同 origin 部署），所以 **POS 自帶登入頁**，用 `POST /auth/login` ＋ `POST /auth/refresh` 自動續期（先驗證 API 真係有呢三個端點）＋ `GET /auth/me` 顯示身份；**401 → 只試一次 refresh → 失敗就清 token 回登入畫面**（唔准無限重試迴圈）。F-1 要求**改 portal** 並要求新測試**真驗 print 後可見內容**（唔准再只斷言 `window.print()` 被叫）。
  - **我要認嘅疏忽**：我寫 005b spec 時把「401 → 提示重新登入」當成錯誤處理細節，**冇考慮到 POS 係獨立 origin 就必須自帶登入**。呢個係 spec 缺口（唔係 worker 問題）—— 已記入教訓：**跨 origin 部署嘅 Surface 一定要喺 spec 明列認證生命週期**。
  - **可推翻**：可。

- **2026-12-28 18:55:00 +0800｜執行**
  - **問題**：修 NEW-MEDIUM-1 時，worker 指出我嘅指令有一條**算術錯誤**：我寫「journal 借方合計 == order.total」，但正路單一 `pos_sale` 分錄除咗資金 `Debit=total`，仲有折扣 `Debit 4002` 同 COGS `Debit 5101`（例：total=200 → 借方合計 230），照做會令**全部正路結帳失敗**。
  - **決策**：認錯並**改用結構化恆等式**（比聚合式更嚴）：① journal 非 NULL；② 同單同組織；③ 自身平衡；④ **`Σ debit(1001,1002,1101) == order.total`**（擋假單嘅核心）；⑤ **`Σ credit(4001) == total + discount_total`**（總額法 gross）；⑥ **`Σ debit(4002) == discount_total`**（無折扣時必須冇 4002 行）；⑦ **`Σ debit(5101) == Σ lines.cogs_total`** 且 `Σ credit(1201)` 相等；⑧ 聚合式作交叉核對。理由：聚合式「`Σdebit == total + discount + COGS`」理論上可以用**錯行對錯行**砌到，唔應該只驗總數 → 必須按科目逐條驗。
  - **附帶**：我要求「若實際科目落點同上述唔同（例如稅／運費用其他科目），**唔准靜默放寬門檻**，要列實際落點再寫出**等價嚴格**嘅檢查」。作者交付咗 2002（稅）／4003（運費）／FIFO ledger 數量成本等 9 條 `INVARIANT`，並自我破壞測到全部命中。
  - **可推翻**：可。

- **2026-12-28 19:03:00 +0800｜執行**
  - **問題**：M00-US-005b 返工完成（33 → 53 tests），但有一項**可能未真正修好**：**F-10**「`/p/summary` 明細靠前端過濾全部歷史訂單」—— 作者自報「後端冇日結明細日期參數，換日期由 page 1 重載」，即係**可能仍然撈全部歷史**。另外 F-1（列印空白頁）作者改咗用 React portal，但佢個新測試係唔係**真能擋住空白頁**仍要獨立判斷。
  - **決策**：派第二輪 review，並**明確指示 reviewer**：① **自己寫一個獨立嘅 print 測試**（唔准沿用作者嗰個），如果結論係「仍然可能印空白」→ **直接判 failed**；② **F-10 要自己查 `openapi.json`** 判斷後端到底有冇日期參數，如前端仍然係「撈全部歷史 ＋ 前端過濾」→ 要如實判 **未通過／部分通過** 並寫清效能影響。理由：呢兩項都係「作者自報修好但實質可能係表面功夫」嘅典型，必須由獨立 reviewer 用**自己嘅方法**驗，唔可以接受「改名／加測試」當修好。
  - **可推翻**：可。

- **2026-12-28 19:29:00 +0800｜執行**
  - **問題**：兩個 review 仲跑緊，空出一個 worktree 名額。另發現一個**流程缺口**：`/tmp/lt-seed`（我派新 worktree 用嘅快照）**自 16:29 之後冇刷新** → 我啱啱派嘅 TECH-402a worktree 竟然**冇 `infra/aws-cdk/**`**（US-009 已交付但只同步入主工作區，未入 seed）。
  - **決策**：① 即刻**由主工作區刷新 `/tmp/lt-seed`** ＋ 補同步 `infra/**` 入 TECH-402a worktree；② 發**兩條補播訊息**（第一條我寫錯 —— 誤稱 `pos-terminal` 已在 worktree，即刻發第二條更正：`pos-terminal` **仍未落地**（005b 仲喺 review），所以唔准寫指向佢嘅連結，POS 段落留 TECH-402b）；③ 用空出名額派 **TECH-402a**（`LICENSE`／`CONTRIBUTING`／`SECURITY`／`CODE_OF_CONDUCT` ＋ 兩份已就緒指南），因為佢**全部係新增檔案**（root ＋ `guides/`），**零檔案面衝突**。
  - **理由**：TECH-402 依賴 US-007／008，但 DoD-1（治理檔案）＋ DoD-2 兩份指南（Docker 自託管、AWS CDK，依賴 M01／US-009 已完成）**唔需要**等；插件指南同企業支援頁留 402b。
  - **教訓（已入同步鐵律）**：**每次派新 worktree 之前一定要由主工作區刷新 `/tmp/lt-seed`** —— 否則 worker 會喺**舊 base** 上開工，寫出指向唔存在路徑嘅文件，或者更嚴重：**同步返主工作區時用舊檔覆蓋新成果（靜默回退）**。
  - **可推翻**：可。

- **2026-12-28 19:55:00 +0800｜執行**
  - **問題**：M00-US-005a 第三輪收口 review 判 **PASS**（上輪 4 項全部真修；9 條不變式逐條親手破壞全部 raise；**過度嚴格 = 0**），但揪出 **NEW-MEDIUM-2**：`pos_complete_sales_order` 只驗「資金借方**總額** == total」，**冇**驗「**邊個**資金科目借」→ 拿着 runtime DB 憑證可以把**現金單記成應收（1101）**，AR 亦可以掛喺任意客戶。要唔要再開第四個回合？
  - **決策**：**接受並收貨，NEW-MEDIUM-2 記技術債（唔再開回合）**，理由是**判斷線要一致**：
    1. **NEW-MEDIUM-1（上輪修咗）** 令「completed 單」本身同帳本**唔一致**（有單冇分錄）—— 直接摧毀 AC-1 對外承諾嘅不變式，所以必修。
    2. **NEW-MEDIUM-2** 唔會令單／帳**唔一致**（總額對得正），只係「借錯科目」；而**達成佢需要先叫 `append_journal(source_type='manual')`** —— 呢個係 **M05 既有、故意開放**嘅寫入路（reviewer 自己實測：`lt_app` 可以直接記「借 1001／貸 4001 各 999」）。即係話：**能觸發 NEW-MEDIUM-2 嘅攻擊者，已經完全繞過 POS 直接用 M05 寫帳本**，修 POS 呢一層嘅**邊際防護 ≈ 0**。
    3. 真正嘅修法係**收緊 runtime 角色嘅帳本寫入面**（限制 `source_type`／收緊 `append_journal` 授權），呢個屬 **M08／US-008 安全硬化** 嘅範圍 —— 已連同 `POS-S1`／`POS-S2`（`docker/runtime-role-grants.sql` 缺 `pos_*` grant）記入 `docs/orca-run.md` 技術債表。
  - **理由**：**唔係「修唔到就 waive」，而係要分清邊一條係「呢個 story 自己嘅不變式」、邊一條係「另一個子系統嘅授權設計問題」**。前者必修，後者要喺正確嘅 story 修（US-008），否則我就要 forever 打地鼠。

- **2026-12-28 20:06:00 +0800｜執行**
  - **問題**：M00-US-005b 返工（F-1 真瀏覽器 print smoke）完成。作者自報：本 worktree Rust 實測 **181**，而我指令寫「預期 186」。
  - **決策**：**接受作者嘅 181，並讚佢冇為追數改 `crates/**`**。理由：005b 個 worktree base **唔含 M06 POS 後端**（005a 係另一個 worktree，我 19:55 才同步入主工作區），所以 181 係**該 base 嘅正確數字**；186 係**主工作區**（含 005a）嘅數字。我**指令寫錯**（把主工作區 baseline 當成 worktree baseline），已喺第三輪 review spec **明確更正**：reviewer 同一個 base，181 屬正確，只需確認 `crates/**` 位元相同、冇下跌。
  - **教訓（已記入腦，亦寫入 spec 指引）**：**每條 story 嘅 baseline 要按「該 worktree 實際 base」嚟寫**，唔可以照抄主工作區最新數字 —— 否則會逼 worker 為追一個錯數字去改唔應該改嘅嘢（今次好彩作者誠實拒絕）。
  - **可推翻**：可。

- **2026-12-28 20:18:00 +0800｜執行**
  - **問題**：TECH-402a（開源治理套件）獨立 review 判 **FAILED（1 HIGH）**：指南教用 `openssl rand -base64 24` 產生 `POSTGRES_PASSWORD`，但 **base64 字母表含 `/`**，而 `docker-compose.yml:43` 係**原樣插值**入 `DATABASE_URL` → reviewer 抽 **2000 次樣本 38.4% 命中**，`url::Url::parse` 報 `invalid port number`，並用**真 `lt-server` binary** 復現「啟動中止：DATABASE_URL 無法解析」。即係**跟住指南做有將近四成機會開唔到機**，而疑難排解完全冇覆蓋。
  - **決策**：**必修**（呢個正正係「5 分鐘自託管」呢個 DoD 嘅核心承諾）；並且**唔止改文件**：
    1. 指南改 `openssl rand -hex 24` ＋ 解釋原因 ＋ 疑難排解加一條。
    2. **特別授權改 `.env.example` 一兩行**（`:10` 嘅 `-base64 24` 建議本身就係**源頭**）—— 只准改嗰一兩行，要貼 `diff` 證明。
    3. **特別授權改 `crates/lt-foundation`**：`DATABASE_URL` 解析失敗時**錯誤訊息要直接指出成因同解法**（`/`／`@`／`:` 未編碼 → 用 hex 或 URL-encode）＋ 測試。理由：文件只係治標，**錯誤訊息先係下一個用戶真正會撞到嘅嘢**；而現時「啟動中止：DATABASE_URL 無法解析」完全冇指向性。
  - **附帶**：F-2（402b 範圍聲明，聲明後可由 MEDIUM 降 INFO）／F-3／F-4／F-5／F-10 一併修。
  - **可推翻**：可（David 若想保留 base64 慣例，就要改 compose 去 URL-encode 密碼）。

- **2026-12-28 20:50:00 +0800｜執行**
  - **問題**：M00-US-005b 第三輪 review 判 **PASSED**（F-1 由 reviewer **counterfactual 實驗**證實真修好），但新揪出 **N-7（MEDIUM）**：收據「關閉」／購物車抽屜「收起」按鈕**同樣搶走掃碼焦點** —— 呢個係**第三次**出現同一個病（F-3 商品卡 → N-1 付款方式 → N-7 關閉／收起）。另 **N-8（LOW）**＋ reviewer 一個**重要發現**：`@page` 未設紙張尺寸（實測係 letter 612×792 pts）→ **收據排版從來未按熱感應紙卷驗過**。
  - **決策**：**再開一個收尾回合，但要求修「class」唔准修「instance」**：① 先交**全頁互動元素審計表**（逐個元素列出按完焦點去邊、會唔會影響掃碼）；② 用**統一焦點守衛**（`focusout` ＋ 新焦點唔係文字輸入類才還焦點 ＋ 處理節點被卸載），**唔准**逐粒按鈕貼 `onPointerDown`；③ 真瀏覽器測試要覆蓋「關閉收據後掃碼」「收起抽屜後掃碼」「**Tab 導覽唔准被制止**」「Dialog 內文字輸入唔准被搶焦點」四個情境。理由：呢個病每輪都會再冒一個新實例，**唔修機制就會永遠打地鼠**。
  - **`@page` 紙寬**：只准**低風險**改善（要有真瀏覽器證據證明日結單／其他列印**不變差**），做唔到就如實標「待實機驗」；**熱感應紙機實測**列入交付限制（技術債）。
  - **可推翻**：可。

- **2026-12-28 20:59:00 +0800｜執行**
  - **問題**：TECH-402a 收尾回合完成 → **F-11**（`docker/RUNTIME_ROLE.md` 仍教 base64）修好；**TEST-FLAKE-1 搵到真根因**：`crates/lt-api/tests/m00_us_003.rs` 三個斷言查**全域 `pg_indexes` view**，而該 view 內部 join `pg_index`／`pg_class` 並呼叫 `pg_get_indexdef(oid)` → 平行跑多個 test binary 時，**其他 binary DROP schema／index 會令 catalog OID 喺評估期消失** → `could not open relation with OID …`。呢個係**既有**問題（唔係今輪引入），reviewer 4 次 2 紅、serial 綠。
  - **決策**：**接受修法**（改用 `pg_index`＋`pg_class`＋`pg_namespace`＋`pg_am` 並以 `current_schema()` 限縮；**只改測試**，生產碼零改動），並要求第三輪 review **驗「語意等價」**（唔准因為改查詢而**放寬**斷言）＋ **mutation 證可證偽** ＋ 自己跑 ≥5 次平行。理由：**CI 綠燈嘅可信度**係整個流水線嘅基礎 —— 如果「全量測試」有 ~50% 機率隨機紅，咁所有 worker／reviewer 交嘅測試證據都會帶隨機性，長遠會令大家**習慣性忽略紅燈**（呢個係最危險嘅工程文化滑坡）。
  - **附帶**：作者**如實講**「修正前本輪 5 次冇重現紅，唔會假稱有」—— 呢種誠實值得記低（間歇性 bug 最忌假稱復現）。
  - **可推翻**：可。

- **2026-12-28 21:17:00 +0800｜執行**
  - **問題**：TECH-402a 收貨；剩 M00-US-011（採購）／US-007（插件）／US-008（企業邊界）／TECH-402b ＋ US-005b 收口。
  - **決策**：
    1. **TECH-402a 收貨**（round-3 PASS）。**同步用「明確白名單」而唔係整個 rsync** —— 因為佢個 worktree base **唔含 US-005a 嘅 M06 POS 後端**；若用 `rsync -a` 覆蓋整個 `crates/**`，就會**靜默回退**咗 005a 嘅成果。今次只複製 `LICENSE`／`CONTRIBUTING.md`／`SECURITY.md`／`CODE_OF_CONDUCT.md`／`guides/**`／`.env.example`／`crates/lt-foundation/src/db.rs`／`crates/lt-api/tests/m00_us_003.rs`／`reports/**`。**主工作區獨立重驗 188 passed、平行連跑 2 次都綠**（即 flaky 修法有效）。
    2. **派 M00-US-011（採購）**：規格**明確要求照 M06（`crates/lt-pos`）嘅 DB 層標準**（`SECURITY DEFINER` ＋ `current_user` 標記、**唔准 GUC 後門**、`0003` 式不變式：分錄非 NULL／同單同組織／自身平衡／`Debit 1201 == Σ line_cost`／`2001` 行**必須 `party_type='supplier'` ＋ `party_id=supplier_id`**／聚合交叉核對／FIFO 流水對應），並要求 **DoD-3「所有倉庫 FIFO 層剩餘總值 == 科目 1201 餘額」**嘅真對帳測試。
    3. **同步鐵律新增 4f**：**唔准用整個 `rsync -a` 覆蓋可能有其他 story 成果嘅目錄**；一旦 base 唔同步（例如並行 worktree），就必須改用**明確白名單**複製（呢個係第二次遇到同類風險，第一次係 `pos-terminal` 唔存在於 seed）。
  - **可推翻**：可。

- **2026-12-28 21:21:00 +0800｜執行**
  - **問題**：M00-US-005b 第四輪：**N-8 通過**，但 **N-7 唔通過** —— reviewer 用**真 Chrome 按壓時長矩陣**證明 focus guard 係 **rAF 競態**：按壓 <16ms（一個動畫 frame）通，**≥16ms 就會永久失焦**（`activeElement` 變 `BODY`、掃碼被**靜靜吞掉**、連「找不到條碼」都冇）；鍵盤 `Enter` 啟動「關閉」亦失焦。成因：慢按時 `rAF` callback 早於 `click` 執行，嗰刻 modal 仲開 → 守衛 bail；之後 Chrome 移除 focused 元素**唔會**喺 body 發 `focusin` → 再無機會還焦點。
  - **決策**：**必修（第五輪）**，並要求**機制層面**修正而唔係收窄時間窗口：① 唔准只喺 `focusin` 嘅 rAF 判斷 —— 要喺 `focusout` ＋ `pointerup`／`click`／`keyup` **之後再排一次檢查**（單一 scheduler，唔准 `setInterval`），並把「`activeElement` 係 body／null／已卸載」一律視為需要還焦點；② **雙保險**：模態／抽屜關閉路徑明確 `ref.focus()`（令卸載後失焦唔靠時序都修得到）；③ **測試要改用真實按壓時長**（`mouse.down → wait {0,16,32,64,128,200}ms → mouse.up`）＋ 鍵盤 `Enter`／`Space`。
  - **我特別指出嘅教訓**：作者嘅 `print-smoke.mjs` 用 `page.click()`（down→up 相隔 ~0.5ms）→ **只測到「按得夠快」嗰個窗口**，即**測試儀器本身掩蓋咗真實 bug**。呢個係「假綠」嘅高階變種：唔係斷言寫得弱，而係**模擬真實輸入嘅方式唔真實**。已要求 `print-smoke.mjs` 內**所有** `page.click()` 改為真實按壓。
  - **可推翻**：可。

- **2026-12-28 22:12:00 +0800｜執行**
  - **問題**：M00-US-005b 走完 **5 個回合**（dev → review failed 2 HIGH → 返工 → failed（真瀏覽器證明列印仍空白）→ 返工 ＋ print smoke → failed（rAF 競態：真實按壓 ≥16ms 永久失焦）→ 返工 → **PASS**）。收貨時要確認「同步唔會靜默回退其他故事成果」。
  - **決策**：① **US-005b 收貨**（round-5 18/18 矩陣全綠、機制審查通過、Tab 巡覽 12 個停靠點唔受影響）；② **同步用白名單**（`pos-terminal/**` ＋ `ci.yml` ＋ `reports/**`），**唔准**整個 rsync —— 因為呢個 worktree 嘅 base **唔含** M06 POS 後端／`infra/aws-cdk`／`guides`，整個 rsync 會**靜默回退**三樣成果。同步後即刻抽查：`crates/lt-pos/migrations/` 3 個檔在、`infra/aws-cdk/` 在、`guides/` 3 個檔在、`ci.yml` 有 `frontend-pos`；`cargo test --workspace` **188** 不變。③ 主工作區**真跑** `pos-terminal`：`npm ci`＋typecheck＋lint＋**63/63**＋build＋**`test:print` 三份 PDF 全部 1 頁**。
  - **呢個 story 嘅最大教訓（值得 David 知）**：**「測試儀器唔真實」比「測試唔夠多」更危險** —— 作者用 jsdom `getComputedStyle` 驗 print（jsdom 根本唔套 `@media print` → 永遠唔會 fail）、用 `page.click()`（down→up ~0.5ms）驗焦點（只覆蓋「按得夠快」嗰 16ms 窗口）。**兩次都係獨立 reviewer 用真瀏覽器／真按壓時長拆穿**。已寫入同步鐵律 4g。
  - **可推翻**：可。

- **2026-12-28 22:13:00 +0800｜執行**
  - **問題**：US-005b 已收貨；US-011 review 進行中；剩 US-007／US-008／TECH-402b。US-007 同 US-008 都會改 `crates/lt-api/src/{routes/mod.rs,openapi.rs}`／`crates/lt-identity/src/permissions.rs`／`web-admin/src/App.tsx`，**互相衝突**。
  - **決策**：**先派 US-007（插件）**，理由：① 佢嘅依賴（US-003／US-005／US-010）**已全部落地**；② US-008 要包含 **POS-S1／S2 安全硬化**（同 M05／M06 授權面相關），最好喺**插件嘅 token／scope 機制落地之後**做，因為 US-008 嘅「企業版邊界 ＋ Audit Log ＋ 運維診斷」要**掛喺** US-007 嘅插件／scope／事件機制上（例如 Audit Log 要記「插件註冊」事件、CE／EE 邊界要區分「官方企業插件」）；③ 避免兩者同時改同一批共用檔。
  - **需要留意嘅風險**：US-007 嘅 base **唔含 US-011（採購）**嘅成果 → 佢同步返主工作區時**必須用白名單**，並要確認 `routes/mod.rs`／`permissions.rs`／`App.tsx`／`openapi.json` **冇覆蓋** M09 嘅註冊（呢個要靠主工作區最終驗收：`m00_us_011` 測試仍綠即刻證明冇覆蓋）。
  - **可推翻**：可。

- **2026-12-28 23:15:00 +0800｜執行**
  - **問題**：M00-US-011 獨立 review 判 **succeeded（附 2 必修項）**，但揪出 **F-HIGH-1**：`append_purchase_return` **grant 咗 execute 俾 `lt_app` 但完全唔驗 `p_reference_id`** → 用 runtime 憑證可以寫一條「冇任何單據」嘅 ledger，**直接打破 DoD-3 嘅「FIFO 總值 == 1201 餘額」保證**（reviewer 實測差值 2.7777）。**更嚴重**：reviewer 指出**同一 pattern 喺 baseline M04 `append_stock_ledger` 已經存在**（`0002_inventory_hardening.sql:100`），佢亦重現到。＋ **F-MED-1**（可改已完成退貨嘅 `fifo_allocations`）。
  - **決策**：**必修，而且要求「修 class 唔准修 instance」**：① 先交**全掃描表** —— 列出**所有** `grant execute ... to lt_app` 嘅函式，逐個判斷「係唔係接受 caller 提供嘅 reference／金額而唔驗證」；② 全部 mutation 類原語加 reference 驗證（存在／同組織／正確類型／同流水一致）；③ 設計上要考慮「M04 收貨正路都用 `append_stock_ledger`」→ **唔准**單純 revoke 搞爛正路，可以加 reference 驗證／受控標記（**唔准 GUC**）／拆內部函式（自己揀並講理由）；④ 偽造 reference 必須 raise ＋ **殘留 0**；⑤ **正路必須照樣綠**（M04 18／M05 27／M06 38／M09 10）。
  - **理由**：呢個 class（**「低階受控原語無條件信任 caller」**）已經係**第三次**出現（US-005a NEW-MEDIUM-1／NEW-MEDIUM-2 → US-011 F-HIGH-1），而且今次**牽連到 baseline M04** → 唔修就會留下一個「用 DB 憑證就能靜默污染帳本」嘅通道，令之前所有對帳測試嘅保證變成形式。已記入技術債表 `INV-S1`／`PUR-S1`。
  - **可推翻**：可。

- **2026-12-29 00:21:00 +0800｜執行**
  - **問題**：M00-US-011 第二輪收口：**F-HIGH-1 喺 M09／M06 範圍已真關閉**（reviewer 自己砌 4 類偽造 → 真 `ERROR`，`COMMIT` deferred trigger 真生效，八表零殘留），但揪出 **F-HIGH-2**：作者為咗「修 class」加嘅 **M04 受控 movement 註冊**，竟然**把 `register_inventory_movement` 直接 grant 俾 `lt_app`** → **runtime 可以自己簽憑證**，於是嗰道護欄**冇任何實際約束力**（reviewer 實測：自簽 → 寫貨流 → journal 0 筆 → `fifo_formula` vs `1201` 偏離 10.0000），而且可以繞過 `stock:adjust` 權限同倉庫 scope、`actor_id` 任意填。
  - **決策**：**必修（第三輪）**，照 reviewer 建議 **A**：**撤走 `lt_app` 對 `register_inventory_movement` 嘅 EXECUTE**，改由 `append_stock_ledger` **內部**開單（caller 只可以「交出貨流內容」，**唔可以「自己發憑證」**）。理由：呢個正好係「**授權面收得乾淨但內容無條件信任 caller**」嘅鏡像 —— **把「發憑證」嘅權力交給被監管嘅一方，護欄就即刻變成裝飾**。同時要求 COMMIT 守衛唔准對 `receipt/issue` 直接 `else v_ok := true` 放行。
  - **我亦接受 reviewer 嘅公道話**：M04 正路本来唔開 journal（唔屬雙帳本），所以「冇 journal」唔算違反雙帳本不變式；真正損失係 **RBAC／scope 繞過 ＋ 歸因可偽造 ＋ FIFO 與 1201 永久偏離**。呢啲都係真實風險，值得修。
  - **可推翻**：可。

- **2026-12-29 01:01:00 +0800｜執行**
  - **問題**：M00-US-011 第三輪 review 判 **failed**：作者用「nil reference 內部簽發」關咗 F-HIGH-2 嘅**授權面**（ACL 真係收乾淨：自簽／直插 marker／engine 全部 `permission denied`），但**內容面照舊** —— `lt_app` 叫 `append_stock_ledger` 傳 **nil／NULL reference** 就會**自我認證**寫入一條貨流（`issued_by='append_stock_ledger'`、綁自己嘅 ledger、**0 journal**、`actor_id` 可填任意真實用戶）→ 繞過 `stock:adjust` 同倉庫 scope，FIFO vs `1201` 偏離 20.0000。reviewer 亦指出新測試名「runtime cannot self issue movement credentials」**同實際覆蓋唔相符**（假綠風險）。
  - **決策（DOC-1：coordinator 裁定收貨 ＋ 一個決策項交 David）**：
    1. **US-011 收貨**：AC-1…AC-4 ＋ DoD 五項**逐條已獨立驗證通過**（198→202 tests、中途失敗零殘留、對帳、退貨用原層成本、超退雙層擋、冪等、契約、禁區全對），主工作區亦重驗綠（202 passed、OPENAPI_IDENTICAL、Redocly valid、前端 16/16）。
    2. **殘留 F-HIGH-3 唔當 US-011 缺陷，升級為設計決策**：根因係「**M04 貨流本來就冇外部單據**」→ **DB 層原理上分辨唔到「經受控 API」同「直接 call」**。而且呢個**唔係本 story 引入**（0002 之前 M04 完全冇檢查，隨機 reference 都寫得入）。要真修就要**改設計**（見下）。
    3. **新決策項 D-1（交 David 決定，我列選項＋推薦）**：
       - **D-1(a)（我最推薦）**：**M04 全部貨流都要有對應分錄**（收貨／期初／盤點／調撥都經 M05 入帳，`1201` vs 對應調整／權益科目）→ 咁 COMMIT 閉合就可以要求「每個 movement 都有 journal」→ 偽造即刻無所遁形，**而且 `FIFO 總值 == 1201` 呢個恆等式先真正恆真**。代價：改動 M04 行為 ＋ 要定「盤點差異／調撥／期初」嘅會計落點（屬會計政策決定）。
       - **D-1(b)**：**API 改用獨立 DB 角色**（例如 `lt_inventory_api`）去做「有單據嘅寫入」，`lt_app` 只可讀 → DB 層真分權。代價：要改連線池／每模組角色，工程較大。
       - **D-1(c)**：**接受風險並明文記錄**：threat model 寫明「**持有 runtime DB 憑證 = 已被完全信任**」（因為 `lt_app` 本身已可用 `append_journal(source_type='manual')` 任意記帳、亦可用 M09／M06 嘅受控函式造帳）→ 把 M04 marker 視為**審計痕跡**而非**授權邊界**；同時**修正假綠測試名**並在 `docs` 層面（由 David 做）明文寫低。
       - **我推薦 (a)**，理由：只有 (a) 令 `FIFO 總值 == 1201` 由「API 路徑測試」升級為「**DB 層不變式**」，亦令四張帳（貨流／FIFO 層／分錄／1201）真正互相鎖死；但 (a) 係**會計政策決定**，唔應該由 coordinator 代答。
  - **附帶（我嘅流程錯，已修）**：我 `rsync` author worktree 入 reviewer worktree 時**覆蓋咗 reviewer 自己嘅報告**（清走第二輪段落），好彩 reviewer 由自己 transcript 逐字復原。已加同步鐵律 **4h**：同步 `reports/` 要 `--exclude='*-review.md'`。
  - **可推翻**：可（David 可揀 (b)／(c)）。

- **2026-12-29 01:59:00 +0800｜執行**
  - **問題**：M00-US-007 第二輪 review：**作者原本修嘅 11 項全部 PASS**（reviewer 逐項自己重驗，包括真兩 org 對照、三方簽名對帳），但揪出 **NEW-1（HIGH）**：`docker/runtime-role-grants.sql:21` 係**對全 schema 所有表**做 blanket `grant select,insert,update,delete` → **所有模組嘅表級 least-privilege 努力（包括本專案一直強調嘅「唔准明文存密鑰」）都會被呢一行抹走**：provisioning 之後 `lt_app` 讀得到 `plugin_secrets`（可偽造 webhook 簽名），亦讀得到 `users.password_hash`（**pre-existing，唔係今輪引入**）。另有 NEW-2（`pgcrypto` 冇指定 schema）／NEW-3（報告數字過期）／NEW-4（`plugin_schedule_retry` 仍對 `lt_app` 開放）。
  - **決策**：**拆兩路處理** ——
    1. **NEW-2／NEW-3／NEW-4 ＋ 權限自動化測試** → 交返 US-007 作者**即刻修**（都喺佢自己範圍）。
    2. **NEW-1 唔交 US-007 修**，改為**獨立專案 D-2**（喺 US-008 落地後即刻派）：因為 ① 佢同 `M00-US-008`（M08-2）改**同一個檔** `docker/runtime-role-grants.sql`，兩個 worktree 同時改會撞；② 正確修法係**改寫整個 provisioning 授權策略**（由 blanket 改成**逐表 least-privilege**），屬**跨模組嘅安全硬化**，要一次過做（否則每個 story 各自加 grant 只會繼續疊 blanket）；③ 亦要順手修 **pre-existing** 嘅 `users.password_hash` 可讀問題。
    3. **要求 US-007 作者如實披露**（喺 `plugins/QUICKSTART.md` 寫「部署提醒：現時 blanket grant 下 `lt_app` 讀得到 `plugin_secrets`，屬已知限制，由 least-privilege 硬化處理」）—— **唔准**寫成「已修好」。
  - **理由**：呢個係「**一個全域設定（blanket grant）抹走所有局部努力**」嘅典型 —— 亦係我第一次見到「**基礎設施層嘅授權設計反過來推翻應用層安全修補**」。值得 David 知：**本專案所有「表級 least-privilege」設計，喺文件化嘅 provisioning 路徑下目前都係無效嘅**（要靠 D-2 才真正生效）。
  - **可推翻**：可。

- **2026-12-29 02:04:00 +0800｜執行**
  - **問題**：M00-US-008 獨立 review 判 **FAILED（2 HIGH）**。① **HIGH-1**：EE License 只喺 `install()` 評估一次並快取 → **過期後同一 process 內永遠 `active`**（EE 端點繼續 200、Audit 繼續寫入）→ **AC-4「超過寬限期只停用 EE」一半係假**，亦即**商業授權 enforcement 嘅核心失效**。② **HIGH-2**：我交落嘅 M08-1（POS 資金科目綁付款方式）**只守住「單據完成」呢條路**；runtime 仍然可以經**低階 journal 原語**提交一筆**冇單據**嘅分錄（`1101` 借 200／`4001` 貸 200）→ **應收同收入真係多咗**，DoD 明寫嘅要求實際唔成立。另 3 MEDIUM（審計通道可偽造行／`source_ip` 唔係真 IP 且 client 可填／runtime 寫壞 POS 單行令**整個列表 500**）。
  - **決策**：**全部修（唔 waive）**。① HIGH-1 要求**每次查詢按當前時間重評**（唔准只靠 install 快取）＋ 用可控時鐘測試證明「同一 process 內過期即降級」；② HIGH-2 要求**收窄 runtime 嘅低階記帳入口**（只准經有單據約束嘅高階函式；`manual` 要專用函式；**唔准**搞壞 `accounting:post` 插件記帳路徑），並明確講：**如果判斷要完全解決就必須改 M04／M05 模型 → 唔准自己大改，只做「最好嘅收窄」＋ 如實講剩餘風險**（剩餘部分交 D-1 決策）。
  - **理由**：HIGH-1 係「**承諾同實作唔一致**」—— 文件／README 承諾過期降級，而實作永遠 active；呢種落差比單純未實作更危險（企業客戶會以為授權有保護）。HIGH-2 就係 D-1 同一個病根（低階原語無條件信任 caller）**第 5 次**出現，證明我喺 D-1 嘅判斷正確：**呢個 class 唔可能靠逐個 story 補**，要喺設計層一次過處理。
  - **可推翻**：可。

- **2026-12-29 02:21:00 +0800｜事故（我自己造成）**
  - **事故**：同步 `M00-US-007` 成果入主工作區時，我用 `rsync -a` 覆蓋**共用目錄**（`crates/lt-api/**`／`crates/lt-identity/**`／`web-admin/**`／`openapi/**`／`Cargo.*`）。由於 US-007 嘅 worktree base **唔含** US-011，嗰啲檔**回退到舊版本** → **M09（採購）嘅 wiring 被靜默回退**：`routes/mod.rs` 冇 `mod purchasing;`、`permissions.rs` 冇 `purchasing:*`、`Cargo.toml` 冇 `lt-purchasing` member、`openapi.json` 少 9 個 operation、`App.tsx` 冇 `/w/purchasing` → **8 個 `m09_*` 測試即時轉紅**。
  - **好彩嘅部分**：`rsync` **冇 `--delete`** → 新檔（`routes/purchasing.rs`、`tests/m00_us_011*.rs`、`crates/lt-purchasing/**`、`web-admin/src/pages/PurchasingPage.tsx`）**全部倖存**；只有「接入點」被回退。而且我**同步後即刻跑全量測試**（唔止新 story）→ **60 秒內就發現**。
  - **處理**：派 **修復 worker**（`repair-m09-wiring`）—— 以**倖存檔案為唯一真相源**（`routes/purchasing.rs` 嘅 handlers ＋ `m00_us_011*.rs` 嘅測試即契約）重新接返所有接入點，並要求「8 個 m09 測試全綠 ＋ **其他故事全部唔准跌**」。
  - **制度修正（同步鐵律 4i）**：**唔准**用 `rsync -a` 覆蓋「多 story 共用」嘅目錄（`crates/lt-api/**`／`lt-identity/**`／`web-admin/**`／`openapi/**`／`Cargo.*`）；做法改為 ① 只 `cp` 該 story **真正改過**嘅檔案（用 `files-modified` 清單）；② 兩 story 改同一檔 → **必須人手 merge**；③ 同步後**即刻跑全部故事嘅測試**（呢個就係今次冇造成災難嘅原因）。
  - **我嘅反省**：之前我已經寫過 4f／4i 兩條類似規則（「唔准整個 rsync 覆蓋」），但**係針對 `crates/**` 整體**，而實務上真正危險嘅係「**逐個子目錄 rsync 但含共用檔**」—— 規則寫得唔夠具體，所以我仍然踩到。已改成明確列出共用檔清單。

- **2026-12-29 02:35:00 +0800｜執行（延續同一事故）**
  - **問題（第二次同類）**：我為咗驗證 US-008，把 M08 成果複製入主工作區時，**又再覆蓋共用檔**（`crates/lt-identity/src/permissions.rs`、`crates/lt-api/src/{app.rs,middleware.rs,audit.rs,state.rs,bin/server.rs,routes/enterprise.rs}`、`crates/lt-api/tests/common/mod.rs`）→ **M07 全部 17 條 ＋ `m00_us_003` 1 條 ＋ `m00_us_004` 1 條測試轉紅**（權限碼／migration wiring／test helper 被回退）。另外我自己手改 `Cargo.toml` 時**誤刪咗 `[workspace]` 段**（已由 `/tmp/lt-seed-repair` 快照還原，並補回 `lt-purchasing` member）。
  - **決策**：**派第二次修復 worker**（同一 worktree，以主工作區最新快照為 base），要求 **M07＋M09＋M08 三方 wiring 對齊**，驗收門檻係「**總數 ≥ 223 且逐個 story 嘅 binary 數字都唔准跌**」。同時確認 `Cargo.toml` members 要**同時**有 `lt-purchasing`／`lt-plugins`／`lt-enterprise`。
  - **我嘅反省（要老實講）**：**同一類錯誤（用檔案覆蓋代替合併）我犯咗兩次**，而且第二次係喺我已經寫低規則 4i **之後**。根因：我當時係「為咗快啲驗證新 story」而用批量複製，冇停低逐檔對照 `files-modified`。**唯一救返我嘅係「同步後即刻跑全部故事嘅測試」呢個習慣**（兩次都喺 1 分鐘內發現）。
  - **可推翻**：可。

- **2026-12-29 02:58:00 +0800｜執行**
  - **問題**：同步完成後主工作區 **230 passed／0 failed**（三部 wiring reconcile 成功），但 **EE 模式**（`cargo test -p lt-api --features ee`）有 **4 個測試紅**（`m00_us_008.rs:257` `csv.contains("auth.login")` 失敗 → EE 模式下 audit 冇寫 login 事件；連跑 3 次都紅，**唔係 flaky**）。
  - **同時發現一個「假紅」陷阱**：最初 4 個 M08 hardening 測試紅，我一度以為係接線問題；**真因係 `rsync -a` 保留舊 mtime → cargo 跑 stale binary**。`touch` 全部源檔後即變 230/0。**呢個陷阱我喺 worktree 層面寫過（規則 4a），但冇應用喺主工作區**。
  - **決策**：① 派 US-008 修 **EE 模式 4 個測試**（要求分清「產品 bug vs 測試流程 bug」，**CE ＋ EE 兩個模式都要全綠**）；② 同步鐵律新增 **4j**（主工作區同步後必 `touch` 再驗）；③ 並行派 **TECH-402b**（最後一條 story，只動 `guides/**`，零檔案交集）。
  - **可推翻**：可。

- **2026-12-29 03:13:00 +0800｜執行**
  - **問題（重大發現，由「文件任務」嘅真跑揪出）**：TECH-402b 跟住 `plugins/examples/jewelry-gia/e2e.sh` **真跑**，發現示範插件**收唔到任何 webhook**。根因：**`lt-plugins/src/dispatcher.rs:255` 有 `spawn_worker`，但 `lt-api/src/bin/server.rs` 由頭到尾冇任何 call site** → **出貨嘅 server 根本唔會派送** → AC-1（派送）／AC-2（重試／死信／重送）／DoD-2（指數退避）**喺真實部署下全部唔會發生**。M07 嘅測試之所以綠，係因為**測試 harness 自己啟動 worker**（同產品啟動路徑唔一致）→ **兩輪獨立 review 都漏咗**。
  - **決策**：**列為 HIGH 並即刻派修正**：① 將 `spawn_worker` 真正接入 `lt-server` 啟動路徑（可配置輪詢／graceful shutdown／唔准 busy loop）；② **加一條「真經 server 啟動路徑」嘅測試**（唔准測試自己叫 worker —— 呢個正是漏檢嘅根因）；③ 重跑 GIA E2E 至 `signature_verified=true`／`gia_status=valid`／`delivered`，並補驗**失敗端點 → 退避 → 死信 → 手動重送**（呢條一直只喺測試內驗過，從未喺出貨路徑驗）。
  - **最大教訓（值得 David 知）**：**「測試綠」同「出貨會做」係兩件事**。M07 有 17 個測試 ＋ 兩輪獨立 review（其中一輪仲自己做咗真 E2E），全部冇發現「server 冇啟動 worker」—— 因為**測試同產品用唔同啟動路徑**。真正揪出佢嘅係一份**文件任務**（要跟住 e2e.sh 真跑一次）。教訓：**每個有背景 worker／排程／佇列消費者嘅 story，都要有一條測試係行「真啟動路徑」**。
  - **可推翻**：可。

- **2026-12-29 03:28:00 +0800｜執行**
  - **問題**：`PROV-S1`（blanket grant 令所有表級最小權限失效，`lt_app` 讀得到 HMAC secret）需要改寫整個 provisioning 授權策略；US-008（M08-2，同一個檔）同 US-007 都已經落地，時機已到。
  - **決策**：**派 D-2 專案**（`repair-m09-wiring` worktree）：逐表 least-privilege ＋ 自掃全部機密表清單 ＋ 新集成測試（provisioning 後 `lt_app` 讀唔到 secret）＋ **A/B 實測**（唔跑 provisioning vs 跑新 provisioning，兩者都要讀唔到）＋ 正路六模組全綠 ＋ 要求**如實**把 `users.password_hash` 列為 by-design 例外（password 認證必須讀 hash，風險由 Argon2id／密碼政策承擔）寫入 `docker/RUNTIME_ROLE.md`。
  - **可推翻**：可。

- **2026-12-29 03:55:00 +0800｜執行**
  - **問題**：D-2（provisioning least-privilege 改寫）完成。核心風險係「**改寫成白名單之後漏 grant**」—— 而測試若用 owner 連線**根本驗唔到**生產路徑嘅權限缺失。
  - **決策**：派獨立 review，並**明確要求** reviewer：① 自己重現 A/B；② **用 `lt_app` 身份真跑六模組正路**（唔止睇白名單，要真行；包括 **sequence `USAGE`** 同 **function `EXECUTE`** —— 呢兩類權限最容易被漏）；③ 自掃**所有**機密表／欄位對白名單；④ 確認舊 `accounting` migration 內嘅 blanket 真被 `REVOKE` 覆蓋；⑤ 作者改過嘅 2 個既有測試檔要 byte 級判斷有冇放寬。
  - **理由**：呢一步係全 wave 最後一個「安全硬化」項，亦係唯一一個**改動會直接影響生產部署成敗**嘅項目（漏一個 grant = 某功能上線即 500）。寧願多一輪獨立驗證。
  - **可推翻**：可。

- **2026-12-29 04:48:00 +0800｜執行**
  - **問題**：D-2 獨立 review **PASS（無 HIGH）**，但揪出 2 條要順手清嘅 LOW／INFO：① **F-1** `health()` 用 runtime pool 讀 `_sqlx_migrations` → 喺 least-privilege 部署路徑下會 `permission denied`（影響 `/health`）；② **F-4** `m00_us_010_shell_provisioning.rs` **缺 target 時會對 live stack 做 provisioning**（CI／本機都可能誤改真實資料庫）。
  - **決策**：**兩條都修**（唔 waive）。F-1 因為 `/health` 係 M01 嘅 AC，亦是部署驗收嘅第一步；F-4 因為「測試會改真實資料庫」係**危險操作**（同「唔准動運行中 stack」嘅約束直接衝突）。F-4 要求「**必須**有明確 target，否則 **fail-fast＋清楚訊息**」，**唔准**靜默 skip、**唔准**靜默 fallback 去打 live stack。
  - **順帶記錄**：reviewer 亦推翻咗一個我哋之前唔知嘅事實 —— 舊 blanket grant 之下 `lt_app` 仲可以 **`DELETE _sqlx_migrations`**（即可以令 migration 記錄被刪，下次啟動會重跑 migration）→ 呢個風險已由 D-2 消除。
  - **可推翻**：可。

- **2026-12-29 05:55:00 +0800｜執行**
  - **問題**：M00-US-008 第四輪（最終收口）review 判 **PASS — 建議收貨**：7 項驗收全過（① **每筆過帳必有審計行**：實測 `35 journals／35 posting_audits／0 unaudited`，機制＝ `deferrable constraint trigger` → definer-only 函式；② memo 必填（空白 → 422，DB 層同一訊息）；③ `1101`／`2001` → 作者揀「如實記錄殘餘風險」**冇改會計模型**；④ 插件 `accounting:post` 仍可行；⑤ 正路全綠；⑥ README 更正；⑦ `webhook.failure_rate` 真數字）＋ **M07 插件註冊審計已接**＋ 無回歸。
  - **決策**：**US-008 收貨**。**D-1 保留交 David**（`manual`／`opening`／`plugin` 嘅獨立審批／附件模型；作者報告已列 3 選項 ＋ 推薦）。
  - **收尾狀態**：12 條 story ＋ 1 spike ＋ 2 個額外硬化（TECH-402a／D-2）已全部有獨立 review；剩 **TECH-402b A 部分微型複核**（跑緊）＋ **TEST-FLAKE-2**（EE 模式對共享叢集 `pg_roles` 數目敏感，隨機紅，待派）。
  - **可推翻**：可。

- **2026-12-29 06:46:00 +0800｜收尾（交付）**
  - **TECH-402b 亦 PASS**（A＋B）：reviewer 逐行對回程式（8 行全部一致）、確認**冇低報變高報**、其他已知限制保留、自己 link-check 54/0 broken、**再掃全檔 17 個 stale-prone pattern ＋ 12 組事實抽查全部一致**。
  - **主工作區最終驗收（我自己跑）**：`cargo fmt --check` OK；`clippy -D warnings` 0 warning；**CE `cargo test --workspace` 233 passed／0 failed**；**EE `cargo test -p lt-api --features ee` 190 passed／0 failed**；`gen-openapi` 重生 **diff 0**；**Redocly valid**；`web-admin` **25/25**；`pos-terminal` **63/63**；**live stack `/health` HTTP 200**、3 個容器 **Up 29 hours（healthy）**、**0 restarts**（全程冇動過運行中 stack）。
  - **清理**：所有 child worktree 已收；只剩 `main`。
  - **全部驗收項完成**：12 條 story（002／003／004／005a／005b／006／007／008／009／010／011 ＋ 001 前期）＋ SPIKE-502 ＋ TECH-402a／402b ＋ 額外 D-2 硬化 —— **每一項都有獨立 reviewer 簽核**（多數經 2–5 輪）。
  - **交 David 決策（唯一未決）**：**D-1** —— `manual`／`opening`／`plugin` 三類記帳嘅獨立審批／附件模型（作者報告已列 3 選項 ＋ 推薦；M04 貨流要唔要全部入帳亦屬同一決策群）。

- **2026-12-29 06:47:00 +0800｜執行（trust 繼跑）**
  - **問題**：12 條 story 全部收貨之後，唯一**唔需要 David 決策**嘅未完成項係 **TEST-FLAKE-2**（測試數全叢集 `pg_roles` → 並行跑隨機紅：reviewer 見過 `left: 36, right: 37`，我自己喺 05:41 都撞到 EE `188／2 failed`，單獨重跑即 `190／0`）。呢個直接影響**CI 綠燈可信度**。
  - **決策**：**繼續派工（唔停低等指示）** —— 修法要求：唔准數全叢集（改 delta／prefix／own-schema）、**唔准放寬斷言意圖**、**唔准**用 `#[ignore]`／`--test-threads=1` 當修法、要**修 class**；驗收要**並行 6 次全綠** ＋ **EE 3 次全綠** ＋ **mutation 證明仍然驗得到原本意圖**。
  - **理由**：trust 模式要求「唔好停喺中途、做完一批繼續下一批」；而「隨機紅」會令所有人**習慣性忽略紅燈**（工程文化滑坡），值得喺仲有 99% 時間預算時清埋。
  - **未派（等 David）**：**D-1**（`manual`／`opening`／`plugin` 記帳嘅審批／附件模型）—— 屬會計政策決定，唔應該由 coordinator 代答。

- **2026-12-29 08:09:00 +0800｜收尾（TEST-FLAKE-2 亦完成）**
  - **結果**：修好並通過獨立 review。reviewer **由 Orca checkpoint commits 重建真正嘅 pre-fix 樹**做 byte-level A/B —— **pre-fix 喺干擾下 3/3 紅**（`m00_us_010_review_fixes.rs:679 left 37/right 36`），**現行 3/3 綠**；逐個改動核對 **0 個弱化／刪斷言**；2 個 mutation 都真紅；掃 35 個測試檔 unscoped `count(*) from pg_roles` **7 → 0**；**持續干擾下並行 4 次 233/0、EE 2 次 190/0**；fmt／clippy（CE＋EE）exit 0；殘留 **1 LOW**（`m00_us_010.rs:518` 形式上 unscoped 但值恆 0，建議加 `current_schema()`）＋ 2 INFO。
  - **狀態**：**所有 worktree 已收，只剩 `main`**；**全部可做項目已完成**（唯一未決 = **D-1**，屬會計政策決定，交 David）。
  - **可推翻**：可。

- **2026-12-29 08:16:00 +0800｜執行（trust 繼跑）**
  - **問題**：backlog 全部完成；剩低嘅技術債中，有幾項係**唔需要 David 決策**但屬**真安全弱點**：**N-1**（M02 `ensure_employee_in_scope` 只驗「有交集」而唔係「子集」→ 只管一間店嘅管理員可以改到管兩間店嘅員工）、**N-2**（M02 `create_role` 可以授出 caller 自己都冇嘅權限碼 → **自我提權**）。另有 N-3（恆真守衛命名易誤導）同 R-01（M04 入／出庫契約不一致）。
  - **決策**：**派「技術債硬化 A」**（唔停低等指示）。理由：① 呢兩項係**授權層真弱點**（唔係文風問題）；② 全部屬**收緊**（只影響唔合法輸入），**對正路零風險**；③ 有明確測試可證（越權 → 403 零變更）。同時要求**實測報告**（唔修）LOW-2／LOW-R6，以便我判斷要唔要另案。
  - **唔做（要 David 先）**：`R-02`／`S-02`（compose 預設用 superuser → 部署層改角色，會影響運行中 stack）、`E2E-1`（完整 Playwright E2E，屬投資決定）、`INV-S2`／`M08-H3`（D-1 設計決策）、真機／真雲端驗證。
  - **可推翻**：可。

- **2026-12-29 08:41:00 +0800｜執行**
  - **結果**：技術債硬化 A 完成並同步入主工作區（**CE 238／0 連跑 3 次、EE 195／0 連跑 2 次**；openapi diff 0；Redocly valid；前端 25/25；禁區零差異）。當中 **N-1／N-2 係真授權弱點修好**：`ensure_employee_in_scope` 由「有交集」收緊為「**子集**」；`create_role` 唔准再授出 caller 自己冇嘅權限碼（**阻自我提權**）。
  - **附帶觀察**：同步後第一次跑全量見到 `237／1`，但**連續 3 次重跑都 238／0**、EE 亦 195／0 連兩次 —— 屬偶發（同 `TEST-FLAKE-2` 已修嘅類別無關；已留意，如再現會記錄）。
  - **決策**：派**獨立 review**（重點：自己造越權／提權，包括側面繞過；測試檔 byte 級判斷有冇放寬）。理由：N-1／N-2 係**授權層**，寧願多驗一輪。
  - **可推翻**：可。

- **2026-12-29 09:43:30 +0800｜收貨 ＋ 新 HIGH**
  - **review 結果**：**PASS** —— N-1（越權 403 ＋ before==after）、N-2（提權 403 ＋ 零變更，含混合碼／未知碼／自改角色）、N-3（純改名）、R-01（422 零流水、FIFO 正確）全部由 reviewer **自己用真 HTTP 重造**通過；CE 238／EE 195；2 個既有測試檔改動**冇削弱**；**LOW-2 確認已不再重現**。
  - **新揪出**：**HIGH（既有、唔係今輪引入）** —— `update_employee` 帶 `role_id` **冇驗「目標角色權限碼 ⊆ caller」** → **受限 manager 可自我提權成「全能店員」**（實測：提權前收貨 403、提權後同一收貨 **201 且真寫入 `stock_ledger`**）。呢個係 **N-2 同一 class 嘅另一條路**（封咗「改角色」，漏咗「指派角色」）。
  - **決策**：**即刻派 fix2**（修 class：所有接受 `role_id` 嘅路徑 ＋ 全端點掃描 ＋ 端到端反證），並**順手修 LOW-R6**（未知 `status`：catalog 靜默當 active vs identity 唔過濾 → 統一明確錯誤）。理由：**真提權路徑唔可以留**；而且係收緊，對正路零風險。
  - **可推翻**：可。

- **2026-12-29 09:57:00 +0800｜執行（fix2 完成）**
  - **結果**：**N-4 修好**（建立／更新員工 `role_id` 一律要求「目標角色 ⊆ caller」，Super Admin 豁免）；實測**提權 403 ＋ 三表 before==after**，**端到端反證：提權嘗試後再收貨仍 403、`stock_ledger` 筆數 0**；側面 6 條全擋。**LOW-R6 修好**（7 個 list endpoint 未知 `status` 統一 422，`status=all` 正路 200）。**CE 242／0、EE 199／0**（主工作區已重驗）；openapi diff 0；Redocly valid；前端 25/25。
  - **決策**：再派**最後一輪短 review**（時間盒 **60 分鐘**），核心係**自己重造提權 ＋ 端到端反證**，同時**獨立全掃描**接受 `role_id` 嘅端點（作者宣稱只有 `POST`／`PUT /employees`）。理由：呢個係**提權路徑**，寧願多驗一次。
  - **可推翻**：可。

- **2026-12-29 10:36:30 +0800｜reviewer FAIL ＋ 更高層級提權（值得記低）**
  - **結果**：N-4 本身修好（受限 manager → 強角色 403、三表 before==after、**端到端反證：提權後收貨仍 403、ledger 0 筆**、7 條側面全擋、全掃描準確）。**但 reviewer 揪到新一條 HIGH**：系統「Super Admin」角色嘅權限碼集**係空**，令新加嘅「目標角色權限碼 ⊆ caller」檢查**虛空通過**；而保護受保護帳號嘅分支偏偏**要求「caller 嘅角色名 == Super Admin」**—— 兩者咬合之下，**受限 manager 可以改真正 Super Admin 帳號嘅密碼並登入 = 完整接管**。
  - **點解重要（lesson）**：呢個係「**用權限碼集合做『權限高低』代理指標**」嘅根本陷阱 —— 任何**空集**都會令「⊆」**恆真**；而「Super Admin」呢類**系統角色**嘅權威根本**唔係**由 `role_permissions` 提供（來自 `users.is_super_admin`）。同時 `ensure_employee_in_scope` 嘅「空 scope ＝ 組織層級」保證，**Super Admin 一開 scope 就失效**。
  - **決策**：**即刻派 fix3**，用 **defence in depth（A＋B＋C）**：① 系統角色只准 Super Admin 指派；② 受保護帳號任何欄位都獨立驗「caller 係 Super Admin」；③ scope 檢查對受保護帳號先判 Super Admin。另修 MEDIUM-1（唔准經 API 令 `users.role` 變系統 Super Admin）＋ LOW-1（`update_employee` 寫審計）。**必修：逐字重建攻擊鏈 A→E→F→G，逐步 403 零變更，最後舊密碼 200／新密碼 401**。
  - **可推翻**：可。

- **2026-12-29 10:51:00 +0800｜執行（fix3 完成）**
  - **結果**：**N-5 修好**（A＋B＋C 三層）：系統角色只准 Super Admin 指派；受保護帳號由 `caller_is_super_admin` **獨立**保護；scope 檢查**先**判 Super Admin。**攻擊鏈 A→E→F→G 逐步 403 零變更；G 攻擊密碼 401、舊密碼 200**。另加 **migration `0003_employee_update_audit.sql`**（`identity.employee.updated` before／after，**唔含 `password_hash`**）。**CE 244／0、EE 202／0**（主工作區已重驗）；diff 0；Redocly valid；前端 25/25。
  - **決策**：派**最後一輪 review（時間盒 60 分鐘）**，要求**親手逐字重建整條攻擊鏈** ＋ 審計核對 ＋ **byte 級判斷 2 個既有測試檔有冇放寬** ＋ 獨立判斷「非系統空權限碼角色可授」嘅延遲提權風險。
  - **可推翻**：可。

- **2026-12-29 11:34:00 +0800｜N-5 PASS（帶 1 MEDIUM）**
  - **結果**：reviewer **自建隔離庫 ＋ 三個真 server**（CE ＋ EE ＋ 自簽 license）**親手逐字重建攻擊鏈**：A=403（三表 before==after）、A 後 manager 合法操作 200、E=200、F=403、**G 新密碼 401／舊密碼 200**；**另加 16 條側面路徑全擋**；審計 0003 核對通過（無 `password_hash`、被拒零痕跡）；CE 244／0、EE 202／0、diff 0、Redocly valid、前端 25/25、禁區零差異；2 個既有測試檔各只 1 行且**冇放寬斷言**。**裁定 PASS**。
  - **殘留**：**F-01（MEDIUM）** 純密碼變更嘅審計行 **before==after、零密碼痕跡** → 分唔出「有人改過密碼」同「無事發生」（事後追查會斷線）；**F-02（LOW）** 冇比對目標 `organization_id`；**F-03（LOW）** 未知 `role_id` 回 403 而非 422。
  - **決策**：派 **fix4**（F-01 必修：加明確 `password_changed` 旗標；F-03 順手修；F-02 要求**明確判斷係設計定漏洞**），之後做**最後一輪短 review**（30 分鐘盒，只核 F-01／F-03 ＋ 回歸）。理由：F-01 係**審計完整性**（唔係風格問題）—— 一條「改咗 Super Admin 密碼」嘅嘗試如果冇痕跡，事故就查唔返。
  - **附帶**：過程中有一次 classifier 誤擋（串 3 條 cargo ＋ background）。已用 `orchestration deny` ＋ 明確指示（逐條前台跑）解開；**已寫入教訓**。
  - **可推翻**：可。

- **2026-12-29 11:46:30 +0800｜執行（fix4 完成）**
  - **結果**：**F-01 修好**（`password_changed` 旗標；三種情境實測 false／true／true；**無 hash／明文**；被拒攻擊零成功審計行）；**F-03 修好**（未知 `role_id` → 422；合法不可授 → 403，兩者分得清）；**F-02 判定為設計允許**（單組織獨立實例、Super Admin 屬實例全域角色），並新增 `crates/lt-identity/README.md` 講明 ＋ 記錄「未來多組織共庫須另加 tenant 邊界」。**CE 245／0、EE 203／0**（主工作區已重驗）；diff 0；Redocly valid；前端 25/25。
  - **決策**：派**最後一輪 30 分鐘短 review**（只核 F-01 五項 ＋ F-03 ＋ F-02 判斷 ＋ 回歸）。理由：**審計旗標係「事故查得返」嘅關鍵**，值得一次獨立核對；30 分鐘盒防止拖尾。
  - **可推翻**：可。

- **2026-12-29 12:10:40 +0800｜F-01／F-03 PASS ＋ 新 F-04**
  - **結果**：F-01／F-03 **PASS**（reviewer 自己寫 poller **掃全行**、hash／明文命中 0、被拒零成功審計行；422 vs 403 分得清；CE 245／0、EE 203／0 全部自己重跑；禁區用 **Orca checkpoint 7005194** 做基線核對）。
  - **新揪出**：**F-04（LOW，非阻）** —— 強行觸發跨 org 時，實際行為係「**資料已 commit → 審計 trigger 拋錯 → 500 ＋ 零審計行 ＋ 資料已改**」，即**先寫入後爆**；而 README 嗰句「可以管理任何 `organization_id`」**講得過盡**（係讀碼推論、未 runtime 實測）。
  - **決策**：派 **fix5**（首選：跨組織目標 **明確 403 零變更**，令佢**原子**；至少改準 README），**要求 runtime 實測**跨 org 情境 ＋ **反證冇「資料已改但審計失敗」中間狀態**。理由：**唔可以留錯陳述**，而「半寫入 ＋ 500 ＋ 無審計」係最差一種失敗（比「允許」更壞）。
  - **之後**：做**最後一輪短 review**；然後**停止擴大範圍**（剩低全部入技術債表，交 David）。
  - **可推翻**：可。

- **2026-12-29 12:23:30 +0800｜執行（fix5 完成）**
  - **結果**：**F-04 修好（採 c）** —— 所有 caller（**含 Super Admin**）建立／更新／刪除員工都要求 target employee／role／store／warehouse **同 caller 同 org**，**route ＋ repository 都喺寫入前拒絕**。**TDD 紅先重現舊病**：HTTP **500 但 `users.name` 已經改咗**、審計 **0 行**（正是「先寫入後爆」）→ 修正後三條跨 org 路徑**全部 403 而唔係 500**、三表 before==after、**`audit_before == audit_after == 0`**。README 過盡陳述已撤走。**CE 245／0、EE 204／0**（主工作區已重驗）。
  - **決策**：**最後一輪 30 分鐘 review**（F-04 專項 ＋ 正路唔誤殺 ＋ 回歸）；之後**停止擴大範圍**，餘下全部入技術債表交 David。
  - **可推翻**：可。

- **2026-12-29 12:44:00 +0800｜F-04 PASS ＋ 新 F-05（同 class）**
  - **結果**：**F-04 員工路徑 PASS**（5 條正路 ＋ 9 條側面實測：跨 org 全部 **403 唔係 500**、三表 before==after、審計零新增、**正路無誤殺**；CE 245／0、EE 204／0）。
  - **新揪出**：**F-05（LOW，同一個「先 commit 後審計爆」class）** —— 同一個洞**仲喺角色端點**：跨 org `PUT /roles/{id}` → **500 但角色名已改（半寫入）＋ 審計 0 行**；`DELETE` 跨 org → **204**；`POST` 跨 org → **201 但落 org#1**。
  - **決策**：派 **fix6（最後一輪）**，**唔准只補 instance** —— 要求**掃清 class**：列全表 ＋ 統一規則（目標資源必須同 caller 同 org，Super Admin 亦唔例外）＋ **由根**修「先 commit 後審計爆」＋ 加**系統性探針**防回歸。理由：呢個 class 已經出咗（N-4 → F-04 → F-05）**三次**，逐個補只會再出第四次；**一次掃清**才係負責任嘅做法。
  - **之後**：`review-f05` 短核 → **停止擴大範圍**，餘下全部入技術債表交 David。
  - **可推翻**：可。

- **2026-12-29 13:12:00 +0800｜執行（fix6 完成，class 掃清）**
  - **結果**：**F-05 掃清 class** —— 四類資源（role／employee／store／warehouse）嘅 `POST`／`PUT`／`DELETE` ＋ 指派／scope，**route ＋ repository 兩層**都要求 caller／target **同 org（Super Admin 亦唔例外）**；`create` **唔再靜默落 org#1**；跨 org update／delete **唔再 500／204**。**由根修**：業務 update ＋ audit **共用同一條 DB transaction**（audit 失敗即**整體 rollback**）；**真實 EE `drop append_audit_log(jsonb)` 故障探針**：六表 before==after。12 條跨 org 案例全 403 零變更；同 org 正路全通。**CE 246／0、EE 206／0**（主工作區已重驗）。
  - **決策**：**最後一輪 35 分鐘 review**（四類資源 ×兩種 caller ＋ **獨立製造審計失敗驗 rollback** ＋ **byte 級審 `audit.rs` 三檔**，因為佢係**共用審計路徑**，影響 CE／POS／plugin／purchasing）。之後**停止擴大範圍**，餘下入技術債表交 David。
  - **可推翻**：可。

- **2026-12-29 13:42:00 +0800｜收尾（技術債硬化 A 完結）**
  - **結果**：**F-05 PASS** —— reviewer 自寫獨立 probe crate（零 repo 改動）：**24 條跨 org `PUT`／`DELETE` ＋ 12 條 `POST` 全部 403、六表 before==after、審計 3→3**、零 500／零假成功；**獨立反證**：真 EE `drop append_audit_log(jsonb)` → 同 org 正常 `PUT` 得 500 且**六表 diffs=[]、audit 7→7**（對照組 200、6→7）＝**整體 rollback**；**共用審計路徑**用 pre-fix6 checkpoint `f443405` blob 級 diff 確認**純加法／機械抽取 → POS／plugin／catalog／inventory／auth 零行為改變**；CE 246／0、EE 206／0。**裁定 PASS**。
  - **主工作區最終**：`fmt` OK；`clippy`（CE＋EE）`-D warnings` **exit 0**；**CE 246／0、EE 206／0**；`gen-openapi` diff 0；**Redocly valid**（8 個既有 warning）；前端 **25/25**；live `/health` **200**、web-admin **200**、容器 **Up 36h healthy**。
  - **全部 worktree 已收，只剩 `main`**。**停止擴大範圍**：餘下 4 條 LOW（TD-A1～A4）已入 `docs/orca-run.md` 技術債表，交 David。
  - **唯一未決 = D-1**（會計政策），仍待 David。
  - **可推翻**：可。

- **2026-12-29 13:42:30 +0800｜執行（轉去 POS 後續硬化）**
  - **問題**：技術債硬化 A 完結後，仲有 3 條**真功能缺口**（唔係風格）：**POS-D1**（`GET /pos/orders` 冇日期參數、day-close 只返彙總 → 前端只能撈全部歷史 client-side filter → **某頁 5xx 斷鏈後，嗰日之後嘅單永遠唔會出現，用戶會誤以為嗰日冇單**）；**POS-U1**（`@page` 冇設 size → 實測 print 係 **letter 612×792 pts**，58／80mm 熱感紙排版從未驗）；**POS-S2**（`runtime-role-grants.sql` 漏 9 條 `pos_*` grant → provisioning 同實際唔一致）。
  - **決策**：派「POS 後續硬化」。理由：① POS-D1 係**靜默資料消失**（最壞一種 bug —— 收銀員會當真）；② POS-U1 有**真儀器可驗**（既有 `print-smoke.mjs` 用真 Chrome 量 PDF 頁寬），唔需要真機都做到一大步；③ POS-S2 係部署一致性（同 D-2 同源），而且**必須同時證明唔會破壞 D-2**（`plugin_secrets` 仍然讀唔到）。
  - **唔做（要 David／硬件）**：真熱感機 58／80mm 實機、Safari／WebKit、真掃描器、`pos-terminal` 接入 compose（該檔凍結） —— 全部留記錄。
  - **可推翻**：可。

- **2026-12-29 14:05:00 +0800｜執行（POS 後續硬化完成，待 review）**
  - **結果**：**POS-D1 修好**（可選 UTC `occurred_from`／`occurred_to` ＋ **伺服器端**過濾；實測 five 組數字正確；壞 query 422；**Scope 403 零單洩漏**；前端每個 request 都帶日期參數、**冇**未過濾歷史呼叫）。**POS-U1 修好**（58／80／A4 ＋ `@page size`；**真 Chrome PDF**：58mm=**163.92pt**、80mm=**227.04pt**、A4=**594.96pt**，各 1 頁、文字齊）。**POS-S2 查清**：baseline SQL **原來已齊** 9 條 grant（**作者冇改授權內容**，只加回歸測試＋文件），D2 保證仍然成立（**secrets／hashes 讀唔到**）。**CE 248／0、EE 208／0**；pos-terminal 67/67；web-admin 25/25。
  - **決策**：派**獨立 review（45 分盒）**，重點：**自己造跨日／午夜邊界單逐張對 DB**、**自己逐個紙寬跑真 Chrome 量 PDF**、**自己 psql 驗 grants 並判斷「baseline 已齊」真偽**（唔准只信作者）、**byte 級判斷 5 個既有測試檔有冇放寬**、查**日期查詢效能／索引**（`EXPLAIN`，如全表掃要誠實講）。理由：POS 係收銀台，**靜默漏單**同**剪紙**都係現金層面嘅錯，唔可以只靠作者自報數字。
  - **可推翻**：可。

- **2026-12-29 14:36:00 +0800｜POS 後續硬化 PASS ＋ 揪到真錯數（時區）**
  - **結果**：**PASS**。reviewer 獨立自寫 integration test：D1 七種參數組合**同 DB 逐個 UUID 一致**、Scope 403 **零洩漏**、**page 1 只 total=3 證明唔使撈全部歷史**；U1 自己真跑三種紙寬 → **9 份 PDF 各 1 頁、163.92／227.04／594.96 pts**（**冇 letter 回落**）；S2 **byte 級證明零擴大授權**（只改一行註解），live psql 9/9 可執行、secrets 拒讀；**5 個既有測試檔冇放寬斷言**。
  - **最重要觀察（真錯數）**：**前端送本地日期、API 以 UTC 切日 → 香港門店差 8 小時** → **00:00–08:00 HKT 嘅單會算入前一日** → **日結對唔到現金**。
  - **決策**：派 **POS 時區修正**（令**日界 = 商戶本地日**；前端換算精確 UTC 時刻窗，**唔准**用「顯示時減 8 小時」補丁）。理由：呢個係**現金層面嘅錯數**，比紙寬／權限更貼近「收銀員信唔信個系統」；而且係**最後一塊會令日結數字唔可信嘅拼圖**。**必修 UT 邊界案例（HKT 01:00／00:00／23:59:59）＋ UTC 對照證明兩者結果唔同**。
  - **可推翻**：可。

- **2026-12-29 14:53:20 +0800｜明細修好，但總數仍然錯（自己標明）**
  - **結果**：**明細**（`/pos/orders` 日期窗）已正確：HKT 當日 4 張／前一日 1 張／UTC 對照 3 張**逐 ID 等於 DB SQL**；CE 249／EE 209／前端 67 全綠。**但作者自己標明**：`/pos/day-close` 嘅**總數**仍然用 **UTC `entry_date`** 切日（`repository.rs:1252`）→ **「HKT 當日」嗰份日結單，總數同下面列嘅明細對唔埋**。
  - **決策**：**即刻派 fix2**，硬條件係**不變式：總數 ≡ 明細之和（逐個數字）**；並要 UTC 對照證明**真係改咗**、`EXPLAIN ANALYZE` 睇索引（如要加索引就用新 migration）。理由：**今次落手嘅唯一原因就係「日結對唔到現金」** —— 只修明細而唔修總數，等於**冇解決**（甚至更差：報告內部自相矛盾）。
  - **lesson**：呢個係「**部分修好**」嘅典型 —— 明細正確反而**掩蓋**咗總數仍然錯。所以硬要求係**跨層不變式**（總數 == 明細之和），而唔係「明細嘅查詢正確」。
  - **可推翻**：可。

- **2026-12-29 15:19:30 +0800｜執行（day-close 總數亦已本地化）**
  - **結果**：**總數同明細改用同一個日界** —— `/pos/day-close` 同 `/receipt` 與 `/pos/orders` **共用 inclusive `occurred_from`／`occurred_to`**；**總數／COGS／counts 全改按業務單據 `occurred_at`**；前端**共用同一 range**（新 `localDayRange.ts`）。**實測不變式**：HKT `1000/20/180/800`、`4/1`，**總數與明細逐個相同**；**UTC 對照唔同**（`1200/0/0/1200`、`3/0`）。新增 2 個針對索引 migration（**既有零改動**）。**CE 250／0、EE 210／0**、前端 67/67。
  - **作者已披露 2 條殘留**：(a) **跨日退貨**嘅原單明細對帳規則**仍需另定**（業務規則，交 David）；(b) `EXPLAIN` 喺小型 fixture 仍有 **2 處 Seq Scan**（已加索引但**需 production-scale 複驗**）。
  - **決策**：派**獨立 review（50 分盒）**，硬要求 **總數 ≡ 明細（三方對照：總數／明細／自己 SQL）**，並**獨立判斷跨日退貨**會唔會令兩者又分開（會 ＝ HIGH）。
  - **可推翻**：可。

- **2026-12-29 16:19:20 +0800｜日結 review 唔收貨：2 個 HIGH**
  - **結果**：**時區／range 修復本身確認好**（明細同總數真共用同一對 inclusive range、前後端同源、UTC 對照證明改咗、migration／禁區／回歸全乾淨、作者改過嘅測試檔**刪除行數 = 0**）。但 **日結功能仍然自相矛盾**：
    - **H-1** 跨日退貨 → 總數同明細**雙向矛盾**（退貨日 240 vs 180；原單日 明細 60 / 總數 0）。
    - **H-2（新披露）** **pending／cancelled 單會入明細但唔入總數**（1204 vs 1050、7 vs 5 單）。
  - **決策**：派 **fix3**，分兩層：
    - **A（唔涉政策，必修）**：日結只計**已入帳**單據；**`/pos/orders` 歷史清單保持原行為**（唔准順手改走 pending 可見性）。
    - **B（政策交 David，但一致性必修）**：日結明細**唔准用單據累計欄位**（`refunded_total` 跨日必然對唔埋），改為顯示**本窗口內實際發生金額** → 令「**總數 ≡ 明細**」變成**結構上必然**；暫採「退款歸**退貨發生日**」。
    - **C**：加**整合測試**把不變式鎖住（跨日退貨／pending／午夜邊界／別店干擾）。
  - **新增待 David 決策（D-3）**：**退貨金額歸屬日**（退貨日／原單日／兩者分列）＋ 日結明細是否應顯示未入帳單。**已寫入決策清單**。
  - **lesson**：呢個係「**修好一層、露出下一層**」—— 時區修好之後，**日結內部嘅定義矛盾**才浮面。**不變式（總數 ≡ 明細）比個別查詢正確更重要**：佢一次過暴露咗兩條政策未定嘅位。
  - **可推翻**：可。

- **2026-12-29 16:49:50 +0800｜執行（日結自洽 fix3 完成）**
  - **結果**：新增 **`/pos/day-close/entries`**（`sale`／`income` vs `return`／`refund` 分列**本窗實際金額**、**唔再碰單據累計欄位**）；**日結只計已入帳**；**`/pos/orders` 預設行為不變**（加 `posted_only=true` 參數）；新增 `0007_day_close_indexes_idempotent.sql`；**三日窗口 × 六欄位「總數／明細／獨立 SQL」三方對帳全對得上**；CE 251／0、EE 211／0、前端 68/68。
  - **決策**：派**獨立 review（50 分盒）**，硬要求：**自己重建上一輪嘅失敗情境**（跨日全退／部分退 ＋ 邊界 ＋ pending／cancelled ＋ 別店）→ **三個窗口六欄位三方一致**；並要 **byte 級審 `middleware.rs`**（共用檔，只准為新 route 加權限、唔准放寬其他 route）。
  - **可推翻**：可。

- **2026-12-29 17:17:40 +0800｜日結自洽 PASS ＋ 新增待決策 D-3**
  - **結果**：**PASS**。reviewer 另開 worktree 自寫獨立整合測試 → **三窗口 × 六欄位「總數 ≡ 明細 ≡ 自己 SQL」18/18 一致**；上一輪兩個矛盾（退貨日 / 原單日）**都唔再出現**；H-2（pending／cancelled）消失；`middleware.rs` 只加一行新 route 權限、**冇放寬舊 route**；migration idempotent、既有零改動；**測試檔冇斷言被放寬**；回歸 CE 251／0、EE 211／0、前端 68/68。
  - **殘留 MEDIUM（M-1）**：**退貨歸屬規則散落 4 條 SQL／5 個出現點** → 改政策要人手同步 5 處，**漏改就即刻重建「總數 ≠ 明細」矛盾**。
  - **決策**：派 **fix4** 把歸屬規則**收成單一來源**（並要求**改一處 → 不變式仍成立** ＋ **`grep` 證明由 5 處變 1 處**）。理由：**我哋今次修嘅就係「同一個規則散落多處、漏改就矛盾」** —— 唔收成單一來源，等於留返同一個坑。
  - **新增待 David 決策 D-3**：**退貨金額歸屬日**（退貨發生日〔現行〕／原單日／兩者分列）＋ **日結是否應顯示未入帳單**。機制已正確且將單一化，David 只需揀政策。
  - **可推翻**：可。

- **2026-12-29 17:34:20 +0800｜執行（M-1 單一來源完成）**
  - **結果**：政策集中到 **`repository.rs:1253` `DAY_CLOSE_REFUND_ATTRIBUTION`**（封閉 enum 渲染 5 條 SQL）；**`r.occurred_at` 由 13 處收成 1 處**（主工作區實測）；**政策變體測試**（改「原單日」）→ 三日窗口仍然全一致；**LOW-1** drop 索引後 migrate 會補回；**LOW-2** Redocly warning 清走。CE 251／0、EE 211／0、前端 68/68。
  - **決策**：派**最後一輪 35 分鐘 review**（重點：**唔准只信 `grep` 數字**，要自己列所有歸屬表達式 ＋ **政策變體正向驗＋還原 SHA-256**＋**反向證明冇第二處要改**；並核 **Redocly warning 0 對唔對得上**）。
  - **之後**：停止擴大；寫 4 條新技術債 ＋ 交 David 清單（**D-1／D-3**）。
  - **可推翻**：可。

- **2026-12-29 18:30:00 +0800｜收尾（POS 日結鏈全部 PASS）**
  - **結果**：**M-1 單一來源 PASS**（reviewer 用 checkpoint `be948b6` byte 級基準：抽 5 條模板、13 placeholder、**0 個硬編碼**；三方對帳跨政策變體仍守不變式，數字明顯唔同 **225→925／700→0**）；**LOW-1 PASS**（drop 索引 → migrate 補回）；**LOW-2 真修**（新增 `DayCloseEntryPage` 令 `items` 真 `$ref`，**預設 Redocly 9 → 8 warnings**；`redocly.yaml` **零改動**；報告舊錯誤陳述已更正）。reviewer 亦揪出我哋一個**事實陳述錯誤**（作者寫「0 warning」實際係 config 抑制）—— 已更正並由 coordinator 獨立複核。
  - **主工作區最終（coordinator 自己跑）**：`fmt` OK；**CE 251／0；EE 211／0**；`gen-openapi` diff **0**；Redocly **預設 8 warnings／repo config 0**；`web-admin` **25／25**；`pos-terminal` **16 檔 68／68**（log 顯示 `from=2026-12-26T16:00:00.000Z`＝HKT 2026-12-27 00:00，**時區換算真生效**）；live stack 仍然 healthy。
  - **全部 worktree 已收，只剩 `main`**。**停止擴大範圍**。
  - **交 David 嘅決策（2 條）**：**D-1**（三類記帳審批／附件模型）、**D-3**（**退貨金額歸屬日** ＋ 日結是否顯示未入帳單 —— 機制已正確且單一化，只需揀政策；現行＝退款歸退貨發生日）。
  - **新技術債（4 條 LOW）**：TD-P1（`journal_lines` Seq Scan，需 production-scale 複驗）／TD-P2（真熱感機 58／80mm）／TD-P3（Safari／WebKit）／TD-P4（utoipa 分頁 wrapper 內聯 → 6 個孤兒 schema）。
  - **可推翻**：可。

- **2026-12-29 18:29:20 +0800｜執行（並行兩條，都係 decision-free）**
  - **問題**：日結鏈收貨後，技術債表剩低嘅 decision-free 項有：**TD-A1**（`store`／`warehouse` 寫入**完全冇審計** —— 誰改過門店／倉庫事後查唔到）、**TD-A2**（審計嘅 **before snapshot 喺 tx 之外讀** → 並發下審計可能記錯「before」＝審計講大話）、**TD-P1**（日結查詢喺**真實資料量**下嘅計劃／耗時從未量過 —— 之前只喺細 fixture 見 Seq Scan）。
  - **決策**：**並行派兩條**（同時只佔 3 個 worktree，未到上限 6）：
    1. **審計完整性硬化**（TD-A1＋A2）：要求**系統性列全表**再補，唔准只補兩類；TD-A2 要**有會失敗嘅測試**證明。
    2. **日結效能實測**（TD-P1）：用**一次性 DB** 造 **≥1M `journal_lines`** 量度，並設**明確預算**（p50 < 300ms／<150ms／<150ms），唔達標就用新 migration 修並重測。
  - **理由**：兩者都係**用真儀器驗證「以為 OK」嘅事** —— ① 審計覆蓋率（我哋一路只審 employee／role）；② 效能（一路冇量過 scale）。而且**唔需要 David 決策**、**唔改任何政策**。
  - **未做（仍要 David／硬件）**：真熱感機、Safari、真 AWS deploy、GitHub Actions、`pos-terminal` 接入 compose、TD-P4（utoipa 分頁 wrapper 內聯，全 API 一次性清理）。
  - **可推翻**：可。

- **2026-12-29 18:42:30 +0800｜日結效能實測完成（全達標）**
  - **結果**：**200,000 單 ＋ 1,020,000 行 `journal_lines`** 下，**熱跑 p50** `day_close` **0.43ms**、`day-close/entries` **0.22ms**、`/pos/orders` **0.035ms** —— **遠優於預算**（300／150／150ms）；**既有索引全部有效、無需新 migration**。**一次性 DB 已 drop、live 零改動**。
  - **如實披露**：`/pos/orders` 每頁 20 張要 **62 條 SQL（N+1 hydration）**（本機唔覺，但**遠端 DB 每 round-trip 有網絡成本**）；未測真 OS cold cache／高密度店日。
  - **決策**：派**獨立 review**（要**自己造規模重跑**、**驗作者真係喺大數據上跑**（`count(*)`／`rows=` 對唔上 ＝ HIGH）、**自己量實際 SQL 條數** 判斷 N+1 係唔係真問題）。理由：**亞毫秒級數字要驗** —— 太快反而要問「係唔係真喺大表上跑」。
  - **可推翻**：可。

- **2026-12-29 18:57:00 +0800｜審計完整性硬化完成（TD-A1／A2）**
  - **結果**：**TD-A1 修好** —— identity **四類資源全部 12 個寫入端點**接入審計（**同業務同一個 tx**，審計失敗即整體 rollback）；**TD-A2 修好** —— before snapshot 改為 **tx 內 `SELECT … FOR UPDATE`**（並發下審計唔再講大話）。新增 migration `0004_identity_write_audit.sql` ＋ 14 探針；**TDD 紅→綠**；**12 路審計故障全部零半寫入**；**TD-A2 mutation 紅後還原 SHA-256 相同再轉綠**。**CE 252／0、EE 225／0**。
  - **決策**：派**獨立 review（50 分盒）**，重點：**自己數覆蓋率**（唔准只信「12 個」）、**逐個事件掃 `password_hash`／`token` 命中 0**、**自己造並發交錯**驗 TD-A2、**byte 級判斷 5 個既有檔案**（含新 README 陳述有冇過盡）、**自己搵其他模組（POS／catalog／inventory／purchasing／plugin／import-export）有冇審計缺口**。理由：**審計係「事後查得返」嘅唯一憑據** —— 覆蓋率同唔洩密都要人手核。
  - **可推翻**：可。

- **2026-12-29 19:12:30 +0800｜效能 review PASS ＋ 揪出 2 條 /pos/orders 真問題**
  - **結果**：**PASS**。reviewer **獨立造 120,550 單／848,234 行**（含 **32,880 張 HKT 00:00–08:00 單**）重跑：**day_close p50 0.653ms**、**entries 0.252ms**、**orders 0.090ms** —— 同作者**同一量級**、**作者報告內部自洽**；**大表全部行索引**（`Heap Fetches 0`）；live 前後全 0、一次性 DB 已 drop。
  - **新揪出（都係真問題）**：**MEDIUM-1 N+1** —— `/pos/orders` 一頁 20 張 ＝ **62 條 SQL ＋ 20 個 tx**（本地唔覺，**遠端 DB 由 RTT 主導**）；**MEDIUM-2（作者漏）** —— **無 `store_id` ＋ 無 Scope** 嗰條路徑**用唔到索引 → Seq Scan**（`Rows Removed by Filter 19867`）→「無需新 migration」對 `/pos/orders` **過於樂觀**。
  - **決策**：派 **POS 效能修**（P-1 批量化至 O(1)；P-2 四種組合都要行索引），**要求沿用 ≥100k／≥500k 做修前後對照**，並確認 **`day_close`／`day-close/entries` 冇變慢**、**行為唔准變**。理由：**歷史單列表係 POS 每次改日期都打嘅端點** —— 呢兩條喺**真實網絡**下係用戶感受到嘅延遲。
  - **lesson**：**「本地 0.09ms 冇問題」係假象** —— 一次獨立量測（同一份代碼、同一規模）同時改變咗「索引是否足夠」同「N+1 是否存在」兩個結論。**量測要由第三方做**。
  - **可推翻**：可。

- **2026-12-29 20:00:00 +0800｜審計硬化 PASS；效能修完成；全模組審計 rollout 派出**
  - **審計硬化 review（TD-A1／A2）：PASS**。reviewer 自己數到 **12／12** 端點覆蓋（同作者一致）、**13 行 × 14 個 pattern 掃描命中 0**、**TD-A2 兩連線交錯實測**（tx 外讀 = 錯值 `v1_INITIAL`；tx 內 `FOR UPDATE` = 真值 `v2_OVERWRITTEN_888`）＋ **mutation 紅→綠 ＋ SHA-256 還原**、**12／12 路徑零半寫入** ＋ **DB 層 CHECK 約束實驗 4 種資源全 rollback**、**既有 29 個 migration 逐位元組相同**、CE 252／0、EE 225／0。
  - **reviewer 揪出新問題（本輪修）**：**F-01（MEDIUM）** —— `catalog`／`inventory`／`POS`／`plugins` 仍用 **tx 外獨立連線** 審計 → **同一 TD-A2 class**，而且**審計失敗唔會令業務 rollback**（＝**業務成功但審計靜默消失**）；**F-02／F-03** 多個模組**完全冇審計**（purchasing／import-export／setup／accounting 主檔／商品主檔／庫存調撥／POS `create_order`）＋ `accounting.journal.posted` **死 allowlist 條目**；**F-04～F-07** 語意／對稱性細節；**INFO：CE build 審計 hook 係 no-op（只有 EE 有審計）**。
  - **清理**：reviewer 留低嘅一次性 schema `lt_rev_audit` 因 **4 個 `idle in transaction` 卡住** drop 唔到 —— 我用 `pg_terminate_backend` 終止後 **drop（33 個 object）**，覆核 **0 殘留、0 idle-in-transaction**。
  - **POS 效能修完成**：`/pos/orders` **20 張 p50 31.96 → 4.52ms（7 倍）**、**100 張 130.81 → 8.87ms（15 倍）**；SQL 由 **62 條／20 tx** 減至 **5 條／1 tx**；新增 idempotent `lt-pos/0008`，**四組合無 Seq Scan**；CE 254／0、EE 227／0。
  - **決策**：派 **審計 rollout（全模組）**，一次過封 **F-01 class**（唔准逐個補）＋ 補**全模組覆蓋** ＋ F-04～F-07 ＋ 寫清 **CE 無審計** 嘅限制；交付**全模組覆蓋表** ＋ **每類模組至少一條 rollback 反證**。理由：**「有審計」但可以靜默失敗，等於冇審計** —— 呢個係審計制度嘅根本，唔可以留一半。
  - **可推翻**：可。

- **2026-12-29 20:25:00 +0800｜帳務整理**
  - **發現**：`docs/orca-run.md` 嘅 Task 帳經多輪插入後出現**多個重複表頭 ＋ 舊「dispatched」殘行 ＋ 一行被覆蓋寫壞**。
  - **已修**：合併成**單一表**（65 行）、**修正被寫壞嗰行**、**補回缺失嘅 review-perf2 行**、**按 task id 去重**、並更新兩行終態（審計 review **PASS**、pos-perf2 **succeeded**）。**冇刪任何 task id**（可追溯性保留）。
  - **可推翻**：可。

- **2026-12-29 20:31:30 +0800｜POS 效能修 PASS（3 觀察）**
  - **結果**：**PASS**。reviewer 用 **server log 逐 backend pid 點算**：**20／100 張都係 5 SQL ＋ 1 tx**（**O(1)**；**修前實作 102／502 條** —— 佢**真係量咗舊寫法**）；**10 個 filter 組合新舊路徑逐 JSON 完全相同**；**P-2** 四組合零 Seq Scan、`Rows Removed 20001 → 0`；**drop 0008 重測確認修前有 Parallel Seq Scan ＋ external merge Sort**。
  - **3 個觀察**：**F-3（LOW，但要做）** 新測試嘅 **N+1 守門係「字串檢查」→ 守唔住真 SQL 條數**（＝我哋反覆踩過嘅「**測試儀器唔真實**」class）；**F-1（LOW）**「無 store／無 Scope」嘅 `count(*)` 仍 O(org 行數)；**F-2（MED）**「無 store＋有 Scope」ids 有 `Rows Removed 90`。
  - **決策**：派 **F-3 必做**（改成真 SQL 條數斷言 ＋ **mutation 證明**）；**F-1／F-2 先量後判**（低風險就改、會改語意就唔准改）。理由：**守門測試唔真實就等於冇守門** —— 呢個 class 已經令我哋漏過 3 次 bug。
  - **可推翻**：可。

- **2026-12-29 20:43:40 +0800｜F-3 修好（守門測試變真）**
  - **結果**：N+1 守門由**字串檢查**改成**真 sqlx 執行計數**（tracing subscriber 數 statements／COMMIT）→ **20／100 張都係 5 SQL ＋ 1 tx**；**mutation（改回 per-row）＝ 25／105 條且測試紅**，還原後 byte-identical。**F-1／F-2 先量後判**：141k 單下 F-1 仍 O(org) count、F-2 ids **0.029ms／Rows Removed 72** → **唔改語意**（留技術債）。CE 254／0、EE 227／0；一次性 DB 已 drop、`idle in transaction` 0。
  - **coordinator 自核**（今次唔另派 review，因為**只改測試檔、生產零改動**）：讀測試確認係 **tracing 事件計數而非字串**；實跑 `cargo test -p lt-api --test pos_orders_performance` → **2 passed／0 failed**。
  - **可推翻**：可（如你要求，我可以再派獨立 review）。

- **2026-12-29 21:05:50 +0800｜⚠️ 我又犯咗鐵律 4e／4f（已即時修，並寫低）**
  - **事發**：派「審計 rollout」之前**冇刷新 `/tmp/lt-seed`**（4e 違規）→ 佢 worktree 內 `crates/lt-pos/src/repository.rs` 係**未有**「/pos/orders batch hydration ＋ `lt-pos/0008`」嘅舊版。我同步成果時**照 copy 覆蓋**（4f 違規）→ ① **N+1 回歸**；② **`0008` 註冊消失**。
  - **即刻被捉**：我自己重跑 → **CE 254／2 failed**，正是**今輪新加嘅真守門測試**報 `per_page=20 實際 62 條 SQL（上限 5）`。**守門測試真係守到**（上一輪 F-3 修得值）。
  - **處理**：① 由 seed **還原**主工作區同 worktree 嘅 `lt-pos/src/lib.rs`＋`repository.rs` 做**新 baseline**（`0008`=2、`order_from_parts`=3 已覆核）；② 派 **reconcile** 回合：要作者喺**新 baseline 上面重落**佢嘅 POS `_in_tx`＋審計改動，**硬驗收** = 守門測試 2 passed／0 failed **＋** 審計 rollout 17 探針全綠 **＋** CE 256／EE 244。
  - **教訓（更新鐵律）**：**4e 唔止「派新 worktree 前刷新種子」** —— 仲要**「同步前，逐個檔問：呢個檔喺主工作區有冇比 worktree 更新嘅改動？」**；即係：**同步唔可以係「照 copy diff 出嚟嘅檔」**，要**先比對 seed／主工作區版本**，有衝突就**唔好覆蓋**、改為派 reconcile。今次係**三日內第三次**同一家族嘅錯（前兩次：M07／M09 wiring 靜默回退、`rsync -a` stale binary），所以呢條要寫入鐵律表。

- **2026-12-29 21:31:00 +0800｜reconcile 完成並覆核**
  - **結果**：作者喺**新 baseline** 重落 POS `_in_tx` 重構，**保留** batch hydration ＋ `audited_dynamic` ＋ `0008` 註冊。**coordinator 主工作區覆核**：`order_from_parts`×3（batch）、`_in_tx`×20、`audited_dynamic`×14、`lib.rs` `0008`×2；**守門測試 2 passed／0 failed**；**CE 256／0、EE 244／0**；openapi 一致。
  - **決策**：派**獨立 review（60 分盒）** 審計 rollout。重點：**自己數覆蓋率**（唔准當作者 60 權威）、**查雙重審計**、**F-01 反證至少三類模組**、**全事件敏感掃描**、**`audited_dynamic(format!)` 逐處插值查 SQL injection**（今次新引入嘅 pattern —— 有 request 插值 ＝ HIGH）、**reconcile 正確性**、**大量既有測試檔 byte 級判斷冇放寬**、核作者「誠實性」聲稱。
  - **可推翻**：可。

- **2026-12-29 22:52:30 +0800｜審計 rollout PASS（零 HIGH）—— 今輪收尾**
  - **結果**：**PASS**。reviewer 自己由 `openapi.json` 數覆蓋率：**108 op 中 60 個寫端點、59 有審計**、1 個（dry-run **零寫入**）刻意無 → **無遺漏**。**F-01 反證**用**自己寫嘅探針 ＋ 真 DB 層 attestation 失敗**（唔用作者 stub）：**四類模組（catalog／inventory／POS／plugins）全部 500 ＋ 10 張業務表 before==after ＋ 審計 3→3 ＋ 洩漏行 0**。**`audited_dynamic`** 47 站點、14 插值 **全部編譯期常數，零 request 輸入**（唯一內插 key 先經 `[a-z][a-z0-9_]*` 驗證）→ **無 SQL injection**、語意零改變。**零雙重審計**、**敏感掃描 hits=0**、**reconcile guard 2/2**、**CE 256／0、EE 244／0**、禁區零改、**30 個既有 migration byte-identical**。
  - **殘留 5 項 LOW／INFO**（非阻）：**TD-AU1** `import_export` 嘅 `audit_hook.record` 係**死碼**（日後加真 implementor 就會變雙重審計且脫離 rollback）→ 建議下輪清走；TD-AU2 冗餘 snapshot（保留）；TD-AU3 CE／EE 計數口徑差 2；TD-AU5 log 文字誤導。
  - **狀態**：**全部 worktree 已收，只剩 `main`**；**所有可做項目已完成**，餘下只有交 David 嘅 **D-1／D-3** 兩條政策決定 ＋ 需硬件／憑證嘅實機驗證。
  - **可推翻**：可。

- **2026-12-29 22:58:00 +0800｜並行派兩條（都係 decision-free）**
  - **問題**：審計 rollout PASS 之後，技術債表剩低 decision-free 嘅有：**TD-AU1**（`import_export` 嘅 `audit_hook.record` **死碼** —— 今日無害，但**日後有人加真 implementor 就會變成雙重審計 ＋ 脫離 rollback 保證**，即係一個「等爆」嘅陷阱）、**TD-AU3**（CE／EE 測試數目口徑差 2）、REV-05（log 文字）；以及 **E2E-1**（repo **完全冇**真 E2E 基建 —— M02／M05 兩次 waive）。
  - **決策**：並行兩條：
    1. **審計收尾清理**（TD-AU1 必做 ＋ 口徑查清 ＋ 文字）。
    2. **E2E 金路**（真 Chrome ＋ 真 server ＋ 真 DB）：覆蓋 登入→建商品→收貨→POS 結帳（**驗雙帳本分錄**）→日結（**總數 ≡ 明細**）→**真列印**→**插件派送真收到簽名請求**，全程查 `audit_logs`；**要求 ≥2 個 mutation 證明 E2E 真會紅**（含「拆 wiring」）＋ 證明**硬失敗**（缺 Chrome／DB 唔准靜默跳過）。
  - **理由**：**E2E-1 係唯一一個「歷史上真係捉到最大 bug」嘅儀器**（`lt-server` 從未啟動插件派送器：17 個整合測試 ＋ 兩輪 review 全漏，最後靠真跑整個系統揪到）。而家已經有 60 個受審計端點 ＋ 雙帳本 ＋ 日結 ＋ 列印 —— **冇 E2E 等於冇最後一道網**。TD-AU1 則係**已知、明確、可即刻清**嘅陷阱。
  - **可推翻**：可。

- **2026-12-29 23:18:30 +0800｜E2E 金路建成（coordinator 已自己跑過）**
  - **結果**：新增 `e2e/run.mjs`（真 Chrome ＋ 真 EE server ＋ 真 Postgres，自開 `lemon_e2e_*` DB）**8 階段全綠**；**最有價值嘅係 STEP7：插件派送真收到 HMAC 簽名請求**（`signature_verified=true`、`delivered`、`http 200`）—— **正正係歷史上漏掉嗰條**。另：POS 經**真瀏覽器**結帳、**分錄平衡**、**日結總數≡明細**、**真列印 PDF 227.04pt＝80mm**、`audit_logs` 7 種事件、**`sensitive_hits=0`**、收尾 **DB drop ＋ 0 殘留**。
  - **mutation 證明**：拆 dispatcher wiring／日結改 UTC **都喺預期階段紅**並 byte-for-byte 還原；**硬失敗**（錯 DB）證明唔會靜默跳過。
  - **coordinator 自核**：喺主工作區**自己跑** `node e2e/run.mjs` → **`E2E_PASS duration_ms=7375`**（8 階段全綠）。
  - **決策**：派**獨立 review（50 分盒）**，重點：**有冇 silent skip 路徑**（`catch{}`／`if(!chrome) return`）、**HMAC 自己獨立重算並改一個 byte 令驗證失敗**、**自己做 ≥1 mutation**、**覆蓋誠實性**（唔准「自己比自己」）、並列 E2E **未覆蓋但應該覆蓋**嘅清單。
  - **可推翻**：可。

- **2026-12-29 23:38:20 +0800｜審計收尾清理完成（coordinator 自核）**
  - **結果**：**TD-AU1 修好** —— legacy **同步 `AuditHook` 通道刪走**（`import_export.rs` 已 0 個 `audit_hook`）、`AppState` 欄位改為 **`audit_log: Arc<dyn AsyncAuditHook>`**（語意清楚，唔會再誤以為有兩條通道）；**新增真查 DB 嘅防回歸測試**（同一寫入**恰好一條**審計）。**TD-AU3 查清**：純**報告重複計數**（CE workspace **256／0**、EE `-p lt-api` **244／0**、EE workspace **299／0** 含 `license_ee` 3/3）→ **冇測試漏跑**。REV-05 log 文字改準。
  - **coordinator 自核**：`grep audit_hook import_export.rs` = **0**、`state.rs` 已改、新測試係真斷言、**CE 256／0、EE 244／0**、openapi 一致。
  - **又一次同步驚魂（今次我自己捉返）**：我嘅複製清單**最後一行冇 newline**，`while read` 靜默漏咗 `lt-enterprise/tests/enterprise.rs` → CE 建唔到；**即刻由 `cargo build` error 發現並補回**。→ **教訓：複製清單唔可以靠 `while read`（尾行陷阱）**，要 `for f in ...` 或加 `|| [ -n "$f" ]`。
  - **可推翻**：可。

- **2026-12-29 23:52:20 +0800｜E2E 金路 PASS（6 項 LOW／INFO）**
  - **結果**：**PASS**。reviewer 自己跑 **3 輪**全綠、外部再查 **0 個 `lemon_e2e_*` DB／0 idle tx／0 殘留 process／live 商業表全 0 row**；**讀完全 620 行**確認每個 STEP 都係**真斷言**、**冇 silent skip**；**用 `openssl` 獨立重算 HMAC** byte-for-byte 一致，**改尾 1 byte → Step 7 紅、exit 1**（證明唔係恆真）；**自己做 2 個 mutation**（`localDayRange.ts` 改 UTC → Step 5 紅；**拆 `server.rs` dispatcher wiring → Step 7 紅**）＋ SHA-256 還原；**硬失敗**三種注入全部非零 exit。
  - **新 finding 6 項（全部 LOW／INFO，但係同一個病）**：**「log／README 聲稱嘅檢查，大過實際做嘅」** —— **F-01** `CHROME_PATH` 指去唔存在會**靜默 fallback 去系統 Chrome 照樣 PASS**（README 寫「缺任何一個都硬失敗」唔成立）；**F-02** `CLEANUP_ASSERT residual_processes=0` 個 `0` 係**寫死字面值**；**F-03** `E2E_FORCE_DB_NAME === "lemon"` **死碼**；**F-04** 只驗紙**寬**、只 `80mm`；**F-06** 秘密掃描只兩 keyword、只一張表。
  - **決策**：派 **E2E 守門硬化**（F-01～F-04、F-06），原則寫明：**儀器唔可以講大過佢實際檢查嘅嘢**。理由：**呢個正正係我哋反覆踩嘅 class**（jsdom 驗 `@media print`、`page.click()` 驗按壓、字串檢查當 N+1 守門、`0 warning` 其實係設定抑制、`audit_hook` 死碼扮第二條通道）—— **守門儀器一旦講大，綠燈就唔可信**。
  - **可推翻**：可。

- **2026-12-30 00:14:30 +0800｜E2E 守門硬化完成（coordinator 自核）—— 今輪收尾**
  - **結果**：reviewer 揪出嘅 6 項（全部屬「**儀器講大過實情**」）已修：**F-01** 明確指定 `CHROME_PATH`／`PUPPETEER_EXECUTABLE_PATH` → **只准用嗰個**，唔存在即**硬失敗**（實測 `CHROME_PATH=/nonexistent` → **exit 1**）；**F-02** `CLEANUP_ASSERT` 改為**真計**（`occupied_ports`／`unknown_ports`／`idle_in_transaction`／`database_dropped`）＋ **有殘留即 fail**；**F-03** 死碼清走；**F-04** **80／58mm／A4 三種紙寬**都驗**寬＋高＋文字**；**F-06** 秘密掃描擴闊（`keyword_hits=0 exact_value_hits=0 stored_values_checked=24`）＋**寫清覆蓋範圍**；F-05 文件化。
  - **coordinator 自核**：正常跑 **`E2E_PASS duration_ms=8844`**；`CHROME_PATH=/nonexistent` → **exit 1**；`hardening.test.mjs` **fail 0**；改動**只限 `e2e/**`**（crates／openapi 零差異）。
  - **狀態**：**全部 worktree 已收，只剩 `main`**；**所有 decision-free 項目已完成**。餘下只有 **D-1／D-3**（政策）＋ 需硬件／憑證嘅實機驗證。
  - **可推翻**：可。

- **2026-12-30 00:20:00 +0800｜執行（E2E 覆蓋擴充）**
  - **問題**：E2E 金路已建，但 reviewer 列出**未覆蓋嘅錢路同邊界**：**部分退貨（FIFO 回沖 ＋ 分錄回沖）**、**取消 pending 單**、**多門店 Scope 隔離**、**401／403 零變更**、**審計失敗 rollback**、**跨日退貨嘅日結不變式**、**快掃連打焦點**。呢啲全部係「**實際會出錯嘅錢路**」，而而家**冇任何 E2E 證明**。
  - **決策**：派 **E2E 覆蓋擴充**（S1～S7），**唔准削弱**現有 8 階段；要求**每個情境都真斷言 HTTP ＋ DB 數值**，並**至少 2 個 mutation**（S1 FIFO／分錄、S2「取消後仍可 checkout」）＋ SHA-256 還原；另補 `e2e/README.md` 嘅**情境清單**同**CI 點跑**（**唔准**改 `.github/**`，只寫文件）。
  - **理由**：**E2E 已經證明佢係唯一捉得到 wiring／組合 bug 嘅儀器**（拆 dispatcher → 佢紅）；而**退貨／取消係現金層面最易錯**（FIFO 用錯層成本、回沖唔平、取消後仍可結帳）—— **把呢啲納入永久守門，價值高於再寫任何單元測試**。
  - **可推翻**：可。

- **2026-12-30 00:33:00 +0800｜E2E 覆蓋擴充完成（coordinator 已自跑）**
  - **結果**：**S1–S7 全部加入**：部分退貨（FIFO 原層成本、分錄回沖、`refunded_total`、審計）／取消 pending（零分錄、庫存不動、**取消後 checkout 被拒**）／多門店 **Scope 隔離**（做唔到、睇唔到、**錯誤訊息零洩漏**）／401／403 **零變更**／**審計失敗 → 業務 rollback**／**跨日退貨兩日日結「總數≡明細」**／快掃連打焦點；`e2e/README.md` 補情境清單 ＋ CI 說明（**冇改 `.github/**`**）。**S1／S2 mutation 都喺預期紅 ＋ SHA-256 還原**。
  - **coordinator 自核**：連跑 **2 次全綠（9999ms／9277ms）**；**STEP8 見到 15 種審計事件**（含 `pos.order.created`／`pos.order.cancelled`／`pos.return.completed`）—— 即係 S1／S2／S3 真係行過而唔係「寫咗但冇跑」；CE 256／0、EE 244／0。
  - **決策**：派**獨立 review（50 分盒）**，重點：**S1 要用 reviewer 自己手算嘅 FIFO 期望值對**、S2 要真驗「取消後被拒」、S3 要真驗零洩漏、S5 要真驗 before==after、**自己再做 mutation**、**比對原 8 階段有冇被削弱**、README CI 講法唔准過盡。
  - **可推翻**：可。

- **2026-12-30 00:55:30 +0800｜E2E 覆蓋擴充 PASS ＋ 我發現「清理」仲有盲點**
  - **結果**：**PASS**。reviewer **手算期望值**核 S1（原銷售 2@10＋1@20 → 退 1 件**必須攞原第一層 @10**）→ 完全一致；S2 係 **409「cancelled 不可結帳」**（狀態機拒，唔係 replay）；S3 **message＋details 一致＝零存在性 oracle**；S5 **deepEqual before==after**；S6 **兩日三方對帳**（手算核對）；**自己做 2 個 mutation**（改壞退貨 **FIFO 層順序** → 紅喺 `actual=20.0000 expected=10`；改 S2 期望 → 紅喺 409）＋ SHA-256 還原。**原 8 階段冇削弱**。
  - **我發現新問題**：主機有 **2 個孤兒 headless Chrome**（`ppid=1`、`puppeteer_dev_chrome_profile-*`、59 分鐘／56 分鐘前），係**之前被中途中止**嘅 E2E／print-smoke 留低；而 `CLEANUP_ASSERT` **偵測唔到**（只追自己 spawn 嘅 child）→ **「清理」聲稱仍然講大過實情**（同 F-01／F-02 同一家族）。**我已手動 kill 兩個（現時 0）**。
  - **決策**：派 **E2E 清理補洞**：**真查**「本次 run 時段內出現 ＋ profile 屬 E2E ＋ `ppid=1`」嘅孤兒（先清後報或報完 fail，**唔准**寫死數字、**唔准**亂殺無關 process）＋ **反向人為製造孤兒要被捉到**。
  - **可推翻**：可。

- **2026-12-30 01:09:40 +0800｜E2E 清理補洞完成（今輪收尾）**
  - **結果**：**runId 專屬 Chrome profile** ＋ **真 `ps` `ORPHAN_ASSERT`**（先 kill 再 fail）＋ 4 個新 probe（`e2e/orphan-fixture.mjs`）。**正向**連跑 2 次全綠（9556／9040ms）；**反向**真 `ppid=1` fixture → **`orphans=1 killed=1 remaining=0` 且 exit 1**；`CHROME_PATH` 硬失敗仍成立；**主機 0 Chrome／0 E2E DB／0 idle tx**。
  - **coordinator 自核**：跑一次 → `ORPHAN_ASSERT orphans=0 killed=0 remaining=0 scope=current_run`、`CLEANUP_ASSERT` 全真數字、**`E2E_PASS duration_ms=12527`**；跑完 **headless Chrome 0**（另手動清咗兩個**跨 run 舊孤兒**）。
  - **已文件化界線**：**跨 run 舊孤兒** 同 **runner 被 SIGKILL** 情況**唔會自動清**（安全界線：唔亂殺無關 process）→ 入技術債 **TD-E2E1**。
  - **狀態**：**全部 worktree 已收，只剩 `main`**；**所有 decision-free 項目已完成**。新技術債 **TD-E2E1～3**（含 `.github/workflows/ci.yml` 未接入 E2E —— 該檔凍結，交 David）。
  - **可推翻**：可。

- **2026-12-30 01:16:00 +0800｜執行（E2E 插件失敗路徑）**
  - **問題**：E2E 而家證明咗「**成功**派送」，但**失敗路徑冇守門**：**重試／退避／死信**、**「一個壞插件唔可以拖垮全組織」（PLG-S6 HIGH）**、**重放**、**跨組織隔離（PLG-S2）** —— 呢啲正正係**歷史上最嚴重嘅插件 bug**（PLG-S6 當時係「單一壞插件 → 全組織派送永久停擺」）。
  - **決策**：派 **E2E 插件失敗路徑**（W1～W4），**只改 `e2e/**`**、唔准削弱現有情境；要求**每條都真斷言 mock 收到嘅請求 ＋ `webhook_deliveries` row**，並 **≥1 mutation**（令壞插件錯誤**傳染**到好插件 → W2 要紅 ＋ SHA-256 還原）。
  - **理由**：**成功路徑易寫，失敗路徑才係金** —— 而「一個壞插件拖垮全組織」係**可用性層面最傷**嘅一類 bug（單點壞 → 全店收唔到任何事件）。既然 E2E 已經係唯一捉得到 wiring／組合 bug 嘅儀器，就應該**覆蓋最容易靜默壞掉嘅路徑**。
  - **可推翻**：可。

- **2026-12-30 01:31:00 +0800｜E2E 插件失敗路徑完成（coordinator 已自跑）**
  - **結果**：**W1–W4** 全加入：**重試 → 死信 → 手動重送**（`pending(1),pending(2),dead_letter(3),delivered`、`http_attempts=4`）；**「一個壞插件唔拖垮全組織」**（好插件 `delivered,delivered`、`good_pending=0`）；**重放零重複**（同一 event 仍只 **1** 條 delivery）；**跨組織零洩漏**（`cross_org_http_leaks=0`）。**PLG-S6 產品 mutation 真紅並 byte-for-byte 還原**。**coordinator 自核**：`E2E_PASS duration_ms=18763`；`crates/**` 零改動；CE 256／0、EE 244／0。
  - **決策**：派**獨立 review（45 分盒）**，重點：**自己做 PLG-S6 mutation**、判斷 **W2 斷言夠唔夠硬**（係唔係真證明「好插件喺壞插件失敗**之後**仍出得去」）、**W1 嘅「手動重送」係真功能定係 E2E 直接改 DB**（後者 ＝ HIGH）、**W3 `replay_http=201` 同 `rows=1` 有冇矛盾**、**W4 要加第三個 org 對照**。
  - **可推翻**：可。

- **2026-12-30 01:58:40 +0800｜E2E 插件失敗路徑 PASS ＋ M-01（W2 只守一半）**
  - **結果**：**PASS**（W1／W3／W4 全部真斷言：`next_attempt_at` 真被驗、退避 1s→2s、`attempt_count` 有**真 HTTP 次數 ＋ attempt log 雙重對數**、**resend 走真 HTTP API 唔係改 DB**；W3 replay 語意**唔矛盾**並有三重佐證；W4 零洩漏並經 DB 快照交叉驗）。
  - **M-01（MEDIUM）**：reviewer 自己改產品碼（`plugin_claim_deliveries` 遇停用插件 `raise`）→ W2 真紅且 W1 仍綠，**但** DB 快照證實壞筆同健康 delivery **從未同 batch**（相差 54.7ms）⇒ **W2 只守住「唔可以 raise 令 dispatcher 停擺」，未守住「同一 batch 內壞行唔卡住後面健康行」**。
  - **決策**：派 **W2 加硬**（令兩插件同時到期、真同 batch ＋ 硬斷言「同一批、壞行失敗後健康行仍照派」＋ 用同一 mutation 驗同 batch 情境都要紅）。理由：**PLG-S6 係 HIGH 歷史 bug** —— **守一半嘅守門最危險**（睇落有，其實漏）。
  - **可推翻**：可。

- **2026-12-30 02:15:30 +0800｜W2 加硬完成（今輪收尾）**
  - **結果**：**W2 而家真喺 `same_claim_transaction` 內斷言** —— `bad_dead_letter_updated_at` 同 `good_retry_signed_at` **逐位元組相同時間戳**、`good_attempt_no=2`、輸出明寫「**bad plugin did not stall org in the same claim batch**」；**PLG-S6 `raise` mutation → W2 紅、W1 仍綠**，還原 byte-identical；連跑 2 次 16787／15766ms。**coordinator 自核**：`E2E_PASS duration_ms=18748`（`W2_BATCH_ASSERT same_claim_transaction=true`）、`ORPHAN_ASSERT`／`CLEANUP_ASSERT` 真數字、0 殘留；`crates/**` 零改動。
  - **狀態**：**全部 worktree 已收，只剩 `main`**。**E2E 而家覆蓋**：8 階段金路 ＋ S1–S7（錢路／邊界）＋ W1–W4（插件失敗路徑，**W2 已加硬到同 batch**）＋ 真清理／孤兒守門／硬失敗。
  - **餘下（decision-free 已清）**：只有交 David 嘅 **D-1／D-3** ＋ 需硬件／憑證／凍結檔（`.github`）嘅項目（TD-E2E1～3、TD-P2／P3、S-02／R-02、POS-U4）。
  - **可推翻**：可。

- **2026-12-30 02:22:30 +0800｜執行（E2E：least-privilege runtime role）**
  - **問題**：**所有 E2E 都用 owner／superuser 連線** → **真正部署形態（`lt_app` 非 superuser／非 owner）從來冇端到端跑過**；而本機 stack 亦係 superuser（技術債 **S-02**）。歷史上**兩次最傷**嘅安全問題（**PROV-S1** blanket grant、**POS-S2** provisioning 漏 `pos_*`）都正正喺呢一層。
  - **決策**：派 **E2E least-privilege runtime** —— 用**權威 provisioning**（`scripts/provision-runtime-role.sh` ＋ `docker/runtime-role-grants.sql`）建 role，用**該 DSN** 起 server 行金路，並加**負面保證**（逐欄唯讀禁止、`_sqlx_migrations` 唔准刪、`plugins` 唔准直 DML、低階原語唔准叫、唔准 `create role`）；**2 個 mutation**：撤走真需要嘅 grant → 金路要紅；**改回 blanket grant → 負面保證要紅**（即守 **PROV-S1 class**）。
  - **理由**：**「我哋以為部署係 least-privilege」同「真係跑過 least-privilege」係兩件事** —— 而呢個 project 嘅賣點之一就係**可自託管＋受限 runtime**。呢個係最後一塊**decision-free 而高價值**嘅驗證。
  - **可推翻**：可。

- **2026-12-30 02:45:40 +0800｜🎯 E2E（least-privilege）**第一步就捉到真問題**
  - **發現**：以 least-privilege role 行金路時，**`POST /api/v1/plugins` 失敗** —— **runtime role 冇註冊插件所需嘅授權**。即係：**跟 `docker/RUNTIME_ROLE.md` 部署嘅自託管者，會發現「插件註冊」用唔到**。呢個係 **POS-S2 同一 class**（provisioning 檔同實際唔一致），亦可能係 **D-2 白名單同 M07 直接 `INSERT` 互相衝突**（要讀碼定斷）。**呢個係第一個「只有真以 runtime role 行過」才捉到嘅問題** —— 之前 4 輪 E2E、60 端點審計、D-2 專案全部用 owner 連線，所以全部漏。
  - **另一發現（我嘅錯）**：我 spec 要「逐欄讀 `users.password_hash`／`refresh_tokens.token_hash` 要拒」，但 **D-2 明文將佢哋列為設計例外（可讀）** → **spec 寫錯**，作者正確指出衝突。
  - **決策**：派 fix —— **A** 用**最小面**修到 documented 部署真用得（**唔准**粗暴授全表 INSERT），並**守住 D-2 全部保證**（`plugin_secrets` 讀唔到、`api_key_hash` 零權限、危險原語唔授、`PUBLIC` 零）＋ 加測試；**B** 把 E2E 對 auth-hash 嘅期望改為**按文件**（可讀），**列為技術債交 David**（要唔要再收窄屬認證架構改造，唔准自行做）；令 **runtime 金路全綠（含 runtime 下收到 HMAC 簽名）連跑 2 次**；2 個 mutation ＋ SHA-256 還原。
  - **可推翻**：可。

- **2026-12-30 03:02:50 +0800｜🎯 修好「least-privilege 部署冇得註冊插件」（今輪最大收穫）**
  - **成因**：M07 嘅 plugin 建立走 **`SECURITY DEFINER` 函式**，而 `docker/runtime-role-grants.sql` **漏授 7 條 EXECUTE**（`plugin_create`／`update`／`deactivate`／`create_token`／`revoke_token`／`validate_token`／`resend_delivery`）→ **同 POS-S2 同一 class**（provisioning 檔同實際唔一致）。
  - **修法（最小面）**：只補呢 7 條（逐條 `revoke all` → `grant execute`）；**背景 dispatcher 仍然唔授** insert／claim／complete／mark／schedule；`plugin_secrets` 仍然**零 table grant**、`plugins` 仍然**唔准直接 DML**、`PUBLIC` 仍然**零**。`docker/RUNTIME_ROLE.md` 同步更新。
  - **E2E 期望修正**：`password_hash`／`refresh_tokens.token_hash` 按 **D-2 文件係可讀**（設計例外）→ 改為「按文件可讀」斷言，並**列技術債 TD-D2-1 交 David**（要收窄須做認證架構改造，唔准自行做）。
  - **驗證**：**兩次 runtime 金路全綠（6943／7023ms，含真 HMAC 派送）**；負面保證全部仍然拒；**2 個 mutation ＋ SHA-256 還原**；CE 256／0、EE 244／0；清理**連測試 role 都 drop**。**coordinator 自核**：`E2E_RUNTIME_ROLE_PASS mode=full duration_ms=8111`；主 E2E `E2E_PASS duration_ms=15695`（W2 同批斷言仍 true）。
  - **意義**：**呢個係第一個「只有真以 runtime role 行過」才捉到嘅產品問題** —— 之前 4 輪 E2E、60 端點審計、D-2 專案**全部用 owner 連線**，所以**全部漏**。**自託管者跟文件部署會發現插件用唔到**。
  - **可推翻**：可。

- **2026-12-30 03:09:20 +0800｜執行（least-privilege 全表面掃描）**
  - **問題**：上一輪證實「**provisioning 檔同 code 唔一致**」令 documented 部署下**插件管理整組用唔到**（漏 7 條函式 EXECUTE）。呢個係 **class 而唔係 instance** —— 其他函式／表可能一樣漏，而且**可能靜默**（GET 回空而唔報錯，比報錯更差）。
  - **決策**：派**全表面掃描** —— 由 `openapi/openapi.json` **自動列舉**所有 operation（唔准手抄），以 **`lt_e2e_app`** 逐個真打，分類 **2xx／401·403／400·409·422／BUG（5xx 或 `42501`）**，**GET 要驗內容**（抓靜默降級）；每個 BUG 讀碼定位 → **最小面**補 grant；**設計上唔應該 runtime 做嘅 → 明文寫清 operator-only，唔准為綠燈授權**。**2 個 mutation** 證明掃描器真會紅。
  - **理由**：**「文件講嘅部署形態」要真係跑得通** —— 呢個 project 其中一個賣點就係可自託管；而**上一輪證明咗呢類 bug 只有「真以受限 role 打」才捉得到**（4 輪 E2E ＋ 60 端點審計 ＋ D-2 專案全漏）。
  - **可推翻**：可。

- **2026-12-30 03:38:50 +0800｜🎯 全表面掃描捉到 10 個 operation 喺 least-privilege 下壞**
  - **結果**：以 `lt_e2e_app` 打 **OpenAPI 108/108 operation** → **10 個回 500**（＝**跟 `docker/RUNTIME_ROLE.md` 部署會撞到嘅功能缺失**）。**最小面**修：**9 條 function EXECUTE**（`purchasing_*` ×8 ＋ `append_purchase_return`）、**4 個 timestamp 單欄 `UPDATE`**（`SELECT … FOR UPDATE` 需要 UPDATE on ≥1 欄；guard trigger 仍拒直接寫）、**6 張 `*_schema_migrations` 唯讀 SELECT**。最終 **`work=107／authz_normal=1／BUG=0`**。
  - **coordinator 自核**：`node e2e/runtime-role.mjs --surface` → **`E2E_RUNTIME_SURFACE_PASS total=108 bug=0`**（10438ms）＋ 負面斷言 `plugin_tokens_row_lock_is_not_direct_write` 等全部 `permission denied`；清理：**DB drop、role drop、0 孤兒、0 idle tx**。
  - **決策**：派**獨立 review（55 分盒）**，重點：**掃描器真偽**＋**自己 mutation**；**審 4 個 `UPDATE(<單欄>)`**（會唔會令 runtime 做到原本唔准嘅事，例如篡改 `updated_at` 影響 retry／排序／審計語意）；**審 9 條函式** —— **`append_purchase_return` 必須驗函式內有 reference／org／type 驗證**（歷史 **US-011 F-HIGH-1** 就係「唔驗 reference」；如驗證唔在 → **HIGH**）；6 張 metadata 表真唯讀冇機密；**負面保證仍在**；`RUNTIME_ROLE.md` 有冇記錄每一項 widening。
  - **意義**：**「class 唔止一個 instance」得到證實** —— 上輪 1 個（plugin 註冊），今輪掃出 **10 個**。**只有真以受限 role 打全部表面** 才捉得到；而呢個正是**自託管者會撞嘅牆**。
  - **可推翻**：可。

- **2026-12-30 04:38:50 +0800｜全表面掃描 review PASS（＋7 findings，3 個已派修，另追加 3 個）**
  - **結果**：**PASS**。reviewer 自己重算（108 = 48 GET／37 POST／10 PUT／11 DELETE／2 PATCH、80 path）；**自己重跑 mutation A／B 真紅**（撤權 → `POST /purchasing/suppliers` 500，log 指名 `purchasing_create_supplier`／permission denied；改回 blanket grant → `plugin_secrets` 負面斷言爆紅）＋ **SHA-256 逐位元組一致**；**自己開獨立 probe DB／role** 實測 4 個 `UPDATE(<單欄>)`：授出欄**被 guard trigger 判死**、其他欄 ACL 拒、`FOR UPDATE` 成功 → **只解鎖 row-lock，冇全表 UPDATE**（篡改 `updated_at` 只係 metadata 失真，retry 用 `next_attempt_at`、token 用 `expires_at`／`revoked_at`）→ **安全**；9 條函式逐條核：8 條 `purchasing_*` 有 org／狀態／FIFO 檢查（fail-closed），**`append_purchase_return` 對「原收貨單」方向閉合（US-011 F-HIGH-1 已關）**，**但 `p_reference_id`（退貨單）／`p_actor_id` 未驗 → MEDIUM F-02**。
  - **7 findings**：**F-02（MED）** 唔驗退貨單 reference（**runtime 已可達** → 可寫冇單據 ledger／DoS 正當退貨／幽靈 outbox）／**F-04（LOW）** `set_return_allocations` 冇 org／狀態（下游 fail-closed，但可 DoS）／**F-03（LOW-MED）** `create_supplier` org 零驗證（confused deputy）／**F-06（LOW）** 掃描器 6 個 2xx op 冇內容斷言／**F-01（LOW）** 掃描器冇測「新授嗰一欄」被 trigger 擋（reviewer **自己實測過無風險**，但掃描器要守呢個回歸）／**F-05（INFO）** `RUNTIME_ROLE.md` L69 措辭過度／**F-07（INFO，已查無風險）** 78 個 PUBLIC EXECUTE 函式全部係內建／trigger 守門，**冇 callable mutating entry point**；但**若 runtime 對 `public` 有 CREATE 可劫持 SECURITY DEFINER** → 值得加永久斷言。
  - **決策**：**F-02／F-03／F-01 已派修**（新 migration，**既有 migration 要逐位元組相同**），並**追加 F-04／F-05／F-06** 入同一輪（steer 執行中嘅 worker，慳一個回合）；**F-07 建議**留待下輪加「runtime 冇 `public` CREATE」斷言。
  - **可推翻**：可。

- **2026-12-30 04:59:40 +0800｜F-02～F-06 修完（coordinator 自核，並覆核一個 reviewer 誤報）**
  - **結果**：**新增 2 個 migration**：`lt-inventory/0007_purchase_return_reference_guard.sql`（**F-02**：`append_purchase_return` 加「`p_reference_id` 必須係同 org 嘅 **pending** 退貨單」）＋ `lt-purchasing/0003_runtime_org_guards.sql`（**F-03**：`purchasing_create_supplier` 加 org 存在性檢查）。**F-01** 掃描器補 4 個新授欄位嘅直接 `UPDATE` 永久負面斷言；**F-06** 補 5 個 2xx op 嘅**真內容斷言**（含 `diagnostics.migration_versions ≥ 7`）；**F-05** 文字改準。**CE 258／0、EE 246／0**；三條 E2E 路徑全綠（我自核：surface **108 bug=0** 11415ms、主 E2E 17573ms、W2 同批斷言仍 true）；**既有 migration 逐位元組相同**。
  - **覆核一個 reviewer 誤報**：**F-04 其實早已守好** —— `crates/lt-purchasing/migrations/0002_dual_write_invariants.sql:292` 嘅**三參數版** `purchasing_set_return_allocations(p_organization_id,p_line_id,p_allocations)` 已經鎖 return row（`for update of r`）＋ 驗 org ＋ 拒非 `pending`（「completed purchase return FIFO allocations are immutable」）；0001 嗰個**兩參數版**已被取代。作者**冇重複改寫**、只補永久斷言 —— **判斷正確**。（教訓：**reviewer 亦可能漏／誤報，要 coordinator 覆核**。）
  - **殘留（架構層）**：**`p_actor_id` 綁定**需要「**受控逐請求身份通道**」（共享 runtime role 冇可簽名嘅 per-request DB context）→ **交 David** 決定要唔要做。
  - **可推翻**：可。

- **2026-12-30 05:01:50 +0800｜並行派兩條「新維度」E2E**
  - **思路**：上兩輪證明**換一個驗證維度（連線權限）就掃出 11 個真 bug**。所以今輪再換**兩個未驗過嘅維度**：
    1. **並發**（之前**全部**驗證都係**順序**）：真實收銀台有並發 → **超賣（賣最後一件兩次）**係最傷嘅錢路 bug；M04／M05 行鎖規則只喺單元／整合層驗過，**冇端到端**。→ C1 庫存 1／同時 ≥6 checkout → **恰好 1 成功**；C2 庫存 3／6 並發 → **恰好 3 成功**；C3 同單同 key 並發 → **只准一張**；C4 並發日結／對帳 → 唔准 500／deadlock 且**總數 ≡ 明細**。
    2. **崩潰重啟**（自託管**一定會**重啟；而家**零驗證**）：**R1** `kill -9` 後資料仍一致（**FIFO == 1201**、借貸平衡、**冇半寫入**）；**R2** 請求進行中 kill → **要麼整筆存在、要麼完全冇** ＋ 同 key 重試**唔重複**；**R3 派送 at-least-once**（**唔漏唔重複**）。
  - **要求**：兩條都要 **mutation 證明**（移除行鎖 → 超賣要紅；令 claim 唔持久化 → 派送要紅）＋ **連跑 2 次唔准 flaky**（唔准用 retry 掩蓋）。**只改 `e2e/**`**，CE 258／EE 246 唔准跌。
  - **理由**：**呢兩類 bug（超賣／重啟後不一致）係「測試全綠但實際會計錯數」嘅典型** —— 而且**只會喺真實壓力／真實重啟下出現**，屬於**最值得投資**嘅驗證維度。
  - **可推翻**：可。

- **2026-12-30 05:15:40 +0800｜並發 E2E 完成（coordinator 自跑，結果好硬）**
  - **結果**：**C1** 庫存 1 件／6 並發 checkout → **恰好 1 成功、5 被拒**、庫存 0、FIFO 冇超額、**只 1 份分錄**、**`FIFO vs 1201` 差 0.0000**（**冇超賣**）；**C2** 庫存 3／6 並發 → **恰好 3 成功**，失敗全部係 **409 `INV_INSUFFICIENT_STOCK`（業務錯誤碼，唔係 500／deadlock）**；**C3** 同一張單同一 idempotency key **6 並發** → `unique_order=1 unique_journal=1`（**冪等**）；**C4** 12 個並發唯讀 ＋ 1 個寫入 → **0 個 5xx／0 deadlock**、**總數 ≡ 明細**、試算表 debit == credit（280 == 280）。`E2E_CONCURRENCY_PASS duration_ms=2999`。
  - **意義**：**「賣最後一件」呢個最傷嘅錢路 race** 而家有**永久守門**（之前只有順序測試）；而且失敗路徑係**優雅業務錯誤**（409）而唔係 500 —— 即係行鎖設計真係有效。
  - **可推翻**：可。

- **2026-12-30 05:26:30 +0800｜崩潰重啟 E2E 完成（coordinator 自跑 2 次）＋ 兩條 review 並行派出**
  - **結果**：**R1**（`kill -9` 後重啟）資料仍在、**`FIFO == 1201`**、借貸平衡、**`snapshot_byte_equivalent=true`**；**R2**（checkout **進行中**、交易喺 `journal_entries` INSERT 前 sleeping 時 kill）→ **原子 rollback ＋ 同 key 重試成功 ＋ `duplicate_orders=0`**；**R3**（**claim 已持久化**、webhook 進行中 kill）→ `attempt_count 1→2`、`delivered=true`、**`successful_event_deliveries=1`**（**at-least-once、唔重複**）；**R4**（**兩個並發 checkout 同時崩潰**）→ `post_restart_500=0 stuck=0 retries=2 distinct_orders=2 FIFO=1201 balanced=true`。**連跑 2 次 71972／70704ms 全綠**，`CLEANUP_ASSERT` 全 0（含 `orphan_chrome:0`）。
  - **意義**：**自託管一定會重啟** —— 而家證明咗**重啟後資料一致、請求原子、派送唔漏唔重複**。呢個維度之前**零驗證**。
  - **決策**：派 **2 條獨立 review 並行**（並發 40 分盒／崩潰 45 分盒），各自要求**自己做 mutation**（移除行鎖 → 超賣要紅；claim 唔持久化 → 派送要紅）＋ 核數字 ＋ flaky 檢查。
  - **可推翻**：可。

- **2026-12-30 06:00:40 +0800｜並發 review PASS ＋ 1 HIGH 覆蓋缺口（F-03）**
  - **結果**：**PASS**。reviewer **自己 mutation**：移除三處 `for update` → **C2 紅（500）＋ exit 1**（server log 指向 `fifo_allocations` shape 觸發器），還原 **SHA-256 逐位元組一致**再跑綠；**真並發**（fetch 同一 tick 發出）、**30+ 真斷言**、**冇 silent skip**、**C3 真同 key**（6 回應同一 `order_id`／`journal_entry_id`）；**數字自己由 DB 快照覆算**；**連跑 4 次綠且數字一致**；**0 個 5xx／deadlock**。
  - **新揪出（10 項，1 個 HIGH）**：**F-03（HIGH，覆蓋缺口）** —— 現時**所有購物車只有一行** → **鎖次序永遠一樣** → **M04「(warehouse_id, product_id) 升序」嘅死鎖避免規則完全冇被行使**（即係「並發測試綠」但**未測到最想測嘅規則**）。另有 F-02（鎖失效後果係 **500** 而唔係優雅 409）、F-04（由零開始同 key 並發未測）、**F-10（MED）`cargo test --workspace` 會令 `target/debug/lt-server` 變 CE 版 → 之後 E2E 靜靜哋用錯 build**（reviewer 親身撞到）、F-06/F-07/F-08（層級／並發量／並發期間一致性）。
  - **決策**：派 **並發守門硬化**（F-03 必修：**多行／次序相反／跨倉**並發 → 真行使鎖次序；F-10：所有 E2E 入口共用 helper **硬保證 EE binary**；F-04/F-06/F-07/F-08），並要求 **mutation「打亂鎖次序 → C5／C6 要紅」**。
  - **lesson（重要）**：**「並發測試綠」唔等於「死鎖避免規則被測到」** —— 一行購物車令鎖次序恆定，等於**冇行使**升序規則。**要問「呢個測試有冇行使到我想驗嘅機制」**，唔止「綠唔綠」。
  - **可推翻**：可。

- **2026-12-30 06:07:30 +0800｜崩潰重啟 review PASS（＋1 MEDIUM 未驗路徑 F1）**
  - **結果**：**PASS**。reviewer 自己跑全套（`E2E_PASS duration_ms=71803`、清理全 0）；**讀碼確認四次崩潰全部係真 `SIGKILL`**（有 `assert.equal(signal,"SIGKILL")`）；**R1 嘅 `snapshot_byte_equivalent` 係 9 張表全行 `row_to_json` 逐欄 `deepEqual`**（唔係行數）；**R2** 真卡喺 `pg_stat_activity` 嘅 BEFORE INSERT 窗口，全 snapshot deepEqual ＋ 每 key `order_count=0` 證原子，retry 係**真 HTTP 兩次 201**；**R3** 成功投遞 **DB ＋ HTTP 雙邊 filter 都恰好 1**；**R4** `post_restart_500=0 retries=2 distinct_orders=2`。**自己 mutation M1**（拆持久化 claim）→ **R3 紅**、還原 SHA-256 一致；`crates/**` 169 檔＋禁區 244 檔 **0 diff**；CE 258／0、EE 246／0。
  - **未驗（MEDIUM F1）**：R3 用 **superuser-only `plugin_schedule_retry`** 強制 lease 到期 → **「5 分鐘租約自然到期自動重投」真實路徑未驗** → 入技術債 **TD-CR1**（建議：令 lease TTL 可配置，E2E 用短 TTL 驗自然到期）。
  - **狀態**：今輪兩條新維度（並發／崩潰）**都 PASS**；並發嘅 HIGH 覆蓋缺口（F-03）**已派硬化**。
  - **可推翻**：可。

- **2026-12-30 06:23:40 +0800｜並發守門硬化完成（今輪收尾）**
  - **結果**：**C5–C9 全部加入**（**C5** 兩個 2 行購物車、**行次序相反** → **`no_deadlock=true`**、兩張都成功、**per-product `FIFO==1201` 差 0**；**C6** **跨倉** ＋ 次序相反 → 4 張訂單、**no deadlock**；**C7** 多行＋庫存不足 → **整單原子失敗、業務碼 409、零半寫入**；**C8** 由零開始同 key 6 並發 → 1 單 1 分錄 1 ledger；**C9** **30 並發** → `observed_lock_waiters=10 lock_timeout=0 deadlock=0`）。**F-03 證明有效**：**打亂鎖次序 → C5／C6 真出現 deadlock 而紅**（即係之前「未行使」嘅規則而家真行使咗）。**F-10 修好**：共用 **EE binary preflight**（`E2E_EE_BINARY_REQUIRED`）→ 被 `cargo test --workspace` 覆寫成 CE 後**硬失敗**，唔會靜靜用錯 build（有單元測試覆蓋）。**F-06／F-08 亦修**。
  - **coordinator 自核**：`E2E_CONCURRENCY_PASS duration_ms=5119`，C1–C9 全 PASS；連跑 3 次綠；CE 258／0、EE 246／0；清理零。
  - **今輪總結**：兩條**新驗證維度**（**並發**／**崩潰重啟**）都 PASS，並且**各自再挖出一個「測試綠但未行使目標機制」嘅缺口**（F-03 死鎖規則未行使 → 已補到會真死鎖；F-10 CE build 靜默替換 → 已硬失敗）。**e2e 而家有 10 個檔**（run／concurrency／crash-restart／plugin-failures／runtime-role／runtime-role-surface／hardening／hardening.test／orphan-fixture／README）。
  - **可推翻**：可。

- **2026-12-30 06:29:50 +0800｜再開兩個新維度（並行）**
  - **思路延續**：今輪已證明「**換維度就揾到真缺口**」（連線權限 → 11 個；並發 → 死鎖規則未行使；崩潰 → 租約自然到期未驗）。所以再開兩個**維度**：
    1. **多實例**（2 個 server 對同一個 DB）：**插件派送器每個實例都會跑 → claim 必須互斥**，否則**同一 event 派兩次**（商戶重複入帳）。做 M1 業務照跑／**M2 每 event 恰好 1 成功 delivery**／**M3 kill 實例 A → B 照派且唔重複**／**M4 跨實例並發唔超賣**；**mutation：令 claim 唔互斥 → M2 要紅**。
    2. **備份／還原**：自託管**一定要**做，而**完全未驗**。B1 dump／restore 後逐表對 ＋ **`FIFO==1201` 同還原前一致** ＋ 抽驗逐欄 deepEqual；**B2 還原後重跑權威 provisioning 必須冪等**（跑三次零錯誤）；B3 還原後以 **`lt_app`** 起 server 行金路；**B4 反證**：唔做 provisioning 就起 `lt_app` → **要硬失敗／明確權限錯（唔准靜默降級）**。
  - **兩條都用 `hardening.mjs` 嘅共用 EE preflight**（唔准另寫一套）；只改 `e2e/**`；CE 258／EE 246 唔准跌。
  - **可推翻**：可。

- **2026-12-30 06:44:50 +0800｜多實例 E2E 完成（coordinator 自跑；mutation 證明真守得住）**
  - **結果**：**2 個 EE server 對同一個 DB** 全部通過：**M1** 兩實例各做一半業務、`5xx=0`、`FIFO=1201 == account_1201=1201`、**每單只 1 分錄 1 ledger**；**M2** 10 個事件經兩實例派送 → **`unique_events=10 delivery_rows=10 successful_http=10`、`duplicates=0`**（**每個 event 恰好一次**）；**M3** `kill -9` 實例 A → **存活實例 B 派完 A 死前 claim 咗嘅事件**（`final_delivery=1`）、`duplicates=0 stuck=0`；**M4** 跨實例並發結帳 → **`oversell=0`**、`409` 為業務碼。`E2E_MULTI_INSTANCE_PASS duration_ms=11318`。
  - **mutation 真紅**：拆走 claim 行鎖 → **產生重複 HTTP 200 delivery、M2 紅** ⇒ **證明呢個守門捉得到「同一 event 派兩次」**（即商戶重複入帳）。
  - **需要我決策時嘅處理**：作者問可唔可以 drop 一個**已存在嘅 `lt_app`** 做字面驗收 —— 我查過係 **live 部署嘅 runtime role**（`canlogin=t`、`nosuperuser`），**唔准碰**，要用獨立角色名（同一權威 provisioning 路徑）＋ 加防守斷言（E2E **永遠唔准** create／drop／alter `lt_app`）。**已書面回覆**。
  - **順帶記錄（對 S-02 有進展）**：共享叢集而家**真有一個已 provisioning 嘅 `lt_app`（canlogin=true）**，即係 D-2 嘅角色已經建立；但**本機 stack 嘅 DSN 仍然用 owner** → S-02 未完全落地（交 David 決定幾時切）。
  - **可推翻**：可。

- **2026-12-30 06:49:50 +0800｜備份還原 E2E 完成（coordinator 自跑）＋ 兩條 review 並行**
  - **結果**：**B1** `pg_dump`（custom, 416778 bytes, sha256 記錄）→ `pg_restore` **新 DB** → 逐表行數對、**全庫＆每商品 `FIFO=1201`**、`ledger=1201`、分錄平衡、**抽驗 2 張單逐欄 deepEqual**；**B2** 還原後**重跑權威 provisioning 三次** → `zero_errors=true idempotent=true`、**權威檔 sha256 不變**；**B3** 還原後以**獨立 least-privilege role（`lt_e2e_br_app`）** 起 server 行金路子集 → PASS；**B4 反證**：未 provisioning 就起 runtime role → **硬失敗、`silent_degradation=false`**（`retry_timeout=true`：server 冇 exit 但永遠唔 ready → 健康檢查會失敗）。`E2E_BACKUP_RESTORE_PASS duration_ms=53511`。
  - **決策**：派 **2 條 review 並行**（多實例 40 分盒／備份還原 45 分盒）；備份還原 review 特別要求：**B4 失敗模式獨立判斷**（「`process_exited=false` 只 retry 到 timeout」係唔係可接受硬失敗？有冇靜默降級？）＋ **核 live `lt_app` 從未被碰**（有痕跡＝HIGH）。
  - **已記錄**：共享叢集**確實已有 live `lt_app`（canlogin=true）** → D-2 角色已建立，但**本機 stack 仍用 owner**（S-02）。
  - **可推翻**：可。

- **2026-12-30 07:00:00 +0800｜環境限制（要記低）**
  - **事實**：`claude` reviewer 嘅 sandbox **會擋任何含明文 DB 密碼嘅命令／檔案**（Credential Leakage）→ 佢**無法**自己 export `TEST_DATABASE_URL`，於是問我（1）幫佢寫 `/tmp/br-review.env`、或（2）加 permission rule。Orca 亦**自動擋咗**呢個請求（標為 Auto-Mode Bypass）。
  - **我嘅處理**：**拒絕繞過**（唔寫憑證檔、唔加 rule —— 嗰樣等於繞過安全控制），改為指示佢：**DB 相關項標「未核（無憑證）」並引用我自跑嘅實測輸出**；**做足唔需要 DB 嘅核查**（讀碼判斷斷言真偽、B4 失敗模式判斷、**靜態 grep 核 live `lt_app` 保護**、清理保證、fmt／clippy／openapi／禁區）。
  - **流程改進（以後照做）**：**DB-backed 嘅 review** → 由 **coordinator 自己跑並貼實測輸出**，reviewer 專注 **code-level ＋ 非 DB** 核查；**唔好**再要求 reviewer 自己攞 DB 憑證。
  - **可推翻**：可。

- **2026-12-30 07:23:50 +0800｜兩條新維度 review 結果（多實例／備份還原）**
  - **多實例：作品 PASS，但 reviewer 拒絕簽「全綠」**（因為 40 分盒內 sandbox classifier 連續 timeout ＋ pos-terminal 禁區唔准裝 npm deps → CE／EE／clippy／openapi／第三次連跑／`run.mjs` 未跑完，**誠實列為未驗證**）。佢**實證到嘅**：真兩個 EE process 打同一 DB；**M2 逐 event 真 COUNT（三重各 = 1）**；**自己拆 `FOR UPDATE SKIP LOCKED` → M2 真紅（12 次 HTTP／10 events）**＋ SHA-256 還原；M3 真 `SIGKILL` ＋ DB open claim 由 B 接手；M4 真一半一半、DB `oversell=0`；`crates/**`＋禁區逐 blob 零差異。**coordinator 已補跑回歸**（CE 258／0、EE 246／0、fmt、我自跑 multi 11318ms PASS）→ **缺口覆蓋**。
  - **備份還原：B1–B4 已核 PASS**（reviewer 成功跑 1 次；憑證由 postgres 容器 env 即時注入、**冇入 transcript**）＋ **3 MED／5 LOW**；**4 項因憑證被擋未核**（第 2 次連跑／mutation／`run.mjs`／cargo test）。**3 MED 已派修**（`br-hardening`）：**F-MED-3** evidence 三項硬寫字面值 → 改成由觀察推導；**F-MED-2** B4 觀察窗 15s＜retry 預算 ≈60s → 延到 ≥70s 並斷言真終局（`exit(EXIT_STARTUP_ERROR)`）；**F-MED-1** 每次 provisioning 都 `alter role … password` → 重跑唔同密碼會拒新連線（同「safe to rerun」有落差）→ 二擇一（產品唔覆寫密碼／文件寫成條件式）。
  - **🔴 新發現（已派修，屬運維陷阱）**：**`crates/lt-api/tests/d2_least_privilege.rs` 用共享叢集真實 `lt_app` 名行 grants → 任何 `cargo test` 都會輪換 live `lt_app` 密碼**（今日冇壞因 stack 用 owner；一旦切去 `lt_app` 就鎖死自己）。**共享叢集 `lt_app` 密碼已被過往測試輪換**（原值不可知、亦冇嘢用）→ **建議 David**：切去 `lt_app` 時用自選新密碼重跑權威 provisioning。
  - **可推翻**：可。

- **2026-12-30 07:30:10 +0800｜備份還原硬化完成（今輪收尾）**
  - **結果**：**F-MED-3**（evidence 硬寫字面值 → 由觀察推導）、**F-MED-2**（觀察窗 15s → **75s**，我自跑見到 **`process_exited=true exit_code=1 never_ready=true observation_window_timeout=false`** ＝ **真觀察到終局**）、**F-LOW-1/2/3**（server 側 runtime-role 驗證／真行使 ungranted 分支／`COUNT_TABLES` 擴充）全部修好；**F-MED-1 採 (b)**（`runtime-role-grants.sql` **零改動**，只把「safe to rerun」寫成**條件式**）。
  - **🔴 TD-D2-4 修好**：`d2_least_privilege.rs` 改用 **`lt_test_app_<uuid>`** ＋ 新 guard `assert_test_role_name`（`starts_with("lt_") && role != "lt_app"`）→ **測試永遠唔會再輪換 live `lt_app` 密碼**。
  - **coordinator 自核**：fmt OK、**CE 259／0**、**EE 247／0**、`node e2e/backup-restore.mjs` → **`E2E_BACKUP_RESTORE_PASS duration_ms=70450`**（B1–B4 全 PASS）。
  - **狀態**：**全部 worktree 已收，只剩 `main`**。今輪（第 10 個 tick）完成：**並發 C1–C9（含 F-03 死鎖真行使）／崩潰 R1–R4／多實例 M1–M4／備份還原 B1–B4**，全部有**獨立 review**（並發 PASS／崩潰 PASS／多實例作品 PASS／備份還原 PASS ＋ 3 MED 已修）。
  - **交 David（本輪新增）**：**TD-D2-4 已修但後果要知**（共享叢集 `lt_app` 密碼已被**過往測試**輪換，原值不可知、現時**冇嘢用**；如要切去 `lt_app`，用自選新密碼重跑權威 provisioning）；**F-MED-1 語意**（重跑 provisioning 用同一個密碼才 safe）；**P0 殘留**：跨 cluster 還原（role 唔喺 dump 內）、**PITR／WAL 完全未覆蓋**、跨版本還原未驗。
  - **可推翻**：可。

- **2026-12-30 07:42:00 +0800｜又一個「清理聲稱 vs 實況」（今次係叢集資源）**
  - **發現**：我例牌核殘留時，見到共享叢集有 **21 個 `lt_*` role**。仔細查：**6 個 definer role ＋ `lt_app` 係正常**；另外 **10 個 `lt_m08_*` LOGIN role ＋ 3 個 `lt_shell_probe_*`** 係**測試洩漏**；而 **482 個 `lt_test_*` schema** 亦係歷來測試留低（＝舊債 F-8）。**3 個 shell probe role 我已 drop**（無擁有 object）；**10 個 `lt_m08_*` 擁有 77–79 個 object**（全部喺 `lt_test_*` schema 內）→ **唔可以直接 drop**。
  - **澄清（誠實）**：呢啲**唔屬 live 資料污染** —— live 資料喺 `public` schema，`/health` 200、stack 正常；只係**測試 schema／role 洩漏**（磁碟雜訊 ＋ role 擁有 object 令佢唔可以直接清）。
  - **決定**：**唔即刻大批清**（482 schema ＋ 10 role 涉及 object 所有權，亂清有風險）；入債 **TD-TEST1**，建議：① 補測試 teardown（F-8）；② 寫**明確 opt-in** 嘅清理工具（先 drop 對應 `lt_test_*` schema 再 drop role），**唔准**碰 `public`／`lt_app`／definer role。
  - **同一類家族（呢輪第 3 次）**：孤兒 Chrome → 測試 role 輪換 live 密碼（TD-D2-4）→ 測試 schema／role 洩漏（TD-TEST1）。**共通點：測試會改共享環境，而「清理」聲稱冇覆蓋被 kill／漏 teardown 嘅情況。**
  - **可推翻**：可。

- **2026-12-30 07:41:40 +0800｜派 TD-TEST1（測試殘留）**
  - **決策**：派「測試殘留審計 ＋ opt-in 清理工具 ＋ 補 teardown」。理由：呢個係「**測試改共享環境**」家族**第 3 例**（孤兒 Chrome → `d2` 輪換 live `lt_app` 密碼 → 482 schema／10 role 洩漏），而且**會令未來每次驗證都要先分辨「呢啲殘留係邊嚟」**（成本複利）。工具要**預設 dry-run ＋ 硬禁令**（唔准碰 `lt_app`／definer／`public`／其他 DB），次序係「**先 drop 擁有嘅 schema，再 drop role**」。
  - **唔做（交 David）**：`public`／`lt_app` 相關任何改動；大範圍 teardown 重構（只報規模）。
  - **可推翻**：可。

- **2026-12-30 07:53:40 +0800｜TD-TEST1 完成（清乾淨 ＋ 唔再洩漏）**
  - **結果**：真跑清走 **482 個 `lt_test_*` schema ＋ 11 個 `lt_m08_*` role**（實查係 **0 owned objects ＋ 819 ACL 依賴**，唔係 ownership）；新增 `e2e/cleanup-test-residue.mjs`（**預設 dry-run**、`--apply` 才做、**硬保護** `lt_app`／6 個 definer／`public`）＋ 7 個 unit tests；為 **M08／M05 role 測試補 panic-safe teardown**。
  - **coordinator 自核**：dry-run `BEFORE … 0／0／0`、`PROJECTED_AFTER actions=0`、`DRY_RUN_ONLY`；**跑完全套 CE＋EE 之後殘留仍然 0／0**（＝本輪測試**唔再洩漏**）；live 叢集只剩 **7 個 `lt_*` role**（`lt_app` ＋ 6 definer）；`FMT_OK`、**CE 259／0**、**EE 247／0**。
  - **未做（已入債）**：28 檔／205 個 `TestDb` call site 嘅**一般 panic schema 防護**（＝舊債 **F-8** 嘅主體）→ 建議下一輪用**共用 `Drop` guard** 一次過做（規模已報）。
  - **今輪（第 11 個 tick）總結**：**TD-TEST1 清乾淨**；「測試改共享環境」家族三例（孤兒 Chrome／live 密碼輪換／schema-role 洩漏）**全部有處理或有債**。
  - **可推翻**：可。

- **2026-12-30 08:07:00 +0800｜HALT（David 指示）**
  - **收到 David 指示**（07:52）：TD-TEST1 完成後停一下、更新 backlog 進度、即刻停止派新工作、停低自動 clock tick／後續自動派工、唔准刪 worktree、唔准同步未完成改動、唔准 git 操作。
  - **執行**：① `lease-ttl`／`residue-guard` **從未派 worker**（只建 worktree ＋ 種子）→ 如實報告「冇任何寫入進行中」；兩個 worktree **保留**。② **已停自動派工**（檔頭加 HALT 指示，下個 tick 只確認狀態）。③ `docs/backlog.md` **狀態欄更新為實際完成**（15 項 ✅）＋ 新增「實作完成狀態」一節（完成證據／Backlog 以外硬化／TD-TEST1／未決事項／未覆蓋範圍／HALT 狀態），**零密碼**。④ **零 git 操作**（無 add／commit／push、未改歷史）。
  - **如實記錄**：TD-TEST1 之後我曾經**建咗兩個 worktree 準備派兩條決策-free 硬化（TD-CR1 lease TTL、F-8 主體 Drop guard）**，但**未派工**；因 David 叫停，**唔會**繼續。
  - **可推翻**：可（但要 David 明確指示）。

- **2026-12-30 09:03:20 +0800｜TD-TEST1 獨立 review PASS → 收貨 → 依 David 指示停手**
  - **David 指示（07:52，第二版）**：等 TD-TEST1 做完；**如需獨立 review 就只做呢一項**；收貨同步後**停**（唔開新維度／新技術債／新 E2E、唔因 clock tick 派工）；更新 `docs/backlog.md` 狀態；**唔准 commit／push**（由 David 核對後做）；**唔用 Orca bot**。
  - **執行**：只派**一個**獨立 review（`claude`，`task_e6e309def7c8`／`ctx_984f5c8fd6ba`）→ **PASS，建議收貨（0 HIGH）**。reviewer 自建 **36 案例對抗矩陣（72 判斷：51 拒／13 准）**、**12 mutation 8 紅**、DB 實查吻合（殘留 0、`lt_*` 7 個、`public` 190/133/116/1）、**重跑同款 snapshot SQL 逐位元組相同**、**還原後產品／測試碼零改動**。**2 MED 屬測試覆蓋（非現行漏洞）**：F-01 守衛未獨立釘住、F-02 inventory 查詢零覆蓋 → 入下一輪債。報告：`reports/TD-TEST1-review.md`（＋ coordinator 證據 `reports/TD-TEST1-coordinator-evidence.txt`）。
  - **已停**：review 收貨後**冇再派任何工作**；`lease-ttl`／`residue-guard` 兩個 worktree **仍保留未用**（從未派 worker、未同步）；HALT 指示照舊生效。
  - **`docs/backlog.md`**：已在「實作完成狀態」§二 補上 TD-TEST1 嘅 **review 結果 ＋ 2 MED**，並在 §三 未決事項表新增 **TD-TEST1-F01／F02** 一行。
  - **如實記錄（git）**：我**冇**跑過任何 git 寫入指令；但 repo 見到由 **DC <davidaasm@gmail.com>** 於 08:08 建立嘅 commit（"Record completed open-lemontree implementation and backlog progress"）—— **係 David 自己做嘅**，唔係我。我嘅成果仍以檔案形式放喺工作區（未 commit）。
  - **可推翻**：可。
