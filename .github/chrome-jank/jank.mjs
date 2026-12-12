import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const options = Object.fromEntries(
  process.argv.slice(2).map((arg) => {
    const [key, ...value] = arg.replace(/^--/, "").split("=");
    return [key, value.join("=") || "true"];
  }),
);
const chrome = options.chrome ?? "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const seconds = Number(options.seconds ?? 20);
const rounds = Number(options.rounds ?? 2);
const variants = (options.pith ?? "")
  .split(";")
  .filter(Boolean)
  .map((entry) => {
    const [label, exe] = entry.split("=");
    return { label, exe };
  });
const only = options.only && options.only !== "true" ? options.only.split(",") : null;
const extra = options.config === "true" ? "" : (options.config ?? "");
const out = options.out ?? "jank.json";
const debugPort = 9333;
const fakeServerPort = 18080;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let served = 0;
const fakeServer = http
  .createServer((request, response) => {
    served++;
    request.resume();
    response.writeHead(200, { "content-type": "application/json" });
    response.end("{}");
  })
  .listen(fakeServerPort, "127.0.0.1");

const pageServer = http
  .createServer((request, response) => {
    response.writeHead(200, { "content-type": "text/html" });
    response.end(fs.readFileSync(path.join(here, "page.html")));
  })
  .listen(0, "127.0.0.1");
await new Promise((resolve) => pageServer.once("listening", resolve));
const pageUrl = `http://127.0.0.1:${pageServer.address().port}/`;

class Cdp {
  constructor(url) {
    this.next = 1;
    this.waiting = new Map();
    this.socket = new WebSocket(url);
    this.ready = new Promise((resolve, reject) => {
      this.socket.onopen = resolve;
      this.socket.onerror = reject;
    });
    this.socket.onmessage = (event) => {
      const message = JSON.parse(event.data);
      const entry = this.waiting.get(message.id);
      if (entry) {
        this.waiting.delete(message.id);
        entry(message);
      }
    };
  }

  send(method, params = {}) {
    const id = this.next++;
    return new Promise((resolve) => {
      this.waiting.set(id, resolve);
      this.socket.send(JSON.stringify({ id, method, params }));
    });
  }

  close() {
    this.socket.close();
  }
}

async function getJson(url) {
  for (let attempt = 0; attempt < 100; attempt++) {
    try {
      const response = await fetch(url);
      return await response.json();
    } catch {
      await sleep(200);
    }
  }
  throw new Error(`no answer from ${url}`);
}

function stats(values) {
  if (!values.length) return { n: 0 };
  const sorted = [...values].sort((a, b) => a - b);
  const at = (q) => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
  const over = (limit) => values.filter((value) => value > limit).length;
  return {
    n: values.length,
    p50: +at(0.5).toFixed(2),
    p95: +at(0.95).toFixed(2),
    p99: +at(0.99).toFixed(2),
    max: +sorted[sorted.length - 1].toFixed(2),
    over33: over(33),
    over50: over(50),
    over100: over(100),
  };
}

function startPith(variant, workdir) {
  const folder = path.join(workdir, "pith");
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(path.join(folder, "data"), { recursive: true });
  fs.copyFileSync(variant.exe, path.join(folder, "pith.exe"));
  fs.writeFileSync(path.join(folder, "data", "onboarded"), "");
  fs.writeFileSync(
    path.join(folder, "data", "config.toml"),
    `remote_url = "http://127.0.0.1:${fakeServerPort}"\nremote_model = "x"\ncheck_updates = false\n${extra.replaceAll("\\n", "\n")}\n`,
  );
  const child = spawn(path.join(folder, "pith.exe"), ["--background"], { stdio: "ignore" });
  return { child, log: path.join(folder, "data", "pith.log") };
}

