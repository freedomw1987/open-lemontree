-- M05／部署：runtime group 只獲 DML、sequence usage 與必要 definer EXECUTE；無 DDL／TRUNCATE／superuser。
-- lt_app 未佈建時全部條件式略過，舊安裝以 DATABASE_URL fallback 繼續運作。

revoke all on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) from public;
revoke all on function reverse_journal(uuid,uuid,uuid,text,text) from public;

do $$
begin
    if exists (select 1 from pg_roles where rolname = 'lt_app') then
        execute format('grant usage on schema %I to lt_app', current_schema());
        execute format('grant select, insert, update, delete on all tables in schema %I to lt_app', current_schema());
        execute format('grant usage on all sequences in schema %I to lt_app', current_schema());
        grant execute on function append_journal(uuid,uuid,date,text,text,text,text,text,numeric,text,text,jsonb,uuid) to lt_app;
        grant execute on function reverse_journal(uuid,uuid,uuid,text,text) to lt_app;
    end if;
end;
$$;
