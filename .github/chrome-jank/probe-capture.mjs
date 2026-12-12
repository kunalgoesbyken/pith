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
    response.end(`<title>capture</title><body style="margin:0"><div style="padding:20px"><input id=i style="width:300px;height:30px"><br><br><textarea id=t style="width:300px;height:60px"></textarea><br><br><button id=b style="width:200px;height:40px">button</button><br><br><a id=a href="#x" style="display:inline-block;width:200px;height:30px">link</a><br><br><p id=p style="width:300px;height:40px">some text</p><div id=e contenteditable style="width:300px;height:40px;border:1px solid"></div><div id=v style="width:300px;height:80px;background:#ccc"></div></div>`);
  })
  .listen(0, "127.0.0.1");
await new Promise((resolve) => server.once("listening", resolve));
const url = `http://127.0.0.1:${server.address().port}/`;
const port = 9336;
const profile = fs.mkdtempSync(path.join(os.tmpdir(), "cap-"));
const browser = spawn(chrome, [`--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "--no-first-run", "--window-position=0,0", "--window-size=1000,800", url], { stdio: "ignore" });
const logger = spawn("powershell", ["-NoProfile", "-File", path.join(here, "capture-log.ps1")], { stdio: ["ignore", "pipe", "ignore"] });
let label = "start";
const lines = [];
let buffer = "";
logger.stdout.on("data", (chunk) => {
  buffer += chunk;
  const parts = buffer.split("\n");
  buffer = parts.pop();
  for (const line of parts) lines.push(`${label}: ${line.trim()}`);
});
async function json(u) {
  for (let i = 0; i < 100; i++) {
    try {
      return await (await fetch(u)).json();
    } catch {
      await sleep(200);
    }
  }
}
const list = await json(`http://127.0.0.1:${port}/json/list`);
const page = list.find((t) => t.type === "page" && t.url.startsWith("http://127.0.0.1"));
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve) => (socket.onopen = resolve));
let id = 1;
const waiting = new Map();
socket.onmessage = (event) => {
  const message = JSON.parse(event.data);
  waiting.get(message.id)?.(message);
};
const send = (method, params = {}) =>
  new Promise((resolve) => {
    const n = id++;
    waiting.set(n, resolve);
    socket.send(JSON.stringify({ id: n, method, params }));
  });
await send("Page.bringToFront");
await sleep(3000);
for (const name of ["i", "t", "b", "a", "p", "e", "v"]) {
  const res = await send("Runtime.evaluate", {
    expression: `(() => { const r = document.getElementById('${name}').getBoundingClientRect(); return JSON.stringify({ x: window.screenX + r.left + r.width / 2, y: window.screenY + (window.outerHeight - window.innerHeight) + r.top + r.height / 2, dpr: devicePixelRatio }); })()`,
    returnByValue: true,
  });
  const at = JSON.parse(res.result.result.value);
  label = `click-${name}`;
  execFileSync("powershell", ["-NoProfile", "-File", path.join(here, "click.ps1"), String(Math.round(at.x * at.dpr)), String(Math.round(at.y * at.dpr))], { encoding: "utf8" });
  await sleep(1200);
}
label = "wheel";
await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: 300, y: 300, deltaX: 0, deltaY: 200 });
await sleep(1000);
console.log(lines.join("\n"));
logger.kill();
await send("Browser.close");
browser.kill();
server.close();
process.exit(0);
