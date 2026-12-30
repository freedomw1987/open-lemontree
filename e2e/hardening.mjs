import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createConnection } from "node:net";

const eeBinaryMarker = "crates/lt-enterprise/src/ee/audit.rs";
const eeBuildCommand = "cargo build -p lt-api --bin lt-server --features ee";

export function assertEeServerBinary(serverBin, { readFile = readFileSync } = {}) {
  let binary;
  try { binary = readFile(serverBin); }
  catch (error) {
    throw new Error(`E2E_EE_BINARY_REQUIRED: cannot read ${serverBin}; run ${eeBuildCommand} (${error.message})`);
  }
  if (!binary.includes(Buffer.from(eeBinaryMarker))) {
    throw new Error(`E2E_EE_BINARY_REQUIRED: ${serverBin} is a CE build or lacks the EE-only audit implementation; cargo test --workspace can overwrite target/debug/lt-server with CE. Run ${eeBuildCommand} and rerun E2E; refusing to start a non-EE server.`);
  }
  return { path: serverBin, eeMarker: eeBinaryMarker };
}

export const B4_EXIT_STARTUP_ERROR = 1;
export const B4_OBSERVATION_WINDOW_MS = 75000;

export function hasExplicitRoleOrPermissionError(text) {
  return /password authentication failed|permission denied|\b42501\b|\brole\b[^.\n]*\bdoes not exist\b/i.test(String(text ?? ""));
}

export function deriveB4Claims(observation, request, logTail) {
  const healthResponses = observation.health_responses ?? [];
  const processExited = observation.terminal_event === "exit";
  const terminalExitObserved = processExited && observation.exit_code === B4_EXIT_STARTUP_ERROR;
  const startupReady = healthResponses.some(({ status }) => status < 500);
  const neverReady = Number(observation.health_poll_count) > 0 && !startupReady;
  const explicitRoleOrPermissionError = hasExplicitRoleOrPermissionError(
    `${logTail ?? ""} ${request?.body ?? ""}`,
  );
  const requestExplicitError = Boolean(request?.transport_error) || Boolean(
    request?.status >= 500 && explicitRoleOrPermissionError,
  );
  const silentDegradation = startupReady && Boolean(request) && request.status < 500;
  const hardFailure = explicitRoleOrPermissionError && !silentDegradation &&
    ((terminalExitObserved && neverReady) || requestExplicitError);
  return {
    process_exited: processExited,
    terminal_exit_observed: terminalExitObserved,
    startup_ready: startupReady,
    never_ready: neverReady,
    observation_window_timeout: observation.terminal_event === "window_timeout",
    request_explicit_error: requestExplicitError,
    explicit_role_or_permission_error: explicitRoleOrPermissionError,
    hard_failure: hardFailure,
    silent_degradation: silentDegradation,
  };
}

const systemChromeCandidates = [
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
];

export function chromePath(env = process.env, exists = existsSync) {
  const override = ["CHROME_PATH", "PUPPETEER_EXECUTABLE_PATH"]
    .map((name) => ({ name, path: env[name] }))
    .find(({ path }) => Boolean(path));
  if (override) {
    if (!exists(override.path)) {
      throw new Error(`E2E_FATAL: ${override.name} points to a missing Chrome/Chromium executable: ${override.path}; explicit overrides never fall back`);
    }
    return override.path;
  }
  const executable = systemChromeCandidates.find(exists);
  if (!executable) {
    throw new Error("E2E_FATAL: Chrome/Chromium not found. Set CHROME_PATH or PUPPETEER_EXECUTABLE_PATH. Never silently skip E2E.");
  }
  return executable;
}

export function paperExpectation(paper) {
  const millimetres = { "58mm": [58, 320], "80mm": [80, 320], A4: [210, 297] }[paper];
  if (!millimetres) throw new Error(`unsupported paper ${paper}`);
  return { widthPt: millimetres[0] * 72 / 25.4, heightPt: millimetres[1] * 72 / 25.4 };
}

export function parseProcessTable(stdout) {
  const months = { Jan: 0, Feb: 1, Mar: 2, Apr: 3, May: 4, Jun: 5, Jul: 6, Aug: 7, Sep: 8, Oct: 9, Nov: 10, Dec: 11 };
  return stdout.split("\n").flatMap((line) => {
    const match = line.trim().match(/^(\d+)\s+(\d+)\s+\w{3}\s+(\w{3})\s+(\d{1,2})\s+(\d{2}):(\d{2}):(\d{2})\s+(\d{4})\s+(.*)$/);
    if (!match || months[match[3]] === undefined) return [];
    const [, pid, ppid, month, day, hour, minute, second, year, command] = match;
    const startedAt = new Date(Number(year), months[month], Number(day), Number(hour), Number(minute), Number(second)).getTime();
    return [{ pid: Number(pid), ppid: Number(ppid), startedAt, command }];
  });
}

function inspectProcessTable() {
  const result = spawnSync("ps", ["-axo", "pid=,ppid=,lstart=,args="], { encoding: "utf8", maxBuffer: 4 * 1024 * 1024 });
  if (result.error) throw new Error(`cannot inspect orphaned Chrome processes: ${result.error.message}`);
  if (result.status !== 0) throw new Error(`ps orphan inspection failed: ${result.stderr.trim()}`);
  return parseProcessTable(result.stdout);
}

