// SPDX-License-Identifier: GPL-3.0-or-later
// Séparateur (UI-02) : filet 1 px visible, zone de saisie 6 px, surligné --accent au survol après 150 ms et
// pendant le glissement, double-clic = proportion par défaut. Événements de pointeur + setPointerCapture.
export function Splitter(props: { dir: 'col' | 'row'; onDrag: (delta: number) => void; onReset?: () => void; onEnd?: () => void; label: string }) {
  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    el.classList.add('dragging');
    document.body.classList.add(props.dir === 'col' ? 'resizing-col' : 'resizing-row');
    let last = props.dir === 'col' ? e.clientX : e.clientY;
    let raf = 0;
    let pending = 0;
    const move = (ev: PointerEvent) => {
      const p = props.dir === 'col' ? ev.clientX : ev.clientY;
      pending += p - last;
      last = p;
      if (!raf) raf = requestAnimationFrame(() => {
        raf = 0;
        const d = pending;
        pending = 0;
        if (d) props.onDrag(d);
      });
    };
    const up = () => {
      el.classList.remove('dragging');
      document.body.classList.remove('resizing-col', 'resizing-row');
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      props.onEnd?.();
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };
  return (
    <div
      class={`splitter ${props.dir}`}
      role="separator"
      aria-orientation={props.dir === 'col' ? 'vertical' : 'horizontal'}
      aria-label={props.label}
      tabIndex={-1}
      onPointerDown={down}
      onDblClick={() => props.onReset?.()}
    />
  );
}