function sendKeys(keys) {
  execFileSync(
    "powershell",
    ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('${keys}')`],
    { encoding: "utf8" },
  );
}

const CPU_SCRIPT = `
$out = @{}
foreach ($p in Get-CimInstance Win32_Process -Filter "Name='chrome.exe'") {
  $role = if ($p.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'browser' }
  $cpu = (Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue).CPU
  if ($cpu) { $out[$role] = [double]$out[$role] + $cpu }
}
$out | ConvertTo-Json -Compress
`;

function chromeCpu() {
  const text = execFileSync("powershell", ["-NoProfile", "-Command", CPU_SCRIPT], { encoding: "utf8" });
  return JSON.parse(text);
}

function cpuShare(before, after, seconds) {
  const share = {};
  for (const role of Object.keys(after)) {
    share[role] = +((((after[role] ?? 0) - (before[role] ?? 0)) / seconds) * 100).toFixed(1);
  }
  return share;
}

async function readAccessibility(root) {
  const created = await root.send("Target.createTarget", { url: "chrome://accessibility" });
  const targets = await getJson(`http://127.0.0.1:${debugPort}/json/list`);
  const target = targets.find((entry) => entry.id === created.result.targetId);
  const view = new Cdp(target.webSocketDebuggerUrl);
  await view.ready;
  await sleep(1500);
  const read = await view.send("Runtime.evaluate", {
    expression: `JSON.stringify([...document.querySelectorAll("input[type=checkbox]")].map((box) => (box.id || box.name || box.className) + ":" + box.checked).concat([document.body.innerText.slice(0, 400)]))`,
    returnByValue: true,
  });
  view.close();
  return read.result.result.value;
}

async function runScenario(scenario) {
  const workdir = fs.mkdtempSync(path.join(os.tmpdir(), "jank-"));
  const profile = path.join(workdir, "profile");
  const browser = spawn(
    chrome,
    [
      `--remote-debugging-port=${debugPort}`,
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--window-position=0,0",
      "--window-size=1200,800",
      ...(scenario.chromeArgs ?? []),
      pageUrl + (scenario.churn ? "?churn=1" : ""),
    ],
    { stdio: "ignore" },
  );
  let pith = null;
  let hooker = null;
  try {
    const targets = await getJson(`http://127.0.0.1:${debugPort}/json/list`);
    let page = targets.find((target) => target.type === "page" && target.url.startsWith("http://127.0.0.1"));
    for (let attempt = 0; !page && attempt < 50; attempt++) {
      await sleep(200);
      page = (await getJson(`http://127.0.0.1:${debugPort}/json/list`)).find(
        (target) => target.type === "page" && target.url.startsWith("http://127.0.0.1"),
      );
    }
    const version = await getJson(`http://127.0.0.1:${debugPort}/json/version`);
    const tab = new Cdp(page.webSocketDebuggerUrl);
    const root = new Cdp(version.webSocketDebuggerUrl);
    await Promise.all([tab.ready, root.ready]);
    await tab.send("Page.enable");
    await tab.send("Page.bringToFront");
    await sleep(2000);
    if (scenario.variant) {
      pith = startPith(scenario.variant, workdir);
      await sleep(4000);
      await tab.send("Page.bringToFront");
    }
    served = 0;
    if (scenario.hookOnly) {
      hooker = spawn("powershell", ["-NoProfile", "-File", path.join(here, "hook-only.ps1")], { stdio: "ignore" });
      await sleep(4000);
    }
    if (scenario.field) {
      await tab.send("Runtime.evaluate", { expression: "document.getElementById('note').focus()" });
      await sleep(1000);
      sendKeys("Hello team, thanks for the update on ");
      await sleep(4000);
    }
    if (scenario.omnibox) {
      sendKeys("^l");
      await sleep(1000);
      sendKeys("how to");
      await sleep(3000);
    }
    const requested = served;
    await sleep(3000);
    await tab.send("Runtime.evaluate", { expression: "window.__take()" });

    const cpuBefore = chromeCpu();
    const pings = [];
    let running = true;
    const pinger = (async () => {
      while (running) {
        const started = performance.now();
        await root.send("Browser.getVersion");
        pings.push(performance.now() - started);
        await sleep(10);
      }
    })();
    const scroller = (async () => {
      let direction = 1;
      for (let step = 0; running; step++) {
        if (scenario.scroll) {
          if (step % 300 === 0) direction = -direction;
          await tab.send("Input.dispatchMouseEvent", {
            type: "mouseWheel",
            x: 600,
            y: 400,
            deltaX: 0,
            deltaY: 120 * direction,
          });
        }
        await sleep(16);
      }
    })();
    await sleep(seconds * 1000);
    running = false;
    const cpuAfter = chromeCpu();
    await Promise.all([pinger, scroller]);
    const taken = await tab.send("Runtime.evaluate", {
      expression: "JSON.stringify(window.__take())",
      returnByValue: true,
    });
    const data = JSON.parse(taken.result.result.value);
    const result = {
      name: scenario.name,
      frame: stats(data.frames),
      ui_ping: stats(pings),
      long_tasks: stats(data.slow),
      chrome_cpu_percent: cpuShare(cpuBefore, cpuAfter, seconds),
    };
    if (pith) {
      result.pith_log_tail = fs.existsSync(pith.log)
        ? fs.readFileSync(pith.log, "utf8").split("\n").slice(-12)
        : [];
    }
    result.completion_requests_after_typing = requested;
    result.accessibility = await readAccessibility(root);
    if (pith) {
      pith.child.kill();
      await sleep(8000);
      result.accessibility_after_quit = await readAccessibility(root);
      await sleep(30000);
      result.accessibility_30s_after_quit = await readAccessibility(root);
    }
    await root.send("Browser.close");
    return result;
  } finally {
    if (pith) pith.child.kill();
    if (hooker) hooker.kill();
    browser.kill();
    await sleep(1500);
    fs.rmSync(workdir, { recursive: true, force: true });
  }
}

const forced = ["--force-renderer-accessibility"];
const blocked = ["--disable-renderer-accessibility"];
const scenarios = [{ name: "pith-off", variant: null, field: false, scroll: true }];
for (const variant of variants) {
  scenarios.push({ name: `${variant.label}:scroll`, variant, field: false, scroll: true });
  scenarios.push({ name: `${variant.label}:idle`, variant, field: false, scroll: false });
  scenarios.push({ name: `${variant.label}:field`, variant, field: true, scroll: true });
  scenarios.push({ name: `${variant.label}:omnibox`, variant, field: false, omnibox: true, scroll: true });
  scenarios.push({ name: `${variant.label}:scroll-a11y-blocked`, variant, field: false, scroll: true, chromeArgs: blocked });
  scenarios.push({ name: `${variant.label}:scroll-a11y-forced`, variant, field: false, scroll: true, chromeArgs: forced });
}
scenarios.push({ name: "omnibox-pith-off", variant: null, field: false, omnibox: true, scroll: true });
scenarios.push({ name: "field-pith-off", variant: null, field: true, scroll: true });
scenarios.push({ name: "forced-a11y-no-pith", variant: null, field: false, scroll: true, chromeArgs: forced });
scenarios.push({ name: "forced-a11y-hooks-only", variant: null, field: false, scroll: true, chromeArgs: forced, hookOnly: true });
scenarios.push({ name: "hooks-only", variant: null, field: false, scroll: true, hookOnly: true });
for (const variant of variants) {
  scenarios.push({ name: `${variant.label}:churn`, variant, field: false, scroll: false, churn: true });
}
scenarios.push({ name: "churn-pith-off", variant: null, field: false, scroll: false, churn: true });
scenarios.push({ name: "churn-forced-a11y", variant: null, field: false, scroll: false, churn: true, chromeArgs: forced });
scenarios.push({ name: "churn-forced-a11y-hooks-only", variant: null, field: false, scroll: false, churn: true, chromeArgs: forced, hookOnly: true });

const results = [];
for (let round = 1; round <= rounds; round++) {
  for (const scenario of scenarios) {
    if (only && !only.some((name) => scenario.name.includes(name))) continue;
    const result = await runScenario(scenario);
    result.round = round;
    results.push(result);
    console.log(JSON.stringify(result));
  }
}
fs.writeFileSync(out, JSON.stringify(results, null, 2));
const table = ["| scenario | round | frames | frame p95 ms | frame p99 ms | frame max ms | >50ms | >100ms | ui p50 | ui p99 | ui max | ui >50ms | ui >100ms | browser cpu % | renderer cpu % | gpu cpu % |", "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"];
for (const row of results) {
  table.push(
    `| ${row.name} | ${row.round} | ${row.frame.n} | ${row.frame.p95} | ${row.frame.p99} | ${row.frame.max} | ${row.frame.over50} | ${row.frame.over100} | ${row.ui_ping.p50} | ${row.ui_ping.p99} | ${row.ui_ping.max} | ${row.ui_ping.over50} | ${row.ui_ping.over100} | ${row.chrome_cpu_percent.browser} | ${row.chrome_cpu_percent.renderer} | ${row.chrome_cpu_percent.gpu} |`,
  );
}
const text = table.join("\n");
console.log(text);
if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, `\n${text}\n`);
fakeServer.close();
pageServer.close();
process.exit(0);
