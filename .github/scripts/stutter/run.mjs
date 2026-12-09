import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, mannWhitney, median } from './stats.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const plan = JSON.parse(fs.readFileSync(path.join(here, 'plan.json'), 'utf8'));
const env = process.env;

const cfg = {
  conds: (env.STUTTER_CONDS || plan.conds.join(',')).split(',').map((s) => s.trim()).filter(Boolean),
  rounds: Number(env.STUTTER_ROUNDS || plan.rounds),
  duration: Number(env.STUTTER_DURATION || plan.duration),
  warmup: Number(env.STUTTER_WARMUP || plan.warmup),
  seed: Number(env.STUTTER_SEED || Date.now() % 1_000_000_000),
  pithLimited: (env.STUTTER_PITH_LIMITED || String(plan.pithLimited)) === 'true',
  out: env.STUTTER_OUT || 'stutter-results',
  page: env.STUTTER_PAGE || plan.page || 'static',
  pith: env.PITH_EXE,
  launcher: env.LAUNCH_EXE,
  chrome: env.CHROME_EXE || 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  ffmpeg: env.FFMPEG || '',
  port: 9222,
  readyWait: 900_000,
};

const CONDS = {
  A: { about: 'Pith not running' },
  B: { about: 'Pith running, default config', pith: {} },
  C: { about: 'Pith not running, Chrome accessibility forced on', flags: ['--force-renderer-accessibility'] },
  D: { about: 'Pith not running, one UI Automation focus query', uia: true },
  B_nohooks: { about: 'Pith, WinEvent hooks not installed', pith: { PITH_X_NO_HOOKS: '1' } },
  B_nouia: { about: 'Pith, hooks on, reader never calls UIA', pith: { PITH_X_NO_UIA: '1' } },
  B_focus: { about: 'Pith, reader asks UIA only for the focused element', pith: { PITH_X_FOCUS_ONLY: '1' } },
  B_nopoll: { about: 'Pith, 250 ms poll does not poke the reader', pith: { PITH_X_NO_POLL: '1' } },
  B_pollact: { about: 'Pith, the 250 ms poll only nudges the reader like page activity (candidate fix)', pith: { PITH_X_POLL_AS_ACTIVITY: '1' } },
  B_notimers: { about: 'Pith, poll timer and glance thread off', pith: { PITH_X_NO_TIMERS: '1' } },
  B_nopoll_nohooks: { about: 'Pith, no poll poke and no hooks', pith: { PITH_X_NO_POLL: '1', PITH_X_NO_HOOKS: '1' } },
  B_recent: { about: 'Pith, Recent work and Memory on', pith: {}, config: 'recent_work = true\nlong_memory = true\n' },
};

const tools = path.join(here, 'tools.ps1');
const root = path.resolve(cfg.out);
const runsDir = path.join(root, 'runs');
fs.mkdirSync(runsDir, { recursive: true });
const localAppData = env.LOCALAPPDATA;
const pithLog = path.join(localAppData, 'Pith', 'data', 'pith.log');
const pithConfig = path.join(env.APPDATA, 'Pith', 'config', 'config.toml');

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const stamp = () => new Date().toISOString().slice(11, 19);
const say = (text) => console.log(`[${stamp()}] ${text}`);

function powershell(args) {
  const done = spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', tools, ...args], { encoding: 'utf8', timeout: 120_000 });
  if (done.status !== 0) throw new Error(`powershell ${args[1]} failed: ${done.stderr || done.stdout}`);
  const lines = done.stdout.trim().split(/\r?\n/);
  return JSON.parse(lines[lines.length - 1]);
}

function tool(action, ...extra) {
  try {
    return powershell(['-Action', action, ...extra]);
  } catch (error) {
    return { error: String(error.message).slice(0, 400), name: 'error', t: Date.now() };
  }
}

function launchLimited(exe, args, vars) {
  const done = spawnSync(cfg.launcher, [exe, ...args], { encoding: 'utf8', env: { ...process.env, ...vars }, timeout: 60_000 });
  if (done.status !== 0) throw new Error(`launcher failed (${done.status}): ${done.stderr || done.stdout}`);
  return Number(done.stdout.trim());
}

