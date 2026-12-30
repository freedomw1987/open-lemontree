import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:net";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  assertEeServerBinary,
  B4_EXIT_STARTUP_ERROR,
  B4_OBSERVATION_WINDOW_MS,
  chromePath,
  deriveB4Claims,
  findOrphanedChromes,
  findResidualProcesses,
  paperExpectation,
  parseProcessTable,
  reapOrphanedChromes,
  scanPorts,
  scanSensitiveText,
} from "./hardening.mjs";

test("F-10: EE binary guard accepts the compile-time EE audit marker", () => {
  // Given a binary containing the EE-only implementation path, when preflight runs, then it returns evidence.
  const result = assertEeServerBinary("/tmp/lt-server-ee", {
    readFile: () => Buffer.from("prefix crates/lt-enterprise/src/ee/audit.rs suffix"),
  });
  assert.deepEqual(result, { path: "/tmp/lt-server-ee", eeMarker: "crates/lt-enterprise/src/ee/audit.rs" });
});

test("F-10: CE binary guard fails with the cargo test trap and rebuild remedy named", () => {
  // Given a CE binary without EE-only code, when preflight runs, then it must fail before starting the server.
  assert.throws(() => assertEeServerBinary("/tmp/lt-server-ce", { readFile: () => Buffer.from("CE only") }),
    (error) => {
      assert.match(error.message, /E2E_EE_BINARY_REQUIRED/);
      assert.match(error.message, /cargo test --workspace/);
      assert.match(error.message, /cargo build -p lt-api --bin lt-server --features ee/);
      return true;
    });
});

test("F-01: an explicitly missing CHROME_PATH never falls back", () => {
  assert.throws(
    () => chromePath({ CHROME_PATH: "/nonexistent" }, (path) => path === "/system/chrome"),
    /CHROME_PATH.*\/nonexistent/,
  );
});

test("F-01: an explicitly missing PUPPETEER_EXECUTABLE_PATH never falls back", () => {
  assert.throws(
    () => chromePath({ PUPPETEER_EXECUTABLE_PATH: "/missing-puppeteer" }, (path) => path === "/system/chrome"),
    /PUPPETEER_EXECUTABLE_PATH.*\/missing-puppeteer/,
  );
});

test("F-01: fallback is used only when neither override is set", () => {
  assert.equal(chromePath({}, (path) => path === "/usr/bin/chromium"), "/usr/bin/chromium");
  assert.equal(
    chromePath({ CHROME_PATH: "/custom/chrome", PUPPETEER_EXECUTABLE_PATH: "/other" }, () => true),
    "/custom/chrome",
  );
});

test("F-MED-2/F-MED-3: B4 flags are derived from a real terminal exit and never-ready observations", () => {
  // Given the product's observed terminal state, when evidence is derived, then every claim points back to raw observations.
  const observation = { terminal_event: "exit", exit_code: 1, signal: null,
    health_poll_count: 612, health_responses: [], observation_window_ms: 75000 };
  const claims = deriveB4Claims(observation, null, "password authentication failed for user \"lt_e2e_br_app\"");
  assert.deepEqual(claims, {
    process_exited: true, terminal_exit_observed: true, startup_ready: false, never_ready: true,
    observation_window_timeout: false, request_explicit_error: false, explicit_role_or_permission_error: true,
    hard_failure: true, silent_degradation: false,
  });
  assert.equal(B4_EXIT_STARTUP_ERROR, 1);
  assert.ok(B4_OBSERVATION_WINDOW_MS >= 70000, "observation window must cover the product's roughly 60 second retry budget");
});

test("F-MED-2: a truncated observation window is not promoted to a terminal exit or hard failure", () => {
  const observation = { terminal_event: "window_timeout", exit_code: null, signal: null,
    health_poll_count: 150, health_responses: [], observation_window_ms: 75000 };
  const claims = deriveB4Claims(observation, null, "password authentication failed");
  assert.equal(claims.process_exited, false);
  assert.equal(claims.terminal_exit_observed, false);
  assert.equal(claims.observation_window_timeout, true);
  assert.equal(claims.hard_failure, false);
});

