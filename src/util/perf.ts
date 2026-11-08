// SPDX-License-Identifier: GPL-3.0-or-later
// Mesures frontend (PERF-01 à PERF-04, PERF-09, PERF-10), envoyées au cœur par app_metrics_report.
import type { MetricMark } from '../ipc/types';

const pending: MetricMark[] = [];
const local: MetricMark[] = [];
const longTasks: number[] = [];
let flushTimer: ReturnType<typeof setTimeout> | null = null;
let sender: ((m: MetricMark[]) => Promise<void>) | null = null;

export const nowMs = () => performance.timeOrigin + performance.now();

export function mark(name: string): void {
  const m = { name, atMs: nowMs() };
  pending.push(m);
  local.push(m);
  if (local.length > 500) local.shift();
  if (!flushTimer) flushTimer = setTimeout(flush, 1000);
}
export function setMetricsSender(fn: (m: MetricMark[]) => Promise<void>) {
  sender = fn;
  flush();
}
function flush() {
  flushTimer = null;
  if (!sender || !pending.length) return;
  const batch = pending.splice(0);
  sender(batch).catch(() => undefined);
}
export function localMarks(): readonly MetricMark[] {
  return local;
}
export function longTaskCount(): number {
  return longTasks.length;
}
export function observeLongTasks(): void {
  try {
    const po = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) {
        longTasks.push(e.duration);
        if (longTasks.length > 200) longTasks.shift();
      }
    });
    po.observe({ type: 'longtask', buffered: true });
  } catch {
    /* non supporté */
  }
}
/** Mesure une durée synchrone ou asynchrone et renvoie le résultat. */
export async function timed<T>(name: string, fn: () => Promise<T>): Promise<T> {
  const t0 = performance.now();
  try {
    return await fn();
  } finally {
    durations.set(name, [...(durations.get(name) ?? []).slice(-49), performance.now() - t0]);
  }
}
export const durations = new Map<string, number[]>();
