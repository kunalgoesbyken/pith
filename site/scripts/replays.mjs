import { readFileSync, writeFileSync } from 'node:fs';

const [log, samplesFile, out] = process.argv.slice(2);
if (!log || !samplesFile || !out) {
  console.error('usage: node scripts/replays.mjs <typing_bench verbose log> <samples.rs> <out.json>');
  process.exit(1);
}

const picks = [
  { sample: 'work-email', app: 'Gmail', icon: 'gmail', constant: 'WORK_EMAIL', title: 'Re: Q3 vendor contract - Gmail', end: 'look good to me.' },
  { sample: 'slack', app: 'Slack', icon: 'slack', constant: 'SLACK', title: '#design-team | Acme - Slack', end: 'love your feedback' },
  { sample: 'corrections', app: 'Notepad', icon: 'notepad', constant: 'CORRECTIONS', title: 'Untitled - Notepad', end: 'office next week.' },
  { sample: 'spanish', app: 'Gmail', note: 'Spanish', icon: 'gmail', lang: 'es', constant: 'SPANISH', title: 'Respuesta - Gmail', end: 'de la mañana' },
];

const source = readFileSync(samplesFile, 'utf8');
const constant = (name) => {
  const match = source.match(new RegExp(`const ${name}: &str = "((?:[^"\\\\]|\\\\.)*)";`));
  if (!match) throw new Error(`missing ${name} in samples.rs`);
  return match[1].replace(/\\n/g, '\n').replace(/\\"/g, '"');
};

const unquote = (text) => JSON.parse(`"${text.replace(/\\'/g, "'").replace(/\\u\{([0-9a-f]+)\}/g, (_, hex) => String.fromCodePoint(parseInt(hex, 16)))}"`);
const steps = new Map();
let sample = '';
for (const line of readFileSync(log, 'utf8').split(/\r?\n/)) {
  const head = line.match(/^ {2}(\S+)\s+cold /);
  if (head) {
    sample = head[1];
    steps.set(sample, []);
    continue;
  }
  const step = line.match(/ pos\s+(\d+) ".*" -> (None|Some\("((?:[^"\\]|\\.)*)"\)) \(rest /);
  if (step && steps.has(sample)) steps.get(sample).push({ pos: Number(step[1]), shown: step[3] === undefined ? null : unquote(step[3]) });
}

const replay = (pick) => {
  const chars = [...constant(pick.constant)];
  const cut = chars.join('').indexOf(pick.end) + pick.end.length;
  const limit = [...chars.join('').slice(0, cut)].length;
  const events = [];
  let at = 0;
  const type = (to) => {
    if (to > at) events.push({ type: chars.slice(at, to).join('') });
    at = Math.max(at, to);
  };
  for (const { pos, shown } of steps.get(pick.sample) ?? []) {
    if (pos >= limit) break;
    type(pos);
    if (!shown) continue;
    events.push({ ghost: shown });
    const rest = chars.slice(pos).join('');
    if (rest.startsWith(shown) && pos + [...shown].length <= limit) {
      events.push({ tab: true });
      at = pos + [...shown].length;
    }
  }
  type(limit);
  const keys = events.reduce((sum, event) => sum + (event.type ? [...event.type].length : event.tab ? 1 : 0), 0);
  const kept = events.filter((event) => event.tab).length;
  if (!events.length) throw new Error(`no steps for ${pick.sample}`);
  return { app: pick.app, note: pick.note, icon: pick.icon, lang: pick.lang ?? 'en', title: pick.title, text: chars.slice(0, limit).join(''), keys, kept, events };
};

const model = readFileSync(log, 'utf8').match(/^model (\S+)/m)?.[1];
writeFileSync(out, `${JSON.stringify({ model, replays: picks.map(replay) }, null, 2)}\n`);
console.log(`wrote ${out}`);
