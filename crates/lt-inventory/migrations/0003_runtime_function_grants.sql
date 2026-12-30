-- M04 R-03 收尾：與 M05 一致，definer 函式永不授予 PUBLIC；只授 runtime group。

revoke all on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) from public;
revoke all on function set_stock_transfer_status(uuid,text) from public;
revoke all on function set_stock_take_status(uuid,text) from public;

do $$
begin
    if exists (select 1 from pg_roles where rolname = 'lt_app') then
        grant execute on function append_stock_ledger(uuid,uuid,uuid,text,numeric,text,uuid,uuid,jsonb) to lt_app;
        grant execute on function set_stock_transfer_status(uuid,text) to lt_app;
        grant execute on function set_stock_take_status(uuid,text) to lt_app;
    end if;
end;
$$;
