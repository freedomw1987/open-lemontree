import { render, screen } from "@testing-library/react";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { ApiError, posApi } from "./api";
import { calculateCart } from "./cart";
import { Shell } from "./components/Shell";
import { decimal } from "./money";
import { fixtureConfig, fixtureDayClose, fixtureProduct } from "./test/fixtures";
import { defaultTerminalConfig, validateTerminalConfig } from "./terminalConfig";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

function sourceFiles(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => entry.isDirectory()
    ? sourceFiles(join(directory, entry.name))
    : /\.(ts|tsx|css)$/.test(entry.name) ? [join(directory, entry.name)] : []);
}

describe("M06 F-5 token-only color classes", () => {
  it("M06-design-no-raw-tailwind-color-scale-classes", () => {
    const scale = /(?:bg|text|border|from|to|ring)-(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)-\d/g;
    const offenders = sourceFiles(join(process.cwd(), "src")).flatMap((path) => {
      const matches = readFileSync(path, "utf8").match(scale) ?? [];
      return matches.map((match) => `${path}:${match}`);
    });
    expect(offenders).toEqual([]);
  });
});

describe("M06 N-3/N-4 token-only neutrals and binding copy", () => {
  it("M06-design-no-bg-white-text-white-and-no-legacy-token-copy", () => {
    const files = sourceFiles(join(process.cwd(), "src")).filter((path) => !path.includes(".test.") && !path.includes("/test/"));
    const offenders = files.flatMap((path) => {
      const text = readFileSync(path, "utf8");
      return (text.match(/\b(?:bg|text)-white\b/g) ?? []).map((match) => `${path}:${match}`);
    });
    expect(offenders).toEqual([]);
    const binding = readFileSync(join(process.cwd(), "src/components/TerminalBindingDialog.tsx"), "utf8");
    expect(binding).not.toContain("Access Token 沿用 Web Admin");
  });
});

describe("M06 F-6 live net-income badge", () => {
  it("M06-shell-loads-and-displays-today-net-income", async () => {
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(json(200, fixtureDayClose)));
    render(<Shell route="#/p/register" config={fixtureConfig} onNavigate={() => undefined} onEditConfig={() => undefined}><p>POS</p></Shell>);
    expect(await screen.findByLabelText("今日淨收入 700.0000")).toHaveTextContent("700.0000");
  });
});

describe("M06 F-7 NUMERIC(19,4) client guard", () => {
  it("M06-money-accepts-max-and-rejects-over-numeric-19-4", () => {
    expect(decimal("999999999999999.9999").toFixed(4)).toBe("999999999999999.9999");
    expect(() => decimal("1000000000000000.0000")).toThrow(/NUMERIC\(19,4\)/);
    expect(() => decimal("1e30")).toThrow(/NUMERIC\(19,4\)/);
  });

  it("M06-money-calculated-gross-also-cannot-exceed-numeric-19-4", () => {
    const line = { product: { ...fixtureProduct, price: "999999999999999.9999" }, quantity: "2", lineDiscount: "0" };
    expect(() => calculateCart([line], null, "0", "0")).toThrow(/NUMERIC\(19,4\)/);
  });
});

describe("M06 F-8 explicit 413 response", () => {
  it("M06-api-413-has-body-size-specific-message", () => {
    const error = new ApiError(413, { code: "PAYLOAD_TOO_LARGE", message: "POS 請求不可超過 1 MiB", details: [], request_id: "r413" });
    expect(error.message).toMatch(/單據內容過大.*減少明細行數/);
    expect(error.message).not.toMatch(/^API 請求失敗/);
  });
});

describe("M06 F-9 response schema guards", () => {
  it("M06-day-close-missing-payments-fails-before-render", async () => {
    const broken = { ...fixtureDayClose, payments: undefined };
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(json(200, broken)));
    await expect(posApi.dayClose("2026-12-28", fixtureConfig.storeId)).rejects.toThrow(/回應格式.*payments/);
  });

  it("M06-day-close-malformed-payment-row-is-also-rejected", async () => {
    const broken = { ...fixtureDayClose, payments: [null] };
    vi.stubGlobal("fetch", vi.fn<typeof fetch>().mockResolvedValue(json(200, broken)));
    await expect(posApi.dayClose("2026-12-28", fixtureConfig.storeId)).rejects.toThrow(/回應格式.*payments\[0\]/);
  });
});

describe("M06 F-13 terminal UUID validation", () => {
  it("M06-terminal-binding-rejects-malformed-uuid-before-save", () => {
    expect(validateTerminalConfig(fixtureConfig)).toBeNull();
    expect(validateTerminalConfig({ ...fixtureConfig, storeId: "not-a-uuid" })).toMatch(/UUID/);
    expect(validateTerminalConfig({ ...defaultTerminalConfig(), storeName: "店", warehouseName: "倉" })).toMatch(/UUID/);
  });
});
