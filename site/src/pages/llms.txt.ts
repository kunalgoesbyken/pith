import type { APIRoute } from 'astro';
import { links } from '../content/links';

const pages = [
  ['/ai-autocomplete-for-windows', 'AI autocomplete for Windows', 'How Pith works, which apps it works in, model sizes and speed, install steps'],
  ['/cotypist-for-windows', 'Cotypist alternative for Windows', 'Pith compared with Cotypist and Lightkey'],
  ['/privacy', 'Privacy', 'What Pith reads, keeps and sends'],
  ['/about', 'About', 'Who makes Pith, contact and licence'],
  ['/code-signing', 'Code signing policy', 'How Windows releases are signed'],
];

export const GET: APIRoute = ({ site }) => {
  const list = pages.map(([path, name, note]) => `- [${name}](${new URL(path, site).href}): ${note}`).join('\n');
  const body = `# Pith

> Pith is a free, open-source AI typing assistant for Windows. A small language model runs on your own CPU and shows the rest of your sentence in grey as you type, in the apps you already use. No account, no telemetry, and what you type is never sent. GPL-3.0. Linux support is experimental.

## Pages

${list}

## Source

- [GitHub repository](${links.repo}): code, releases and issues
- [Full privacy policy](${links.privacy}): every file Pith writes and every connection it makes
- [Benchmarks](${links.repo}/blob/master/docs/benchmarks.md): model speed and method
`;
  return new Response(body, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};
