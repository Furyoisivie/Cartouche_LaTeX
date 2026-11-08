// SPDX-License-Identifier: GPL-3.0-or-later
export interface Debounced<A extends unknown[]> {
  (...args: A): void;
  cancel(): void;
  flush(): void;
}
export function debounce<A extends unknown[]>(fn: (...args: A) => void, ms: number): Debounced<A> {
  let t: ReturnType<typeof setTimeout> | null = null;
  let lastArgs: A | null = null;
  const d = ((...args: A) => {
    lastArgs = args;
    if (t) clearTimeout(t);
    t = setTimeout(() => {
      t = null;
      const a = lastArgs!;
      lastArgs = null;
      fn(...a);
    }, ms);
  }) as Debounced<A>;
  d.cancel = () => {
    if (t) clearTimeout(t);
    t = null;
    lastArgs = null;
  };
  d.flush = () => {
    if (t && lastArgs) {
      clearTimeout(t);
      t = null;
      const a = lastArgs;
      lastArgs = null;
      fn(...a);
    }
  };
  return d;
}
