-- 保持 0006 不變；重跑部署修復時亦安全，冇重複建立同名索引。
create index if not exists sales_returns_day_close on sales_returns(organization_id,occurred_at,id);
