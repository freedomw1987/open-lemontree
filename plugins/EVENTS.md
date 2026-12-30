# Core Domain Event Schemas v1

M07 preserves the existing transactional outbox (`event_id`, `event_type`, `schema_version = "1.0"`). At the webhook boundary it emits this **separate, versioned envelope**; existing producers and payload names are unchanged.

```json
{
  "id": "8f4b78e7-0bb4-45f1-a2ba-32dfdbe28c54",
  "type": "order.completed",
  "version": "v1",
  "occurred_at": "2026-12-28T12:00:00.000Z",
  "organization_id": "c4a43e12-7785-4a65-bb93-e55619d0a3a1",
  "store_id": null,
  "actor_id": "0de07b82-98b5-4fa1-a6bc-e9f91c67e54a",
  "payload": {}
}
```

Every request uses `Content-Type: application/json`, `X-LT-Timestamp: <epoch seconds>`, and `X-LT-Signature: sha256=<lowercase hex>`. The signature is `HMAC-SHA256(plugin_secret, timestamp + "." + raw_body)`. Receivers must use the unmodified raw body and reject timestamps outside ±300 seconds. Retries and manual resends retain `id` and `payload` but obtain a fresh timestamp/signature.

`GET /api/v1/plugins/events` is the runtime catalog. The Rust registry and `event_schemas` table contain the same v1 event names.

| Event type | Required payload fields |
| --- | --- |
| `order.completed` | `order_id`, `order_no`, `total`, `journal_entry_id` |
| `order.refunded` | `order_id`, `return_id`, `refund_amount`, `journal_entry_id` |
| `product.created`, `product.updated`, `product.deactivated` | `id`, `sku`, `name`, `custom_fields` |
| `client.created`, `client.updated`, `client.deactivated` | `id`, `code`, `name`, `custom_fields` |
| `custom_field.created`, `custom_field.updated`, `custom_field.disabled` | `id`, `entity`, `key`, `action` |
| `stock.ledger.created` | `id`, `product_id`, `warehouse_id`, `quantity` |
| `stock.negative_alert` | `product_id`, `warehouse_id`, `balance`, `ledger_id` |
| `stock.transfer.completed` | `transfer_id`, `source_warehouse_id`, `destination_warehouse_id` |
| `stock.count.approved` | `stock_take_id`, `warehouse_id` |
| `journal.posted`, `journal.reversed` | `entry_id`, `entry_no` |

Monetary values remain decimal strings. `occurred_at` is UTC RFC3339 with milliseconds. Unknown event types cannot be registered through the API or database registration trigger.