function alive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

function killTree(pid) {
  if (pid) spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
}

function readLog() {
  try {
    return fs.readFileSync(pithLog, 'utf8');
  } catch {
    return '';
  }
}

function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function shuffled(list, random) {
  const copy = [...list];
  for (let i = copy.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [copy[i], copy[j]] = [copy[j], copy[i]];
  }
  return copy;
}

class Cdp {
  constructor(url) {
    this.id = 0;
    this.pending = new Map();
    this.ws = new WebSocket(url);
    this.open = new Promise((resolve, reject) => {
      this.ws.onopen = resolve;
      this.ws.onerror = () => reject(new Error('devtools socket failed'));
    });
    this.ws.onmessage = (message) => {
      const data = JSON.parse(message.data);
      const waiting = data.id && this.pending.get(data.id);
      if (!waiting) return;
      this.pending.delete(data.id);
      if (data.error) waiting.reject(new Error(JSON.stringify(data.error)));
      else waiting.resolve(data.result);
    };
  }

  send(method, params = {}, sessionId, timeout = 30_000) {
    const id = ++this.id;
    const body = { id, method, params };
    if (sessionId) body.sessionId = sessionId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`timeout ${method}`));
      }, timeout);
      this.pending.set(id, {
        resolve: (value) => (clearTimeout(timer), resolve(value)),
        reject: (error) => (clearTimeout(timer), reject(error)),
      });
      this.ws.send(JSON.stringify(body));
    });
  }

  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

async function evaluate(cdp, session, expression) {
  const result = await cdp.send('Runtime.evaluate', { expression, returnByValue: true }, session);
  if (result.exceptionDetails) throw new Error(`page error: ${JSON.stringify(result.exceptionDetails).slice(0, 300)}`);
  return result.result.value;
}

const A11Y_KEYS = ['Native accessibility API', 'Web accessibility', 'Screen reader', 'HTML', 'Text metrics', 'Form controls', 'Label images', 'PDF'];

function parseA11y(text, boxes) {
  const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const nodes = lines.map((l) => /^Number of accessible nodes available.*?(\d+)\.$/.exec(l)).find(Boolean);
  const active = lines.find((l) => l.startsWith('Active assistive technology:'));
  const referenced = lines.map((l) => /^Number of accessible nodes referenced.*?(\d+)\.$/.exec(l)).find(Boolean);
  return {
    nodes: nodes ? Number(nodes[1]) : null,
    referenced: referenced ? Number(referenced[1]) : null,
    activeAT: active ? active.slice('Active assistive technology:'.length).trim() : null,
    boxes,
    lines: lines.slice(0, 60),
  };
}

const BOXES = `JSON.stringify([...document.querySelectorAll('input[type=checkbox],[role=checkbox],[aria-checked]')].map((e) => ({ id: e.id || '', checked: !!e.checked || e.getAttribute('aria-checked') === 'true', label: ((e.closest('label') || e.parentElement || e).innerText || '').split('\\n')[0].slice(0, 60) })))`;

async function readA11y(cdp, session) {
  let text = '';
  let boxes = [];
  for (let attempt = 0; attempt < 6; attempt++) {
    try {
      await cdp.send('Page.reload', {}, session);
      await sleep(1500 + attempt * 500);
      text = await evaluate(cdp, session, 'document.body ? document.body.innerText : ""');
      boxes = JSON.parse(await evaluate(cdp, session, BOXES));
      if (text && text.length > 40) break;
    } catch (error) {
      text = `error: ${error.message}`;
    }
  }
  return parseA11y(text, boxes);
}

async function waitFor(check, timeout, step = 500) {
  const until = Date.now() + timeout;
  while (Date.now() < until) {
    const value = await check();
    if (value) return value;
    await sleep(step);
  }
  return null;
}

