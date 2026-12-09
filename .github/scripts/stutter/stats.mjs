export function percentile(sorted, q) {
  if (!sorted.length) return NaN;
  const at = q * (sorted.length - 1);
  const low = Math.floor(at);
  const high = Math.ceil(at);
  return sorted[low] + (sorted[high] - sorted[low]) * (at - low);
}

export function median(values) {
  const sorted = [...values].filter((v) => Number.isFinite(v)).sort((a, b) => a - b);
  return percentile(sorted, 0.5);
}

export function describe(values, cuts) {
  const sorted = [...values].sort((a, b) => a - b);
  const out = {
    n: sorted.length,
    p50: percentile(sorted, 0.5),
    p95: percentile(sorted, 0.95),
    p99: percentile(sorted, 0.99),
    max: sorted.length ? sorted[sorted.length - 1] : NaN,
  };
  for (const cut of cuts) out[`over${cut}`] = sorted.filter((v) => v > cut).length;
  return out;
}

export function mannWhitney(a, b) {
  const n1 = a.length;
  const n2 = b.length;
  if (n1 < 2 || n2 < 2) return { p: NaN, u: NaN, exact: false };
  const all = [...a.map((v) => ({ v, g: 0 })), ...b.map((v) => ({ v, g: 1 }))].sort((x, y) => x.v - y.v);
  const N = all.length;
  const ranks = new Array(N);
  let tieTerm = 0;
  for (let i = 0; i < N; ) {
    let j = i;
    while (j + 1 < N && all[j + 1].v === all[i].v) j++;
    const rank = (i + j) / 2 + 1;
    for (let k = i; k <= j; k++) ranks[k] = rank;
    const t = j - i + 1;
    tieTerm += t * t * t - t;
    i = j + 1;
  }
  let rankSum = 0;
  all.forEach((x, i) => {
    if (x.g === 0) rankSum += ranks[i];
  });
  const base = (n1 * (n1 + 1)) / 2;
  const u = rankSum - base;
  const mean = (n1 * n2) / 2;
  const dev = Math.abs(u - mean);
  if (N <= 22) {
    let count = 0;
    let total = 0;
    const walk = (start, left, sum) => {
      if (left === 0) {
        total++;
        if (Math.abs(sum - base - mean) >= dev - 1e-9) count++;
        return;
      }
      for (let i = start; i <= N - left; i++) walk(i + 1, left - 1, sum + ranks[i]);
    };
    walk(0, n1, 0);
    return { p: count / total, u, exact: true };
  }
  const variance = ((n1 * n2) / 12) * (N + 1 - tieTerm / (N * (N - 1)));
  if (variance <= 0) return { p: 1, u, exact: false };
  const z = Math.max(0, dev - 0.5) / Math.sqrt(variance);
  return { p: Math.min(1, erfc(z / Math.SQRT2)), u, exact: false };
}

function erfc(x) {
  const t = 1 / (1 + 0.3275911 * x);
  const poly = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
  return poly * Math.exp(-x * x);
}
