import type { KeyboardEvent } from 'react';

/** Follow the visible grid, but leave horizontal caret movement alone while editing a query. */
export function moveSelection(event: KeyboardEvent<HTMLInputElement>, list: HTMLDivElement | null,
  index: number, count: number, select: (next: number) => void) {
  if (!list || !count || event.metaKey || event.altKey || event.ctrlKey || event.shiftKey) return;
  const vertical = event.key === 'ArrowUp' || event.key === 'ArrowDown';
  if (!vertical && (event.currentTarget.value || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight'))) return;
  event.preventDefault();
  const style = getComputedStyle(list);
  const step = vertical && style.gridAutoFlow !== 'column' ? style.gridTemplateColumns.split(' ').length : 1;
  const delta = event.key === 'ArrowDown' || event.key === 'ArrowRight' ? step : -step;
  select(Math.max(0, Math.min(count - 1, index + delta)));
}