test("F-MED-3: a ready server with a successful request is measured as silent degradation", () => {
  const observation = { terminal_event: "ready", exit_code: null, signal: null,
    health_poll_count: 1, health_responses: [{ status: 200 }], observation_window_ms: 75000 };
  const claims = deriveB4Claims(observation, { status: 200, body: "{}" }, "server started");
  assert.equal(claims.startup_ready, true);
  assert.equal(claims.silent_degradation, true);
  assert.equal(claims.hard_failure, false);
});

test("F-LOW-2: generic database connectivity text does not satisfy the narrowed role/permission matcher", () => {
  const observation = { terminal_event: "exit", exit_code: 1, signal: null,
    health_poll_count: 10, health_responses: [], observation_window_ms: 75000 };
  const claims = deriveB4Claims(observation, null, "database connection failed");
  assert.equal(claims.explicit_role_or_permission_error, false);
  assert.equal(claims.hard_failure, false);
});

test("F-LOW-2: an explicit permission failure from the first request is a measured hard-failure branch", () => {
  const observation = { terminal_event: "ready", exit_code: null, signal: null,
    health_poll_count: 1, health_responses: [{ status: 200 }], observation_window_ms: 75000 };
  const claims = deriveB4Claims(observation, { status: 500, body: "internal error" },
    "ERROR: permission denied for table users");
  assert.equal(claims.request_explicit_error, true);
  assert.equal(claims.hard_failure, true);
  assert.equal(claims.silent_degradation, false);
});

test("F-02: a deliberately live detached process is detected and then reaped", async () => {
  const child = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { detached: true, stdio: "ignore" });
  try {
    const residuals = findResidualProcesses([{ name: "fixture", pid: child.pid, pgid: child.pid }]);
    assert.ok(residuals.some((process) => process.pid === child.pid), "live fixture must be detected");
  } finally {
    process.kill(-child.pid, "SIGKILL");
    await new Promise((resolve) => child.once("exit", resolve));
  }
  assert.deepEqual(findResidualProcesses([{ name: "fixture", pid: child.pid, pgid: child.pid }]), []);
});

test("F-02: a listening port is occupied and becomes free after close", async () => {
  const server = createServer();
  await new Promise((resolve, reject) => server.once("error", reject).listen(0, "127.0.0.1", resolve));
  const port = server.address().port;
  assert.equal((await scanPorts([port]))[0].status, "occupied");
  await new Promise((resolve) => server.close(resolve));
  assert.equal((await scanPorts([port]))[0].status, "free");
});

test("F-03: the misleading E2E_FORCE_DB_NAME dead code stays removed", () => {
  const runner = readFileSync(new URL("./run.mjs", import.meta.url), "utf8");
  assert.ok(!runner.includes("E2E_FORCE_DB_NAME"), "generated one-time DB names need no dead override guard");
});

test("F-04: paper dimensions come from physical mm, not from the measured PDF", () => {
  assert.deepEqual(paperExpectation("58mm"), { widthPt: 58 * 72 / 25.4, heightPt: 320 * 72 / 25.4 });
  assert.deepEqual(paperExpectation("80mm"), { widthPt: 80 * 72 / 25.4, heightPt: 320 * 72 / 25.4 });
  assert.deepEqual(paperExpectation("A4"), { widthPt: 210 * 72 / 25.4, heightPt: 297 * 72 / 25.4 });
  assert.throws(() => paperExpectation("letter"), /unsupported paper/);
});

test("F-06: secret keywords use identifier boundaries and exact values stay nameless", () => {
  const clean = scanSensitiveText("A tokenizer plugin is registered", [{ source: "fixture", value: "abcdef123456" }]);
  assert.deepEqual(clean.keywordHits, []);
  assert.deepEqual(clean.exactHits, []);
  const dirty = scanSensitiveText(
    "password_hash argon2 Bearer refresh private_key hash secret token_hash abcdef123456",
    [{ source: "fixture credential", value: "abcdef123456" }],
  );
  for (const keyword of ["password_hash", "argon2", "bearer", "refresh", "private_key", "hash", "secret", "token_hash"]) {
    assert.ok(dirty.keywordHits.includes(keyword), `missing keyword ${keyword}`);
  }
  assert.deepEqual(dirty.exactHits, ["fixture credential"]);
});

