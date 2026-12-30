-- POS 日結以退貨業務發生時間選單；原單門店經 sales_orders 主鍵回查。
create index sales_returns_day_close on sales_returns(organization_id,occurred_at,id);
