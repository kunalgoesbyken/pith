export type Model = { name: string; note: string; downloadMb: number; memoryMb: number; keystrokeMs: number; saved: number; pick?: string; standard?: boolean };

export const models: Model[] = [
  { name: 'Granite 4.0 350M', note: 'Fastest, smallest', downloadMb: 237, memoryMb: 430, keystrokeMs: 32, saved: 42, pick: 'Low-end PCs' },
  { name: 'Qwen3 0.6B', note: 'Many languages', downloadMb: 397, memoryMb: 590, keystrokeMs: 53, saved: 42, pick: 'Most PCs', standard: true },
  { name: 'Qwen3 1.7B', note: 'Still fast, saves more', downloadMb: 1107, memoryMb: 1270, keystrokeMs: 131, saved: 48, pick: '16 GB, 12 cores' },
  { name: 'Qwen3.5 2B', note: 'Fewest mistakes, slow', downloadMb: 1274, memoryMb: 1910, keystrokeMs: 837, saved: 50 },
];

export const idleMb = 60;
export const ramMb = 8 * 1024;
export const mb = (value: number): string => `${value.toLocaleString('en-US')} MB`;
