export interface DeliveryFilter {
  status?: string;
  event_type?: string;
  page?: number;
  page_size?: number;
}

export function parseSubscriptions(available: string[], selected: string[]): string[] {
  const allowed = new Set(available);
  const invalid = selected.filter((event) => !allowed.has(event));
  if (invalid.length > 0) throw new Error(`包含未定義事件：${invalid.join(", ")}`);
  return [...new Set(selected)];
}

interface CreatedSecrets {
  api_key: string;
  hmac_secret: string;
}

interface Credentials {
  apiKey: string;
  hmacSecret: string;
}

/** 只存在於目前頁面記憶體；關閉一次性警告後即清除，沒有讀回 API。 */
export class OneTimeCredentials {
  private value: Credentials | null = null;

  capture(created: CreatedSecrets): void {
    this.value = { apiKey: created.api_key, hmacSecret: created.hmac_secret };
  }

  current(): Credentials | null {
    return this.value ? { ...this.value } : null;
  }

  dismiss(): void {
    this.value = null;
  }

  warning(): string {
    return this.value ? "API Key 與 HMAC Signing Secret 只顯示一次；請立即安全保存，關閉後無法由系統讀回。" : "";
  }
}

export function deliveriesPath(filter: DeliveryFilter): string {
  const query = new URLSearchParams();
  if (filter.status) query.set("status", filter.status);
  if (filter.event_type) query.set("event_type", filter.event_type);
  query.set("page", String(Math.max(1, Math.min(filter.page ?? 1, 1_000_000))));
  query.set("page_size", String(Math.max(1, Math.min(filter.page_size ?? 20, 100))));
  return `/api/v1/webhooks/deliveries?${query.toString()}`;
}

export function selectedDeadLetterIds(deliveries: { id: string; status: string }[]): string[] {
  return deliveries.filter((delivery) => delivery.status === "dead_letter").map((delivery) => delivery.id);
}

export function requiresConfirmation(action: string): boolean {
  return ["deactivate-plugin", "revoke-token", "resend-dead-letter"].includes(action);
}
