-- `/pos/orders` 無 store_id 路徑以 organization_id＋發生時間分頁；store／日結沿用原索引。
create index if not exists sales_orders_org_occurred_page
    on sales_orders(organization_id,occurred_at desc,id);
