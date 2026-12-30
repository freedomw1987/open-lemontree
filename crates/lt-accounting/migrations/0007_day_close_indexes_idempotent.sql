-- 保持 0006 不變；重跑部署修復時亦安全，冇重複建立同名索引。
create index if not exists journal_lines_entry on journal_lines(entry_id);
