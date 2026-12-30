import { describe, expect, it } from "vitest";
import {
  defaultTerminalConfig, loadTerminalConfig, paperPageRule, saveTerminalConfig,
} from "./terminalConfig";
import { fixtureConfig } from "./test/fixtures";

describe("M06 POS-U1 persistent thermal paper configuration", () => {
  it("M06-paper-default-is-80mm-for-common-thermal-printers", () => {
    expect(defaultTerminalConfig().paperSize).toBe("80mm");
  });

  it("M06-paper-selection-survives-save-and-reload", () => {
    saveTerminalConfig({ ...fixtureConfig, paperSize: "58mm" });
    expect(loadTerminalConfig().paperSize).toBe("58mm");
    saveTerminalConfig({ ...fixtureConfig, paperSize: "A4" });
    expect(loadTerminalConfig().paperSize).toBe("A4");
  });

  it("M06-paper-invalid-persisted-value-falls-back-to-safe-default", () => {
    window.localStorage.setItem("open-lemontree.pos.terminal", JSON.stringify({ ...fixtureConfig, paperSize: "letter" }));
    expect(loadTerminalConfig().paperSize).toBe("80mm");
  });

  it("M06-paper-page-rule-emits-real-css-size-for-all-supported-media", () => {
    expect(paperPageRule("58mm")).toBe("@page { size: 58mm auto; margin: 3mm; }\n@page { size: 58mm 320mm; margin: 3mm; }");
    expect(paperPageRule("80mm")).toBe("@page { size: 80mm auto; margin: 3mm; }\n@page { size: 80mm 320mm; margin: 3mm; }");
    expect(paperPageRule("A4")).toBe("@page { size: A4; margin: 12mm; }");
  });
});