async function startPith(def, limited) {
  fs.rmSync(pithLog, { force: true });
  fs.rmSync(pithConfig, { force: true });
  if (def.config) {
    fs.mkdirSync(path.dirname(pithConfig), { recursive: true });
    fs.writeFileSync(pithConfig, def.config);
  }
  const vars = { PITH_X_TRACE: '1', ...def.pith };
  let pid;
  if (limited) {
    pid = launchLimited(cfg.pith, ['--background'], vars);
  } else {
    const child = spawn(cfg.pith, ['--background'], { env: { ...process.env, ...vars }, detached: true, stdio: 'ignore' });
    child.unref();
    pid = child.pid;
  }
  const ready = await waitFor(() => (/ ready \(/.test(readLog()) ? true : !alive(pid) ? 'dead' : false), cfg.readyWait, 1000);
  return { pid, ready: ready === true, token: limited ? 'limited' : 'full', died: ready === 'dead' };
}

function pithStats(startMs, endMs) {
  const log = readLog();
  const rows = [];
  for (const line of log.split(/\r?\n/)) {
    const hit = /^(\d+) trace: reads=(\d+) read_ms=(\d+) worst_ms=(\d+) events=(\d+) window_ms=(\d+)/.exec(line);
    if (!hit) continue;
    const at = Number(hit[1]);
    if (at >= startMs && at <= endMs + 6000) rows.push({ at, reads: +hit[2], readMs: +hit[3], worstMs: +hit[4], events: +hit[5], windowMs: +hit[6] });
  }
  const windowMs = rows.reduce((sum, r) => sum + r.windowMs, 0);
  const sum = (key) => rows.reduce((total, r) => total + r[key], 0);
  return {
    lines: rows.length,
    readsPerSec: windowMs ? (sum('reads') * 1000) / windowMs : null,
    readMsPerSec: windowMs ? (sum('readMs') * 1000) / windowMs : null,
    worstReadMs: rows.length ? Math.max(...rows.map((r) => r.worstMs)) : null,
    hookCallsPerSec: windowMs ? (sum('events') * 1000) / windowMs : null,
  };
}

async function runOne(condName, round, index, server) {
  const def = CONDS[condName];
  const id = `r${String(round).padStart(2, '0')}-${index}-${condName}`;
  const result = { id, cond: condName, round, order: index, about: def.about, startedAt: new Date().toISOString() };
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'stutter-profile-'));
  let pith = null;
  let chromePid = null;
  let cdp = null;
  try {
    if (def.pith) {
      pith = await startPith(def, cfg.pithLimited);
      if (!pith.ready && pith.token === 'limited') {
        say(`${id}: Pith did not become ready with the limited token, retrying with the full token`);
        result.pithLimitedFailure = readLog().slice(-2000);
        killTree(pith.pid);
        await sleep(1500);
        pith = await startPith(def, false);
      }
      if (!pith.ready) throw new Error(`Pith never became ready: ${readLog().slice(-1500)}`);
      result.pith = { token: pith.token };
      await sleep(5000);
    }
    const args = [
      `--remote-debugging-port=${cfg.port}`,
      `--user-data-dir=${profile}`,
      '--no-first-run',
      '--no-default-browser-check',
      '--no-sandbox',
      '--test-type',
      '--start-maximized',
      '--disable-features=Translate',
      ...(def.flags || []),
      `http://127.0.0.1:${server.port}/${cfg.page === 'churn' ? '?churn=1' : ''}`,
    ];
    chromePid = launchLimited(cfg.chrome, args, {});
    const version = await waitFor(async () => {
      try {
        const reply = await fetch(`http://127.0.0.1:${cfg.port}/json/version`);
        return reply.ok ? await reply.json() : null;
      } catch {
        return null;
      }
    }, 60_000);
    if (!version) throw new Error('Chrome devtools did not come up');
    result.chrome = version.Browser;
    cdp = new Cdp(version.webSocketDebuggerUrl);
    await cdp.open;
    const target = await waitFor(async () => {
      const { targetInfos } = await cdp.send('Target.getTargets');
      return targetInfos.find((t) => t.type === 'page' && t.url.startsWith(`http://127.0.0.1:${server.port}`));
    }, 30_000);
    if (!target) throw new Error('test page did not open');
    const { sessionId: page } = await cdp.send('Target.attachToTarget', { targetId: target.targetId, flatten: true });
    const tab = await cdp.send('Target.createTarget', { url: 'chrome://accessibility', background: true });
    const { sessionId: pane } = await cdp.send('Target.attachToTarget', { targetId: tab.targetId, flatten: true });
    await cdp.send('Target.activateTarget', { targetId: target.targetId });
    await sleep(3000);
    result.foregroundSetup = tool('foreground');
    result.a11yPre = await readA11y(cdp, pane);
    await cdp.send('Target.activateTarget', { targetId: target.targetId });
    if (def.uia) {
      result.uiaOneShot = tool('uia');
      say(`${id}: one-shot UIA focus query ${JSON.stringify(result.uiaOneShot)}`);
    }
    await sleep(cfg.warmup * 1000);
    result.page = await evaluate(cdp, page, 'JSON.stringify(window.__info())').then(JSON.parse);
    result.fgStart = tool('status');
    const cpu1 = tool('cpu');
    const rtts = [];
    let pinging = true;
    const pinger = (async () => {
      while (pinging) {
        const t0 = performance.now();
        try {
          await cdp.send('Browser.getVersion', {}, undefined, 5000);
        } catch {}
        rtts.push([t0, performance.now() - t0]);
        await sleep(50);
      }
    })();
    const startMs = Date.now();
    const begin = performance.now();
    await evaluate(cdp, page, 'window.__start()');
    await sleep(cfg.duration * 1000);
    const raw = await evaluate(cdp, page, 'JSON.stringify(window.__stop())').then(JSON.parse);
    const endMs = Date.now();
    pinging = false;
    await pinger;
    const cpu2 = tool('cpu');
    result.fgEnd = tool('status');
    result.a11yPost = await readA11y(cdp, pane);
    const wallSec = (cpu2.t - cpu1.t) / 1000;
    result.cpu = {
      chromeMsPerSec: (cpu2.chrome - cpu1.chrome) / wallSec,
      pithMsPerSec: pith ? (cpu2.pith - cpu1.pith) / wallSec : null,
      chromeProcs: cpu2.chromeProcs,
    };
    result.frames = describe(raw.deltas, [33, 50, 100]);
    result.frames.count = raw.frames;
    result.frames.fps = raw.frames / cfg.duration;
    result.longtasks = {
      count: raw.longtasks.length,
      totalMs: raw.longtasks.reduce((sum, [, d]) => sum + d, 0),
      maxMs: raw.longtasks.reduce((m, [, d]) => Math.max(m, d), 0),
    };
    const inWindow = rtts.filter(([t]) => t >= begin);
    result.rtt = describe(inWindow.map(([, d]) => d), [50, 100]);
    result.video = { start: raw.videoStart, end: raw.videoEnd, info: raw.info };
    if (pith) result.pithStats = pithStats(startMs, endMs);
    fs.writeFileSync(path.join(runsDir, `${id}.json`), JSON.stringify({ ...result, raw: { deltas: raw.deltas, marks: raw.marks, longtasks: raw.longtasks, rtts: inWindow } }));
    if (pith) fs.copyFileSync(pithLog, path.join(runsDir, `${id}.pith.log`));
    say(`${id}: frames>50ms ${result.frames.over50} p99 ${result.frames.p99.toFixed(1)} max ${result.frames.max.toFixed(0)} longtasks ${result.longtasks.count} rtt p99 ${result.rtt.p99.toFixed(0)} fg ${result.fgStart.name}->${result.fgEnd.name}`);
  } catch (error) {
    result.error = String(error.stack || error);
    say(`${id}: FAILED ${error.message}`);
    fs.writeFileSync(path.join(runsDir, `${id}.json`), JSON.stringify(result));
  } finally {
    if (cdp) cdp.close();
    killTree(chromePid);
    if (pith) killTree(pith.pid);
    await sleep(2500);
    fs.rmSync(profile, { recursive: true, force: true });
  }
  return result;
}

