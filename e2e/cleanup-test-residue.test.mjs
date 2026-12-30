#!/usr/bin/env node
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const modulePath = new URL("./cleanup-test-residue.mjs", import.meta.url);
const loadModule = () => import(modulePath);

function inventory(overrides = {}) {
  return {
    database: "lemon",
    databaseOid: "16400",
    schemas: [{ name: "lt_test_0123456789abcdef0123456789abcdef", owner: "lemon" }],
    roles: [{ name: "lt_m08_0123456789abcdef", active: false }],
    dependencies: [{
      role: "lt_m08_0123456789abcdef",
      dbid: "16400",
      schema: "lt_test_0123456789abcdef0123456789abcdef",
      type: "table",
      name: "sales_orders",
    }],
    activeRoles: [],
    ...overrides,
  };
}

test("TD-TEST1 default is dry-run and only explicit --apply enables mutation", async () => {
  const { parseArgs } = await loadModule();
  assert.deepEqual(parseArgs([]), { apply: false });
  assert.deepEqual(parseArgs(["--apply"]), { apply: true });
  assert.throws(() => parseArgs(["--yes"]), /only --apply/i);
});

test("TD-TEST1 plan drops whitelisted schemas cascade before roles", async () => {
  const { buildCleanupPlan } = await loadModule();
  const plan = buildCleanupPlan(inventory());
  assert.deepEqual(plan.map(({ kind, name }) => ({ kind, name })), [
    { kind: "schema", name: "lt_test_0123456789abcdef0123456789abcdef" },
    { kind: "role", name: "lt_m08_0123456789abcdef" },
  ]);
  assert.match(plan[0].sql, /^drop schema if exists .* cascade$/);
  assert.match(plan[1].sql, /^drop role if exists /);
});

test("TD-TEST1 hard assertions reject protected and unknown names", async () => {
  const { assertSafeInventory } = await loadModule();
  for (const name of [
    "public", "lt_app", "lt_accounting_definer", "lt_enterprise_definer",
    "lt_inventory_definer", "lt_plugins_definer", "lt_pos_definer", "lt_purchasing_definer",
  ]) {
    assert.throws(
      () => assertSafeInventory(inventory({ schemas: [], roles: [], dependencies: [], [name === "public" ? "schemas" : "roles"]: [{ name }] })),
      new RegExp(`protected|whitelist`, "i"),
      name,
    );
  }
  assert.throws(
    () => assertSafeInventory(inventory({ schemas: [{ name: "lt_unknown_schema" }], roles: [], dependencies: [] })),
    /whitelist/i,
  );
});

test("TD-TEST1 refuses dependencies outside lemon or lt_test schemas", async () => {
  const { assertSafeInventory } = await loadModule();
  assert.throws(
    () => assertSafeInventory(inventory({ dependencies: [{ role: "lt_m08_0123456789abcdef", dbid: "999", schema: "lt_test_0123456789abcdef0123456789abcdef", type: "table" }] })),
    /outside lemon|another database/i,
  );
  assert.throws(
    () => assertSafeInventory(inventory({ dependencies: [{ role: "lt_m08_0123456789abcdef", dbid: "16400", schema: "public", type: "table" }] })),
    /outside.*lt_test_|protected/i,
  );
});

test("TD-TEST1 refuses to mutate a role with an active connection", async () => {
  const { assertSafeInventory } = await loadModule();
  assert.throws(
    () => assertSafeInventory(inventory({ activeRoles: ["lt_m08_0123456789abcdef"] }), { apply: true }),
    /active connection/i,
  );
  assert.doesNotThrow(() => assertSafeInventory(inventory({ activeRoles: ["lt_m08_0123456789abcdef"] }), { apply: false }));
});

test("TD-TEST1 database guard accepts only lemon and identifiers are quoted", async () => {
  const { assertLemonDatabase, quoteIdentifier } = await loadModule();
  assert.equal(assertLemonDatabase("postgres://lemon:secret@127.0.0.1:5433/lemon").database, "lemon");
  for (const url of ["postgres://lemon:secret@127.0.0.1:5433/postgres", "not a url"]) {
    assert.throws(() => assertLemonDatabase(url), /lemon|valid TEST_DATABASE_URL/i);
  }
  assert.equal(quoteIdentifier('lt_test_odd"name'), '"lt_test_odd""name"');
});

test("TD-TEST1 every Rust test that creates a cluster role has a panic guard and absence assertion", async () => {
  const files = [
    "crates/lt-api/tests/d2_least_privilege.rs",
    "crates/lt-api/tests/m00_us_006_review_fixes.rs",
    "crates/lt-api/tests/m00_us_008_hardening.rs",
    "crates/lt-api/tests/m00_us_010.rs",
    "crates/lt-api/tests/m00_us_010_provisioning.rs",
    "crates/lt-api/tests/m00_us_010_review_fixes.rs",
    "crates/lt-api/tests/m00_us_010_shell_provisioning.rs",
  ];
  const missing = [];
  for (const file of files) {
    const source = readFileSync(new URL(`../${file}`, import.meta.url), "utf8");
    for (const needle of ["mod role_guard;", "TestRoleGuard::new", "assert_role_absent"]) {
      if (!source.includes(needle)) missing.push(`${file}: ${needle}`);
    }
  }
  assert.deepEqual(missing, [], "role-creating tests need panic-safe cleanup");
});
