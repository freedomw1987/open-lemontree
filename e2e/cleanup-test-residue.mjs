#!/usr/bin/env node
// Opt-in cleanup for test residue in the shared lemon database. Default: dry-run.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

export const SCHEMA_PREFIX = "lt_test_";
export const ROLE_PREFIXES = Object.freeze([
  "lt_m08_",
  "lt_shell_probe_",
  "lt_test_app_",
  "lt_runtime_op1_",
  "lt_runtime_probe_",
  "lt_m06_least_",
  "lt_panic_guard_",
  "lt_accounting_probe_",
  "lt_provision_probe_",
  "lt_acl_probe_",
]);
export const PROTECTED_ROLES = Object.freeze([
  "lt_app",
  "lt_accounting_definer",
  "lt_enterprise_definer",
  "lt_inventory_definer",
  "lt_plugins_definer",
  "lt_pos_definer",
  "lt_purchasing_definer",
]);

export function parseArgs(args) {
  if (args.length === 0) return { apply: false };
  if (args.length === 1 && args[0] === "--apply") return { apply: true };
  throw new Error("usage: node e2e/cleanup-test-residue.mjs [--apply]; only --apply enables mutation");
}

export function quoteIdentifier(value) {
  return `"${String(value).replaceAll('"', '""')}"`;
}

export function assertLemonDatabase(raw) {
  let url;
  try {
    url = new URL(raw);
  } catch {
    throw new Error("valid TEST_DATABASE_URL is required");
  }
  const database = decodeURIComponent(url.pathname.replace(/^\/+/, ""));
  assert.equal(database, "lemon", "hard assertion: cleanup only targets the lemon database");
  assert.ok(url.username, "TEST_DATABASE_URL must include a username");
  return { database, username: decodeURIComponent(url.username) };
}

function isWhitelistedRole(name) {
  return ROLE_PREFIXES.some((prefix) => name.startsWith(prefix));
}

export function assertSafeInventory(current, { apply = false } = {}) {
  assert.equal(current.database, "lemon", "hard assertion: non-lemon inventory is forbidden");
  for (const { name } of current.schemas) {
    assert.notEqual(name, "public", "hard assertion: public schema is protected");
    assert.ok(name.startsWith(SCHEMA_PREFIX), `schema is outside the lt_test_ whitelist: ${name}`);
  }
  for (const { name } of current.roles) {
    assert.ok(!PROTECTED_ROLES.includes(name), `hard assertion: protected role must not be touched: ${name}`);
    assert.ok(isWhitelistedRole(name), `role is outside the test-role whitelist: ${name}`);
  }
  for (const dependency of current.dependencies) {
    assert.ok(!PROTECTED_ROLES.includes(dependency.role), `hard assertion: protected role dependency: ${dependency.role}`);
    assert.equal(String(dependency.dbid), String(current.databaseOid), `role dependency is outside lemon / in another database: ${dependency.role}`);
    assert.ok(
      dependency.schema?.startsWith(SCHEMA_PREFIX),
      `role dependency is outside lt_test_ schemas or protected: ${dependency.role} ${dependency.schema ?? "<null>"} ${dependency.type}`,
    );
  }
  if (apply) {
    assert.deepEqual(current.activeRoles, [], `refusing active connection to test role(s): ${current.activeRoles.join(", ")}`);
  }
}

export function buildCleanupPlan(current, options = {}) {
  assertSafeInventory(current, options);
  return [
    ...current.schemas.map(({ name }) => ({
      kind: "schema",
      name,
      sql: `drop schema if exists ${quoteIdentifier(name)} cascade`,
    })),
    ...current.roles.map(({ name }) => ({
      kind: "role",
      name,
      sql: `drop role if exists ${quoteIdentifier(name)}`,
    })),
  ];
}

const PROTECTED_SNAPSHOT_SQL = `
select 'ROLE_PROTECTED', rolname, rolsuper, rolinherit, rolcreaterole, rolcreatedb,
       rolcanlogin, rolreplication, rolbypassrls, rolconnlimit,
       coalesce(rolvaliduntil::text,'<null>'), md5(coalesce(rolpassword,'<null>'))
from pg_authid
where rolname='lt_app' or rolname in ('lt_accounting_definer','lt_enterprise_definer',
  'lt_inventory_definer','lt_plugins_definer','lt_pos_definer','lt_purchasing_definer')
order by rolname;
select 'PUBLIC_COUNTS',
  (select count(*) from pg_class c join pg_namespace n on n.oid=c.relnamespace where n.nspname='public'),
  (select count(*) from pg_proc p join pg_namespace n on n.oid=p.pronamespace where n.nspname='public'),
  (select count(*) from pg_type t join pg_namespace n on n.oid=t.typnamespace where n.nspname='public'),
  (select count(*) from pg_namespace where nspname='public');
select 'PUBLIC_OBJECT_FINGERPRINT', md5(string_agg(x.identity,'|' order by x.identity))
from (
  select (pg_identify_object(d.classid,d.objid,d.objsubid)).identity as identity
  from pg_depend d
  where (pg_identify_object(d.classid,d.objid,d.objsubid)).schema='public'
) x;
`;