function startServer() {
  const page = fs.readFileSync(path.join(here, 'page.html'));
  const videoPath = path.join(root, 'video.mp4');
  const server = http.createServer((req, res) => {
    if (req.url === '/video.mp4' && fs.existsSync(videoPath)) {
      const data = fs.readFileSync(videoPath);
      res.writeHead(200, { 'content-type': 'video/mp4', 'content-length': data.length, 'accept-ranges': 'none' });
      res.end(req.method === 'HEAD' ? undefined : data);
      return;
    }
    if (req.url === '/' || req.url.startsWith('/?')) {
      res.writeHead(200, { 'content-type': 'text/html' });
      res.end(page);
      return;
    }
    res.writeHead(404);
    res.end();
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve({ server, port: server.address().port })));
}

function makeVideo() {
  if (!cfg.ffmpeg) return 'none (MediaRecorder VP8 fallback in page)';
  const out = path.join(root, 'video.mp4');
  const done = spawnSync(cfg.ffmpeg, ['-y', '-f', 'lavfi', '-i', 'testsrc2=size=1280x720:rate=30', '-t', '10', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { encoding: 'utf8' });
  return done.status === 0 ? 'ffmpeg testsrc2 1280x720 30fps H.264' : `ffmpeg failed: ${done.stderr.slice(-300)}`;
}

function cell(value, digits = 1) {
  return Number.isFinite(value) ? value.toFixed(digits) : '-';
}

function pval(a, b) {
  const { p, exact } = mannWhitney(a, b);
  return Number.isFinite(p) ? `${p.toFixed(3)}${exact ? '' : '~'}` : '-';
}

function summarize(results, meta) {
  const good = results.filter((r) => !r.error);
  const names = [...new Set(good.map((r) => r.cond))];
  const by = (name, pick) => good.filter((r) => r.cond === name).map(pick);
  const A = (pick) => by('A', pick);
  const B = (pick) => by('B', pick);
  const lines = [];
  lines.push('## Stutter measurement', '');
  lines.push(`Runner image ${env.ImageVersion || '?'}, Chrome ${meta.chrome || '?'}, ${meta.cores} cores, ${meta.memGb} GB. Seed ${cfg.seed}. Page: ${cfg.page}. ${cfg.rounds} rounds, ${cfg.warmup} s warmup, ${cfg.duration} s measured per run, order shuffled inside each round.`);
  lines.push(`Video: ${meta.video}. Pith token: ${[...new Set(good.filter((r) => r.pith).map((r) => r.pith.token))].join(', ') || 'n/a'}. Failed runs: ${results.length - good.length}.`, '');
  lines.push('Per-run values, medians over runs. Frames are requestAnimationFrame deltas on the test page; RTT is a Browser.getVersion round trip (browser UI thread).', '');
  lines.push('| cond | runs | fps | frames >33 | >50 | >100 | p95 ms | p99 ms | max ms | longtasks | longtask ms | RTT p99 | RTT max | RTT >50 | chrome cpu ms/s | pith cpu ms/s | reads/s | read ms/s | p(>50 vs A) | p(p99 vs A) | p(>50 vs B) | p(p99 vs B) |');
  lines.push('|' + ' --- |'.repeat(22));
  for (const name of names) {
    const m = (pick) => median(by(name, pick));
    lines.push(
      `| ${name} | ${by(name, (r) => 1).length} | ${cell(m((r) => r.frames.fps), 0)} | ${cell(m((r) => r.frames.over33), 0)} | ${cell(m((r) => r.frames.over50), 0)} | ${cell(m((r) => r.frames.over100), 0)} | ${cell(m((r) => r.frames.p95))} | ${cell(m((r) => r.frames.p99))} | ${cell(m((r) => r.frames.max), 0)} | ${cell(m((r) => r.longtasks.count), 0)} | ${cell(m((r) => r.longtasks.totalMs), 0)} | ${cell(m((r) => r.rtt.p99), 0)} | ${cell(m((r) => r.rtt.max), 0)} | ${cell(m((r) => r.rtt.over50), 0)} | ${cell(m((r) => r.cpu.chromeMsPerSec), 0)} | ${cell(m((r) => r.cpu.pithMsPerSec ?? NaN), 1)} | ${cell(m((r) => r.pithStats?.readsPerSec ?? NaN))} | ${cell(m((r) => r.pithStats?.readMsPerSec ?? NaN))} | ${name === 'A' ? '' : pval(by(name, (r) => r.frames.over50), A((r) => r.frames.over50))} | ${name === 'A' ? '' : pval(by(name, (r) => r.frames.p99), A((r) => r.frames.p99))} | ${name === 'B' || !B((r) => 1).length ? '' : pval(by(name, (r) => r.frames.over50), B((r) => r.frames.over50))} | ${name === 'B' || !B((r) => 1).length ? '' : pval(by(name, (r) => r.frames.p99), B((r) => r.frames.p99))} |`,
    );
  }
  lines.push('', 'p-values are two-sided Mann-Whitney U on per-run values (exact permutation when 22 or fewer runs in total, `~` marks a normal approximation).', '');
  lines.push('Per-run frames over 50 ms, by condition, in run order:', '');
  for (const name of names) lines.push(`- ${name}: ${by(name, (r) => r.frames.over50).join(', ')}`);
  lines.push('', 'Chrome accessibility, read from chrome://accessibility before the warmup and after the measured window (accessible nodes, active assistive technology, ticked boxes):', '');
  for (const r of good) {
    const show = (a) => `nodes ${a?.nodes ?? '?'}, AT ${a?.activeAT ?? '?'}, ticked [${(a?.boxes || []).filter((b) => b.checked).map((b) => b.label || b.id).join('; ')}]`;
    lines.push(`- ${r.id}: pre {${show(r.a11yPre)}} post {${show(r.a11yPost)}} fg ${r.fgStart?.name}/${r.fgEnd?.name}`);
  }
  const first = good.find((r) => r.cond === 'B') || good[0];
  if (first) lines.push('', `Raw top of chrome://accessibility after ${first.id}:`, '', '```', ...(first.a11yPost?.lines || []).slice(0, 30), '```');
  for (const r of results.filter((x) => x.error)) lines.push('', `Failed ${r.id}:`, '', '```', r.error.slice(0, 1500), '```');
  return lines.join('\n');
}

async function main() {
  const unknown = cfg.conds.filter((c) => !CONDS[c]);
  if (unknown.length) throw new Error(`unknown conditions ${unknown.join(', ')}`);
  if (!fs.existsSync(cfg.launcher || '')) throw new Error(`LAUNCH_EXE missing: ${cfg.launcher}`);
  if (cfg.conds.some((c) => CONDS[c].pith) && !fs.existsSync(cfg.pith || '')) throw new Error(`PITH_EXE missing: ${cfg.pith}`);
  const video = makeVideo();
  say(`plan ${JSON.stringify({ ...cfg, video })}`);
  const { server, port } = await startServer();
  const random = mulberry32(cfg.seed);
  const results = [];
  for (let round = 1; round <= cfg.rounds; round++) {
    const order = shuffled(cfg.conds, random);
    say(`round ${round}: ${order.join(' ')}`);
    for (let i = 0; i < order.length; i++) {
      results.push(await runOne(order[i], round, i, { port }));
      if (results.length >= 4 && results.every((r) => r.error)) {
        say('the first four runs all failed, stopping');
        round = cfg.rounds + 1;
        break;
      }
    }
    fs.writeFileSync(path.join(root, 'results.json'), JSON.stringify(results.map(({ id, cond, round: r, order: o, error, frames, longtasks, rtt, cpu, pithStats: ps, a11yPre, a11yPost, fgStart, fgEnd, pith, chrome, uiaOneShot, video: v }) => ({ id, cond, round: r, order: o, error, frames, longtasks, rtt, cpu, pithStats: ps, a11yPre, a11yPost, fgStart, fgEnd, pith, chrome, uiaOneShot, video: v })), null, 1));
  }
  server.close();
  const chrome = results.find((r) => r.chrome)?.chrome;
  const meta = { chrome, video, cores: os.cpus().length, memGb: Math.round(os.totalmem() / 2 ** 30) };
  const text = summarize(results, meta);
  fs.writeFileSync(path.join(root, 'summary.md'), text);
  console.log(text);
  if (env.GITHUB_STEP_SUMMARY) fs.appendFileSync(env.GITHUB_STEP_SUMMARY, `${text}\n`);
  if (results.every((r) => r.error)) process.exitCode = 1;
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
