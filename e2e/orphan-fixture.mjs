// Negative-test helper: detach a real headless Chrome, then exit so launchd adopts it (ppid=1).
import { spawn } from "node:child_process";

const [executablePath, userDataDir] = process.argv.slice(2);
if (!executablePath || !userDataDir) throw new Error("usage: node orphan-fixture.mjs <chrome> <profile-dir>");
const child = spawn(executablePath, [
  "--headless=new",
  "--no-sandbox",
  "--disable-setuid-sandbox",
  "--disable-dev-shm-usage",
  `--user-data-dir=${userDataDir}`,
  "about:blank",
], { detached: true, stdio: "ignore" });
child.once("error", (error) => { throw error; });
child.once("spawn", () => {
  process.stdout.write(`${child.pid}\n`);
  child.unref();
});
