import { readFile } from 'node:fs/promises';

if (process.env.VERCEL_ENV !== 'production') process.exit(0);

const read = (path) => readFile(new URL(path, import.meta.url), 'utf8');

const sitemap = await read('../dist/sitemap.xml');
const key = (await read('../public/indexnow.txt')).trim();
const urlList = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]);
const { host, origin } = new URL(urlList[0]);

try {
  const response = await fetch('https://api.indexnow.org/indexnow', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json; charset=utf-8' },
    body: JSON.stringify({ host, key, keyLocation: `${origin}/indexnow.txt`, urlList }),
    signal: AbortSignal.timeout(10000),
  });
  console.log(`indexnow: ${urlList.length} urls, status ${response.status}`);
} catch (error) {
  console.warn(`indexnow skipped: ${error.message}`);
}
