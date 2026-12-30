-- F-03：供應商建立函式明確驗證 organization；既有 FK 繼續提供最終約束。
-- F-04 的 org＋pending 檢查已在 0002_dual_write_invariants.sql 收口，此處不重複改寫。

create or replace function purchasing_create_supplier(p_supplier jsonb) returns void language plpgsql security definer as $$
begin
    if not exists(select 1 from organizations o where o.id=(p_supplier->>'organization_id')::uuid) then
        raise exception 'supplier organization not found';
    end if;
    if length(trim(p_supplier->>'code'))=0 or length(p_supplier->>'code')>64
       or length(trim(p_supplier->>'name'))=0 or length(p_supplier->>'name')>200
       or length(p_supplier->>'contact_name')>200 or length(p_supplier->>'phone')>50 or length(p_supplier->>'payment_terms')>200 then
        raise exception 'supplier fields are empty or exceed length limits';
    end if;
    insert into suppliers(id,organization_id,code,name,contact_name,phone,payment_terms,is_active)
    values((p_supplier->>'id')::uuid,(p_supplier->>'organization_id')::uuid,trim(p_supplier->>'code'),trim(p_supplier->>'name'),
      trim(p_supplier->>'contact_name'),trim(p_supplier->>'phone'),trim(p_supplier->>'payment_terms'),true);
end;
$$;

alter function purchasing_create_supplier(jsonb) owner to lt_purchasing_definer;
revoke all on function purchasing_create_supplier(jsonb) from public;
grant execute on function purchasing_create_supplier(jsonb) to lt_purchasing_definer;
do $$ begin
    if exists(select 1 from pg_roles where rolname='lt_app') then
        grant execute on function purchasing_create_supplier(jsonb) to lt_app;
    end if;
end $$;
