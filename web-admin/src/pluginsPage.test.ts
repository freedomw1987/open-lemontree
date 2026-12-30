import assert from "node:assert/strict";
import { test } from "node:test";
import React from "react";
import TestRenderer, { act } from "react-test-renderer";
import jiti from "jiti";

(globalThis as { React?: typeof React }).React = React;
type PageProps = { onUnauthorized: () => void; client: typeof import("./api.ts").pluginApi };
const { PluginsPage } = await jiti(import.meta.url, { jsx: true }).import("./pages/PluginsPage.tsx") as { PluginsPage: React.ComponentType<PageProps> };
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const plugin = {
  id: "plugin-1", organization_id: "org-1", name: "GIA", endpoint_url: "http://localhost/webhook",
  subscribed_events: ["product.updated"], is_active: true, created_at: "2026-01-01", updated_at: "2026-01-01",
};
const deadLetter = {
  id: "delivery-1", plugin_id: "plugin-1", event_id: "event-1", event_type: "order.completed", payload: {},
  attempt_count: 4, next_attempt_at: "2026-01-01", status: "dead_letter" as const, last_status_code: 500,
  last_error: "HTTP 500", signature: "sha256=abc", resend_count: 0, last_resent_at: null,
  created_at: "2026-01-01", updated_at: "2026-01-01",
};

function fakeClient(overrides: Record<string, unknown> = {}) {
  const calls: Record<string, unknown[]> = { create: [], resend: [] };
  const client = {
    list: async () => ({ items: [], total: 0, page: 1, page_size: 50, total_pages: 0 }),
    events: async () => [
      { event_type: "order.completed", version: "v1", schema: {} },
      { event_type: "product.updated", version: "v1", schema: {} },
    ],
    scopes: async () => ["catalog:read", "catalog:custom_fields:write"],
    create: async (input: unknown) => {
      calls.create.push(input);
      return { plugin, api_key: "ltpk_one_time", hmac_secret: "secret_one_time" };
    },
    update: async () => plugin,
    deactivate: async () => undefined,
    tokens: async () => [],
    createToken: async () => { throw new Error("not used"); },
    revokeToken: async () => undefined,
    deliveries: async () => ({ items: [deadLetter], total: 1, page: 1, page_size: 20, total_pages: 1 }),
    resend: async (id: string) => { calls.resend.push(id); return { ...deadLetter, status: "pending" as const, resend_count: 1 }; },
    resendBatch: async () => ({ items: [] }),
    ...overrides,
  };
  return { client, calls };
}

function button(root: TestRenderer.ReactTestRenderer, text: string) {
  return root.root.findAllByType("button").find((node) => node.children.join("").includes(text));
}

test("M07 page render restricts event choices and shows credentials exactly once", async () => {
  const { client, calls } = fakeClient();
  let root: TestRenderer.ReactTestRenderer;
  await act(async () => {
    root = TestRenderer.create(React.createElement(PluginsPage, { onUnauthorized() {}, client }));
    await Promise.resolve();
  });
  root = root!;
  const eventChoices = root.root.findAllByType("input").filter((node) =>
    node.props.type === "checkbox" && ["order.completed", "product.updated"].some((event) => node.parent?.children.join("").includes(event)),
  );
  assert.equal(eventChoices.length, 2, "只 render server-defined 兩個事件");
  assert.equal(JSON.stringify(root.toJSON()).includes("not.defined"), false);
  const productChoice = eventChoices.find((node) => node.props.checked === false)!;
  await act(async () => { productChoice.props.onChange(); });
  const nameInput = root.root.findAllByType("input").find((node) => node.props.value === "")!;
  await act(async () => { nameInput.props.onChange({ target: { value: "GIA" } }); });
  await act(async () => { root.root.findByType("form").props.onSubmit({ preventDefault() {} }); await Promise.resolve(); });
  assert.deepEqual((calls.create[0] as { subscribed_events: string[] }).subscribed_events, ["order.completed", "product.updated"]);
  assert.equal(JSON.stringify(root.toJSON()).includes("secret_one_time"), true);
  const dismiss = button(root, "我已安全保存");
  assert.ok(dismiss);
  await act(async () => { dismiss!.props.onClick(); });
  assert.equal(JSON.stringify(root.toJSON()).includes("secret_one_time"), false, "關閉後頁面不得再出現 secret");
  root.unmount();
});

test("M07 page dead-letter resend requires second confirmation before API mutation", async () => {
  const { client, calls } = fakeClient();
  let root: TestRenderer.ReactTestRenderer;
  await act(async () => {
    root = TestRenderer.create(React.createElement(PluginsPage, { onUnauthorized() {}, client }));
    await Promise.resolve();
  });
  root = root!;
  const resend = button(root, "重送");
  assert.ok(resend);
  await act(async () => { resend!.props.onClick(); });
  assert.equal(calls.resend.length, 0, "未確認前不得 call mutation");
  assert.equal(JSON.stringify(root.toJSON()).includes("二次確認"), true);
  const confirm = button(root, "確認執行");
  assert.ok(confirm);
  await act(async () => { confirm!.props.onClick(); await Promise.resolve(); });
  assert.deepEqual(calls.resend, ["delivery-1"]);
  root.unmount();
});
