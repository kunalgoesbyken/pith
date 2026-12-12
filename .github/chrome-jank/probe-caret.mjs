import { spawn } from "node:child_process";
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
    response.end(
      `<title>caret</title><input id=i><textarea id=t></textarea><div id=e contenteditable style="min-height:40px"></div><button id=b>b</button><p>text</p>`,
    );
  })
  .listen(0, "127.0.0.1");
await new Promise((resolve) => server.once("listening", resolve));
const url = `http://127.0.0.1:${server.address().port}/`;
const profile = fs.mkdtempSync(path.join(os.tmpdir(), "caret-"));
const browser = spawn(chrome, ["--remote-debugging-port=9334", `--user-data-dir=${profile}`, "--no-first-run", "--window-position=0,0", "--window-size=1000,700", url], { stdio: "ignore" });
const poller = spawn("powershell", ["-NoProfile", "-File", path.join(here, "poll-caret.ps1")], { stdio: ["ignore", "pipe", "ignore"] });
let state = "start";
const seen = new Map();
let buffer = "";
poller.stdout.on("data", (chunk) => {
  buffer += chunk;
  const lines = buffer.split("\n");
  buffer = lines.pop();
  for (const line of lines) {
    const key = `${state} => ${line.trim()}`;
    seen.set(key, (seen.get(key) ?? 0) + 1);
  }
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
const targets = await json("http://127.0.0.1:9334/json/list");
const page = targets.find((t) => t.type === "page" && t.url.startsWith("http://127.0.0.1"));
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
const run = (expression) => send("Runtime.evaluate", { expression });

await send("Page.bringToFront");
await sleep(3000);
const steps = [
  ["body", "document.activeElement && document.activeElement.blur()"],
  ["input-focused", "document.getElementById('i').focus()"],
  ["input-typed", null],
  ["textarea-focused", "document.getElementById('t').focus()"],
  ["contenteditable-focused", "document.getElementById('e').focus()"],
  ["button-focused", "document.getElementById('b').focus()"],
  ["body-again", "document.activeElement && document.activeElement.blur()"],
];
for (const [name, expression] of steps) {
  if (expression) await run(expression);
  else {
    await run("document.getElementById('i').focus()");
    await send("Input.insertText", { text: "hello" });
  }
  state = name;
  await sleep(2500);
}
for (const [key, count] of [...seen].sort()) console.log(`${count}\t${key}`);
poller.kill();
await send("Browser.close");
browser.kill();
server.close();
process.exit(0);
