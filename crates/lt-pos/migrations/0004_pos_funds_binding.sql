-- M08-1：完成 POS 單時，資金借方必須與 sales_payments 的付款方式／科目／客戶一致。
-- 不只驗總額；現金單不得經 runtime 受控通道偽記到 1101 應收。

create function pos_assert_funds_binding() returns trigger language plpgsql as $$
declare
    v_method text;
    v_payment_account uuid;
    v_payment_client uuid;
    v_order_client uuid;
    v_expected_code text;
    v_actual_code text;
    v_expected_client uuid;
    v_total numeric;
    v_expected_debit numeric;
    v_other_debit numeric;
    v_party_ok boolean;
begin
    if not (old.status='pending' and new.status='completed') then
        return new;
    end if;

    select p.method,p.account_id,p.client_id,o.client_id,o.total
      into v_method,v_payment_account,v_payment_client,v_order_client,v_total
      from sales_payments p join sales_orders o on o.id=p.order_id
      where p.order_id=new.id;
    if not found then
        raise exception 'POS completion requires one payment binding';
    end if;
    v_expected_code := case v_method when 'cash' then '1001' when 'bank' then '1002' when 'credit' then '1101' end;
    select code into v_actual_code from accounts where id=v_payment_account;
    if v_actual_code is distinct from v_expected_code then
        raise exception 'POS payment account must match method % (expected %, got %)',v_method,v_expected_code,v_actual_code;
    end if;

    select
        coalesce(sum(l.amount) filter(where a.code=v_expected_code and l.side='debit'),0),
        coalesce(sum(l.amount) filter(where a.code in('1001','1002','1101') and a.code<>v_expected_code and l.side='debit'),0),
        coalesce(bool_and(l.party_id=coalesce(v_payment_client,v_order_client)) filter(where a.code='1101' and l.side='debit'),true)
      into v_expected_debit,v_other_debit,v_party_ok
      from journal_lines l join accounts a on a.id=l.account_id
      where l.entry_id=new.journal_entry_id;

    if v_expected_debit<>v_total or v_other_debit<>0 then
        raise exception 'POS funding debit must use only payment account % for total %',v_expected_code,v_total;
    end if;
    if v_method='credit' then
        if coalesce(v_payment_client,v_order_client) is null or not v_party_ok then
            raise exception 'POS credit funding party must equal payment client';
        end if;
    end if;
    return new;
end;
$$;

create trigger pos_a_funds_binding_guard before update on sales_orders
for each row execute function pos_assert_funds_binding();
