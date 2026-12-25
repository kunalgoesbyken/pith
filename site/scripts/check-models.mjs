import { readFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');

const catalog = read('../../crates/core/src/config/catalog.rs');
const siteModels = read('../src/content/models.ts');
const readme = read('../../README.md');
const contributing = read('../../CONTRIBUTING.md');

const entry = /name: "([^"]+)",\s*maker: "([^"]+)",[\s\S]*?loaded_mib: (\d+),\s*measured: Measured \{\s*keystroke_ms: (\d+),[\s\S]*?fit: (?:Some\(Fit \{\s*other_apps_mib: (\d+)(?: \* (\d+))?,\s*min_cores: (\d+),|None)[\s\S]*?bytes: ([\d_]+),/g;
const expected = [...catalog.matchAll(entry)].map(([, name, maker, loaded, keystroke, otherApps, otherUnit, cores, bytes]) => ({
  name,
  maker,
  memoryMb: Number(loaded),
  keystrokeMs: Number(keystroke),
  downloadMb: Math.round(Number(bytes.replaceAll('_', '')) / 1e6),
  otherAppsMib: otherApps === undefined ? undefined : Number(otherApps) * Number(otherUnit ?? 1),
  cores: cores === undefined ? undefined : Number(cores),
}));

const failures = [];
const expect = (ok, message) => {
  if (!ok) failures.push(message);
};

expect(expected.length > 0, 'no models found in crates/core/src/config/catalog.rs');

const field = (object, key) => new RegExp(`${key}: (?:'([^']*)'|(\\d+))`).exec(object)?.slice(1).find((value) => value !== undefined);
const listed = [...siteModels.matchAll(/\{ name: '[^}]*\}/g)].map(([object]) => ({
  name: field(object, 'name'),
  maker: field(object, 'maker'),
  downloadMb: Number(field(object, 'downloadMb')),
  memoryMb: Number(field(object, 'memoryMb')),
  keystrokeMs: Number(field(object, 'keystrokeMs')),
  pick: field(object, 'pick'),
}));

expect(listed.length === expected.length, `site models.ts lists ${listed.length} models, catalog.rs has ${expected.length}`);

for (const want of expected) {
  const site = listed.find((model) => model.name === want.name);
  if (!site) {
    failures.push(`site models.ts is missing ${want.name}`);
    continue;
  }
  for (const key of ['maker', 'downloadMb', 'memoryMb', 'keystrokeMs']) {
    expect(site[key] === want[key], `${want.name}: models.ts ${key} is ${site[key]}, catalog.rs says ${want[key]}`);
  }
  const row = readme.split('\n').find((line) => line.startsWith(`| ${want.name} |`));
  expect(row !== undefined, `README.md models table is missing ${want.name}`);
  if (row) {
    const cells = row.split('|').map((cell) => cell.trim());
    expect(cells.includes(want.maker), `${want.name}: README maker is not ${want.maker}`);
    expect(cells.includes(`${want.downloadMb} MB`), `${want.name}: README download is not ${want.downloadMb} MB`);
    expect(cells.includes(`~${want.memoryMb} MB`), `${want.name}: README memory is not ~${want.memoryMb} MB`);
  }
  const fit = /^(\d+) GB, (\d+) cores$/.exec(site.pick ?? '');
  if (fit) {
    const [, gigabytes, cores] = fit.map(Number);
    expect(want.cores === cores, `${want.name}: models.ts says ${cores} cores, catalog.rs needs ${want.cores}`);
    expect(gigabytes * 1024 >= want.otherAppsMib + want.memoryMb, `${want.name}: models.ts says ${gigabytes} GB, catalog.rs needs ${(want.otherAppsMib + want.memoryMb) / 1024} GiB`);
  }
}

const downloads = expected.map((model) => model.downloadMb);
const memories = expected.map((model) => model.memoryMb);
const smallest = Math.min(...downloads);
const largest = (Math.max(...downloads) / 1000).toFixed(1);
expect(readme.includes(`the smallest model needs about ${Math.min(...memories)} MB`), `README.md smallest model memory is not ${Math.min(...memories)} MB`);
expect(readme.includes(`a ${smallest} MB to ${largest} GB model, about ${Math.min(...memories)} MB to ${(Math.max(...memories) / 1000).toFixed(1)} GB of RAM`), 'README.md size comparison does not match catalog.rs');
expect(contributing.includes(`between ${smallest} MB and ${largest} GB`), 'CONTRIBUTING.md download range does not match catalog.rs');

if (failures.length) {
  console.error(failures.join('\n'));
  process.exit(1);
}
console.log(`models: ${expected.length} models match catalog.rs, README.md and CONTRIBUTING.md`);
