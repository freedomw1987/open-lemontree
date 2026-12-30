-- M00-US-006 LOW-7：補齊 M04 definer 函式的 runtime EXECUTE，永不授予 PUBLIC。
-- lt_app 尚未由舊 volume 建立時，先以 NOLOGIN 建角色；權威 provisioning 之後會安全地改 LOGIN。

revoke all on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from public;
revoke all on function set_stock_transfer_status(uuid,text) from public;
revoke all on function set_stock_take_status(uuid,text) from public;

do $$
begin
    if not exists (select 1 from pg_roles where rolname = 'lt_app') then
        create role lt_app nologin nosuperuser nocreatedb nocreaterole noinherit;
    end if;
end;
$$;

grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_app;
grant execute on function set_stock_transfer_status(uuid,text) to lt_app;
grant execute on function set_stock_take_status(uuid,text) to lt_app;