test("F-07: ps lstart rows retain their timestamp and full Chrome command", () => {
  // Given a real macOS ps row shape, when parsed, then weekday is not mistaken for a capture group.
  const [row] = parseProcessTable(" 4187  1 Wed Dec 30 00:58:49 2026     /Applications/Google Chrome.app/Contents/MacOS/Google Chrome --headless=new --user-data-dir=/tmp/e2e/browser about:blank\n");
  assert.equal(row.pid, 4187);
  assert.equal(row.ppid, 1);
  assert.equal(row.startedAt, new Date(2026, 11, 30, 0, 58, 49).getTime());
  assert.match(row.command, /--headless=new --user-data-dir=\/tmp\/e2e\/browser/);
});

test("F-07: orphan detection is limited to this run's headless Chrome profile and start time", () => {
  // Given a run whose wall-clock start has sub-second precision.
  const startedAt = Date.UTC(2026, 11, 30, 1, 2, 3, 500);
  const profileRoot = "/tmp/e2e-profiles/run-current";
  const validCommand = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --headless=new --user-data-dir=/tmp/e2e-profiles/run-current/browser about:blank";
  const row = (overrides = {}) => ({ pid: 101, ppid: 1, startedAt: startedAt - 500, command: validCommand, ...overrides });

  // When the process table contains lookalikes as well as one current-run orphan.
  const found = findOrphanedChromes({ profileRoot, startedAt, inspectProcesses: () => [
    row(),
    row({ pid: 102, command: "/usr/bin/chromium --headless --user-data-dir=/tmp/e2e-profiles/run-other/browser" }),
    row({ pid: 103, command: "/usr/bin/chromium --headless --user-data-dir=/tmp/e2e-profiles/run-current-evil/browser" }),
    row({ pid: 104, ppid: 42 }),
    row({ pid: 105, startedAt: startedAt - 1500 }),
    row({ pid: 106, command: validCommand.replace("--headless=new ", "") }),
    row({ pid: 107, command: `/bin/bash -c echo ${validCommand}` }),
  ] });

  // Then only the exact run-scoped orphan is returned; ps's one-second precision is handled explicitly.
  assert.deepEqual(found.map(({ pid }) => pid), [101]);
});

test("F-07: orphan reaping kills only detected PIDs and reports measured counts", async () => {
  // Given one matching orphan and one unrelated pre-existing Chrome.
  const startedAt = Date.UTC(2026, 11, 30, 1, 2, 3);
  const orphan = { pid: 201, ppid: 1, startedAt,
    command: "/usr/bin/chromium --headless=new --user-data-dir=/tmp/e2e-profiles/run-current/injected" };
  const unrelated = { pid: 202, ppid: 1, startedAt,
    command: "/usr/bin/chromium --headless=new --user-data-dir=/tmp/puppeteer_dev_chrome_profile-other" };
  let scan = 0;
  const killed = [];

  // When the orphan is reaped and the next process-table scan is clean.
  const result = await reapOrphanedChromes({
    profileRoot: "/tmp/e2e-profiles/run-current", startedAt,
    inspectProcesses: () => scan++ === 0 ? [orphan, unrelated] : [],
    kill: (pid, signal) => killed.push({ pid, signal }),
    wait: async () => {},
  });

  // Then detection, kill and remaining counts are real, and the unrelated PID was never signalled.
  assert.deepEqual(killed, [{ pid: 201, signal: "SIGKILL" }]);
  assert.equal(result.orphans, 1);
  assert.equal(result.killed, 1);
  assert.equal(result.remaining, 0);
});

test("F-07: a clean orphan scan performs no kill and returns numeric zeroes", async () => {
  // Given no matching processes, when cleanup runs, then it is a measured no-op.
  const result = await reapOrphanedChromes({
    profileRoot: "/tmp/e2e-profiles/run-current", startedAt: Date.now(),
    inspectProcesses: () => [], kill: () => assert.fail("clean scan must not kill"), wait: async () => {},
  });
  assert.deepEqual({ orphans: result.orphans, killed: result.killed, remaining: result.remaining },
    { orphans: 0, killed: 0, remaining: 0 });
});
