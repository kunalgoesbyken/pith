export type Model = { name: string; maker: string; note: string; downloadMb: number; memoryMb: number; keystrokeMs: number; p90Ms: number; speed: string; saved: number; pick?: string; standard?: boolean };

export const models: Model[] = [
  { name: 'Granite 4.0 350M', maker: 'IBM', note: 'Fastest, smallest', downloadMb: 237, memoryMb: 430, keystrokeMs: 30, p90Ms: 53, speed: 'Very fast', saved: 42, pick: 'Low-end PCs' },
  { name: 'Qwen3 0.6B', maker: 'Alibaba Qwen', note: 'Many languages', downloadMb: 397, memoryMb: 590, keystrokeMs: 44, p90Ms: 74, speed: 'Very fast', saved: 42, pick: 'Most PCs', standard: true },
  { name: 'Qwen3 1.7B', maker: 'Alibaba Qwen', note: 'Still fast, saves more', downloadMb: 1107, memoryMb: 1270, keystrokeMs: 98, p90Ms: 184, speed: 'Fast', saved: 48, pick: '16 GB, 12 cores' },
  { name: 'Qwen3.5 2B', maker: 'Alibaba Qwen', note: 'Fewest mistakes', downloadMb: 1274, memoryMb: 1910, keystrokeMs: 162, p90Ms: 228, speed: 'Moderate', saved: 50 },
];

export const idleMb = 60;
export const ramMb = 8 * 1024;
export const mb = (value: number): string => `${value.toLocaleString('en-US')} MB`;
