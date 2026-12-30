# lt-identity

## 組織與 Super Admin 邊界

Open LemonTree 目前採用**每間企業一個獨立實例、單組織多門店**的部署模型，而非多租戶共庫。Super Admin 是實例的最高權限角色，但員工建立／更新／刪除仍要求**目標員工、角色、門店及倉庫全部屬於 caller 的 `organization_id`**；Super Admin 亦不例外。跨 `organization_id` 寫入會在資料變更前以 403 拒絕，不會先 commit 再因審計 entity 不同 org 而變成 500 半寫入。

非 Super Admin 另受角色權限、受保護帳號及門店／倉庫 Scope 限制。現時單組織部署不會出現合法的跨 org 寫入；若將來正式支援多組織共庫，必須先加入明確的 tenant 邊界與 `organization_id` 檢查，不能把目前的實例全域規則當成多租戶隔離。
