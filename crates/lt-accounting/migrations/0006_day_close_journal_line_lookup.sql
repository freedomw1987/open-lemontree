-- POS 日結按已選業務單據的 journal_entry_id 讀分錄行；避免全表掃 journal_lines。
create index journal_lines_entry on journal_lines(entry_id);
