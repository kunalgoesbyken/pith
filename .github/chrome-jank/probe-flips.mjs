import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const chrome = process.argv[2] ?? "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const server = http
  .createServer((request, response) => {
    response.writeHead(200, { "content-type": "text/html" });
    response.end(`<title>flips</title><input id=i><textarea id=t></textarea><button id=b>b</button><p>text</p>`);
  })
  .listen(0, "127.0.0.1");
await new Promise((resolve) => server.once("listening", resolve));
const url = `http://127.0.0.1:${server.address().port}/`;
const port = 9335;

async function json(u) {
  for (let i = 0; i < 100; i++) {
    try {
      return await (await fetch(u)).json();
    } catch {
      await sleep(200);
    }
  }
}

class Cdp {
  constructor(u) {
    this.id = 1;
    this.waiting = new Map();
    this.socket = new WebSocket(u);
    this.ready = new Promise((resolve) => (this.socket.onopen = resolve));
    this.socket.onmessage = (event) => {
      const message = JSON.parse(event.data);
      this.waiting.get(message.id)?.(message);
    };
  }
  send(method, params = {}) {
    const n = this.id++;
    return new Promise((resolve) => {
      this.waiting.set(n, resolve);
      this.socket.send(JSON.stringify({ id: n, method, params }));
    });
  }
}

async function modes(root) {
  const created = await root.send("Target.createTarget", { url: "chrome://accessibility" });
  const list = await json(`http://127.0.0.1:${port}/json/list`);
  const view = new Cdp(list.find((t) => t.id === created.result.targetId).webSocketDebuggerUrl);
  await view.ready;
  await sleep(1500);
  const read = await view.send("Runtime.evaluate", {
    expression: `JSON.stringify([...document.querySelectorAll("input[type=checkbox]")].filter((b) => b.checked).map((b) => b.id))`,
    returnByValue: true,
  });
  await root.send("Target.closeTarget", { targetId: created.result.targetId });
  return read.result.result.value;
}

const states = [
  ["body", "document.activeElement && document.activeElement.blur()"],
  ["button", "document.getElementById('b').focus()"],
  ["textarea", "document.getElementById('t').focus()"],
];
const steps = ["focused", "processid", "nativewindow", "framework", "haskeyboardfocus", "bounds", "controltype", "ispassword", "name", "textpattern", "valuepattern", "parent"];
const selected = process.argv[3] ? process.argv[3].split(",") : steps;
for (const [state, focus] of states) {
  for (const step of ["none", ...selected]) {
    const profile = fs.mkdtempSync(path.join(os.tmpdir(), "flip-"));
    const browser = spawn(chrome, [`--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "--no-first-run", "--window-position=0,0", "--window-size=1000,700", url], { stdio: "ignore" });
    try {
      const list = await json(`http://127.0.0.1:${port}/json/list`);
      const page = list.find((t) => t.type === "page" && t.url.startsWith("http://127.0.0.1"));
      const tab = new Cdp(page.webSocketDebuggerUrl);
      const root = new Cdp((await json(`http://127.0.0.1:${port}/json/version`)).webSocketDebuggerUrl);
      await Promise.all([tab.ready, root.ready]);
      await tab.send("Page.bringToFront");
      await sleep(2500);
      await tab.send("Runtime.evaluate", { expression: focus });
      await sleep(1000);
      if (step !== "none") {
        try {
          execFileSync("powershell", ["-NoProfile", "-File", path.join(here, "uia-step.ps1"), step], { encoding: "utf8", timeout: 60000 });
        } catch (error) {
          console.log(`  ${state}/${step} failed: ${String(error.message).slice(0, 100)}`);
        }
        await sleep(1500);
      }
      console.log(`${state}\t${step}\t${await modes(root)}`);
      await root.send("Browser.close");
    } finally {
      browser.kill();
      await sleep(1000);
      fs.rmSync(profile, { recursive: true, force: true });
    }
  }
}
server.close();
process.exit(0);
