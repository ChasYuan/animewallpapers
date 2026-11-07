import { tick } from 'svelte';

/** 回执后只移动当前滚动区域；过期回执和用户主动移焦优先。 */
export async function revealPanelPage(
  panel: HTMLDialogElement,
  selector: string,
  focusSelector: string,
  origin: Element | null,
  current: () => boolean,
  scrollArea: HTMLElement = panel,
): Promise<void> {
  await tick();
  await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  if (!current() || !panel.open || !panel.isConnected) return;
  const active = document.activeElement;
  if (active !== origin && active !== document.body && active !== panel) return;
  const target = panel.querySelector<HTMLElement>(selector);
  if (!target) return;
  const control = target.querySelector<HTMLElement>(focusSelector) ?? target;
  control.focus({ preventScroll: true });
  const areaBounds = scrollArea.getBoundingClientRect(), controlBounds = control.getBoundingClientRect();
  const top = areaBounds.top + scrollArea.clientTop + 8;
  const bottom = areaBounds.top + scrollArea.clientTop + scrollArea.clientHeight - 8;
  // 很长的路径／元数据可能使单行高于面板，优先保证操作按钮在视野内。
  const offset = controlBounds.bottom - controlBounds.top > bottom - top
    ? controlBounds.top - top
    : Math.max(target.getBoundingClientRect().top - top, controlBounds.bottom - bottom);
  scrollArea.scrollTop += offset;
}
