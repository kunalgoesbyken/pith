const api = 'https://api.github.com/repos/kunalgoesbyken/pith';

export type Release = { version: string; date: Date; exeMb: number; licence?: string; stars?: number };

type Asset = { name: string; size: number };

const get = async <T>(path: string): Promise<T> => {
  const response = await fetch(`${api}${path}`, { headers: { accept: 'application/vnd.github+json' }, signal: AbortSignal.timeout(8000) });
  if (!response.ok) throw new Error(`GitHub ${path}: ${response.status}`);
  return response.json() as Promise<T>;
};

const load = async (): Promise<Release | undefined> => {
  try {
    const [latest, repo] = await Promise.all([
      get<{ tag_name: string; published_at: string; assets: Asset[] }>('/releases/latest'),
      get<{ license?: { spdx_id?: string }; stargazers_count?: number }>(''),
    ]);
    const exe = latest.assets.find((asset) => asset.name === 'pith.exe');
    if (!exe) return undefined;
    return { version: latest.tag_name, date: new Date(latest.published_at), exeMb: Math.round(exe.size / 2 ** 20), licence: repo.license?.spdx_id, stars: repo.stargazers_count };
  } catch (error) {
    console.warn(`release info skipped: ${(error as Error).message}`);
    return undefined;
  }
};

export const release = await load();