function psql(credentials, sql, { tuples = true } = {}) {
  const container = process.env.CLEANUP_DOCKER_POSTGRES ?? "open-lemontree-postgres-1";
  const args = ["exec", "-i", container, "psql", "-U", credentials.username, "-d", "lemon", "-X", "-v", "ON_ERROR_STOP=1"];
  if (tuples) args.push("-At", "-F", "\t");
  const result = spawnSync("docker", args, {
    input: sql,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`psql failed (${result.status}): ${result.stderr.trim()}`);
  return result.stdout.trim();
}

function rows(output) {
  return output ? output.split("\n").map((line) => line.split("\t")) : [];
}

function readInventory(credentials) {
  const databaseRows = rows(psql(credentials, "select current_database(), oid::text from pg_database where datname=current_database();"));
  assert.equal(databaseRows.length, 1, "could not establish current database identity");
  const [database, databaseOid] = databaseRows[0];
  assert.equal(database, "lemon", "hard assertion: connected database must be lemon");
  const schemas = rows(psql(credentials, "select nspname, pg_get_userbyid(nspowner) from pg_namespace where nspname like 'lt\\_%' escape '\\' order by nspname;"))
    .map(([name, owner]) => ({ name, owner }));
  const rolePattern = ROLE_PREFIXES.map((prefix) => `'${prefix.replaceAll("_", "\\_")}%'`).join(" or rolname like ");
  const roles = rows(psql(credentials, `select rolname, exists(select 1 from pg_stat_activity a where a.usename=r.rolname and a.pid<>pg_backend_pid())::text from pg_roles r where rolname like ${rolePattern} order by rolname;`))
    .map(([name, active]) => ({ name, active: active === "t" }));
  const activeRoles = roles.filter(({ active }) => active).map(({ name }) => name);
  const dependencies = rows(psql(credentials, `
select r.rolname, d.dbid::text,
       coalesce(nullif(x.schema,''), case when x.type='schema' then x.name end),
       x.type, x.name
from pg_roles r
join pg_shdepend d on d.refclassid='pg_authid'::regclass and d.refobjid=r.oid
cross join lateral pg_identify_object(d.classid,d.objid,d.objsubid) x
where rolname like ${rolePattern}
order by r.rolname, d.dbid, x.schema, x.type, x.name;
`)).map(([role, dbid, schema, type, name]) => ({ role, dbid, schema, type, name }));
  return { database, databaseOid, schemas, roles, dependencies, activeRoles };
}

function protectedSnapshot(credentials) {
  return psql(credentials, PROTECTED_SNAPSHOT_SQL);
}

function printSummary(label, current) {
  const dependencyCount = current.dependencies.length;
  console.log(`${label} database=${current.database} lt_test_schemas=${current.schemas.length} test_roles=${current.roles.length} role_dependencies=${dependencyCount} active_test_roles=${current.activeRoles.length}`);
}

async function main() {
  const { apply } = parseArgs(process.argv.slice(2));
  const credentials = assertLemonDatabase(process.env.TEST_DATABASE_URL);
  const before = readInventory(credentials);
  const protectedBefore = protectedSnapshot(credentials);
  printSummary("BEFORE", before);
  console.log(`MODE ${apply ? "apply" : "dry-run"}; protected roles=${PROTECTED_ROLES.join(",")}; protected schemas=public`);
  const plan = buildCleanupPlan(before, { apply });
  for (const action of plan) {
    console.log(`${apply ? "APPLY" : "DRY_RUN"} ${action.kind} ${quoteIdentifier(action.name)} sql=${action.sql}`);
    if (apply) psql(credentials, `${action.sql};`, { tuples: false });
  }
  if (before.activeRoles.length > 0) {
    console.log(`ACTIVE_TEST_ROLES ${before.activeRoles.join(",")}`);
  }
  if (apply) {
    const after = readInventory(credentials);
    const protectedAfter = protectedSnapshot(credentials);
    assert.equal(protectedAfter, protectedBefore, "hard assertion: lt_app/definer/public changed during cleanup");
    printSummary("AFTER", after);
    assert.equal(after.schemas.length, 0, "lt_test schemas remain after apply");
    assert.equal(after.roles.length, 0, "test roles remain after apply");
    console.log("PROTECTED_UNCHANGED lt_app=true six_definers=true public=true");
    console.log(`CLEANUP_APPLY_PASS dropped_schemas=${before.schemas.length} dropped_roles=${before.roles.length}`);
  } else {
    console.log(`PROJECTED_AFTER lt_test_schemas=0 test_roles=0 actions=${plan.length}`);
    console.log("DRY_RUN_ONLY no database objects were changed; rerun with --apply to mutate");
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => {
    console.error(`CLEANUP_FATAL ${error.message}`);
    process.exitCode = 1;
  });
}
