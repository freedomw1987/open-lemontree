/** Key 綁定「結帳／退貨意圖」；失敗保留、成功才清除。 */
export class IdempotencyIntent {
  private active: { fingerprint: string; key: string } | null = null;

  constructor(private readonly createKey: () => string = () => crypto.randomUUID()) {}

  keyFor(fingerprint: string): string {
    if (this.active?.fingerprint === fingerprint) return this.active.key;
    this.active = { fingerprint, key: this.createKey() };
    return this.active.key;
  }

  succeed(fingerprint: string): void {
    if (this.active?.fingerprint === fingerprint) this.active = null;
  }
}

export async function runWithIdempotency<T>(
  intent: IdempotencyIntent,
  fingerprint: string,
  send: (key: string) => Promise<T>,
): Promise<T> {
  const key = intent.keyFor(fingerprint);
  // await 拋錯時唔會執行 succeed；5xx／timeout／409 都保留同一意圖供重試。
  const result = await send(key);
  intent.succeed(fingerprint);
  return result;
}