function usesRunProfile(command, profileRoot) {
  const marker = `--user-data-dir=${profileRoot}`;
  const index = command.indexOf(marker);
  if (index < 0 || (index > 0 && !/\s/.test(command[index - 1]))) return false;
  const next = command[index + marker.length];
  return next === undefined || next === "/" || /\s/.test(next);
}

export function findOrphanedChromes({ profileRoot, startedAt, inspectProcesses = inspectProcessTable }) {
  if (!profileRoot || !Number.isFinite(startedAt)) throw new Error("orphan inspection requires a profile root and run start time");
  // ps lstart has one-second precision: include the run's starting second, never an earlier second.
  const startFloor = Math.floor(startedAt / 1000) * 1000;
  const chromeExecutable = /^(?:\/Applications\/Google Chrome\.app\/Contents\/MacOS\/Google Chrome|\/Applications\/Chromium\.app\/Contents\/MacOS\/Chromium|(?:\/\S+\/)*(?:Google Chrome(?! Helper)|Chromium|chrome|chromium|chrome-headless-shell))(?:\s|$)/;
  const headless = /(?:^|\s)--headless(?:=|\s|$)/;
  return inspectProcesses().filter((row) => row.ppid === 1 && Number.isFinite(row.startedAt) &&
    row.startedAt >= startFloor && chromeExecutable.test(row.command) && headless.test(row.command) &&
    usesRunProfile(row.command, profileRoot));
}

export async function reapOrphanedChromes({ profileRoot, startedAt, inspectProcesses = inspectProcessTable,
  kill = process.kill, wait = (ms) => new Promise((resolveWait) => setTimeout(resolveWait, ms)), timeoutMs = 5000 }) {
  const detected = findOrphanedChromes({ profileRoot, startedAt, inspectProcesses });
  const killFailures = [];
  let killed = 0;
  for (const orphan of detected) {
    try { kill(orphan.pid, "SIGKILL"); killed += 1; }
    catch (error) { if (error.code !== "ESRCH") killFailures.push({ pid: orphan.pid, message: error.message }); }
  }
  let remainingRows = detected.length ? findOrphanedChromes({ profileRoot, startedAt, inspectProcesses }) : [];
  const deadline = Date.now() + timeoutMs;
  while (remainingRows.length && Date.now() < deadline) {
    await wait(100);
    remainingRows = findOrphanedChromes({ profileRoot, startedAt, inspectProcesses });
  }
  return { orphans: detected.length, killed, remaining: remainingRows.length, remainingPids: remainingRows.map(({ pid }) => pid), killFailures,
    detectedPids: detected.map(({ pid }) => pid) };
}

export function findResidualProcesses(records) {
  const tracked = records.filter(({ pid }) => Number.isInteger(pid) && pid > 0);
  if (!tracked.length) return [];
  const result = spawnSync("ps", ["-axo", "pid=,ppid=,pgid=,args="], { encoding: "utf8", maxBuffer: 4 * 1024 * 1024 });
  if (result.error) throw new Error(`cannot inspect residual processes: ${result.error.message}`);
  if (result.status !== 0) throw new Error(`ps residual inspection failed: ${result.stderr.trim()}`);
  const rows = result.stdout.split("\n").flatMap((line) => {
    const match = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/);
    return match ? [{ pid: Number(match[1]), ppid: Number(match[2]), pgid: Number(match[3]), command: match[4] }] : [];
  });
  const trackedPids = new Set(tracked.map(({ pid }) => pid));
  let grew = true;
  while (grew) {
    grew = false;
    for (const row of rows) {
      if (!trackedPids.has(row.pid) && trackedPids.has(row.ppid)) {
        trackedPids.add(row.pid);
        grew = true;
      }
    }
  }
  return rows.filter((row) => !row.command.includes("<defunct>") && tracked.some((record) =>
    row.pid === record.pid || trackedPids.has(row.pid) || (record.pgid && row.pgid === record.pgid)));
}

function scanPort(port) {
  return new Promise((resolve) => {
    const socket = createConnection({ host: "127.0.0.1", port });
    let settled = false;
    const finish = (status) => {
      if (settled) return;
      settled = true;
      socket.destroy();
      resolve({ port, status });
    };
    socket.setTimeout(500);
    socket.once("connect", () => finish("occupied"));
    socket.once("timeout", () => finish("unknown"));
    socket.once("error", (error) => finish(error.code === "ECONNREFUSED" ? "free" : "unknown"));
  });
}

export async function scanPorts(ports) {
  return Promise.all([...new Set(ports)].map(scanPort));
}

export const sensitiveKeywords = [
  "password_hash", "token_hash", "api_key_hash", "hmac_secret", "private_key",
  "access_token", "refresh_token", "argon2", "bearer", "hash", "secret", "token", "refresh",
];
const sensitiveKeywordSql = sensitiveKeywords.join("|");
export const sensitiveKeywordRegex = `(^|[^a-z0-9_])(${sensitiveKeywordSql})([^a-z0-9_]|$)`;

export function scanSensitiveText(text, exactCandidates = []) {
  const keywordHits = sensitiveKeywords.filter((keyword) =>
    new RegExp(`(^|[^a-z0-9_])(${keyword})([^a-z0-9_]|$)`, "i").test(text));
  const exactHits = [...new Set(exactCandidates
    .filter(({ value }) => typeof value === "string" && value.length >= 8 && text.includes(value))
    .map(({ source }) => source))];
  return { keywordHits, exactHits };
}
