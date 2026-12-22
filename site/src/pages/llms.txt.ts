import type { APIRoute } from 'astro';
import { links } from '../content/links';
import { linuxDesktops } from '../content/linux';
import { pages } from '../content/pages';

export const GET: APIRoute = ({ site }) => {
  const list = pages.map(([path, name, note]) => `- [${name}](${new URL(path, site).href}): ${note}`).join('\n');
  const body = `# Pith

> Pith is a free, open-source AI typing assistant for Windows. A small language model runs on your own CPU and shows the rest of your sentence in grey as you type, in the apps you already use. No account, no telemetry, and what you type is never sent. GPL-3.0. Linux support is experimental: ${linuxDesktops}.

## Pages

${list}

## Source

- [GitHub repository](${links.repo}): code, releases and issues
- [Full privacy policy](${links.privacy}): every file Pith writes and every connection it makes
- [Benchmarks](${links.repo}/blob/master/docs/benchmarks.md): model speed and method
`;
  return new Response(body, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};
