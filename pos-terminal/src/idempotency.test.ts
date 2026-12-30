import { describe, expect, it, vi } from "vitest";
import { IdempotencyIntent, runWithIdempotency } from "./idempotency";

describe("M06 checkout and refund idempotency intent", () => {
  it("M06-idempotency-reuses-the-same-key-after-a-5xx-then-rotates-after-success", async () => {
    // Given a failed first checkout; When retrying the identical cart; Then the key is byte-identical.
    const keys = ["checkout-key-1", "checkout-key-2"];
    const intent = new IdempotencyIntent(() => keys.shift() ?? "unexpected");
    const send = vi.fn<(key: string) => Promise<string>>()
      .mockRejectedValueOnce(new Error("HTTP 500"))
      .mockResolvedValueOnce("order-1")
      .mockResolvedValueOnce("order-2");

    await expect(runWithIdempotency(intent, "cart-A", send)).rejects.toThrow("HTTP 500");
    await expect(runWithIdempotency(intent, "cart-A", send)).resolves.toBe("order-1");
    expect(send.mock.calls.map(([key]) => key)).toEqual(["checkout-key-1", "checkout-key-1"]);

    await expect(runWithIdempotency(intent, "cart-A", send)).resolves.toBe("order-2");
    expect(send.mock.calls[2]?.[0]).toBe("checkout-key-2");
  });

  it("M06-idempotency-reuses-key-after-network-timeout", async () => {
    const intent = new IdempotencyIntent(() => "refund-key-1");
    const send = vi.fn<(key: string) => Promise<string>>()
      .mockRejectedValueOnce(new DOMException("timeout", "TimeoutError"))
      .mockResolvedValueOnce("return-1");
    await expect(runWithIdempotency(intent, "refund-A", send)).rejects.toThrow("timeout");
    await expect(runWithIdempotency(intent, "refund-A", send)).resolves.toBe("return-1");
    expect(send.mock.calls.map(([key]) => key)).toEqual(["refund-key-1", "refund-key-1"]);
  });

  it("M06-idempotency-changed-payload-gets-a-new-intent-key", async () => {
    const keys = ["key-A", "key-B"];
    const intent = new IdempotencyIntent(() => keys.shift() ?? "unexpected");
    const send = vi.fn<(key: string) => Promise<string>>().mockResolvedValue("ok");
    await runWithIdempotency(intent, "cart-A", send);
    await runWithIdempotency(intent, "cart-B", send);
    expect(send.mock.calls.map(([key]) => key)).toEqual(["key-A", "key-B"]);
  });
});
