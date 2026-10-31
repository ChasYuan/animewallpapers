import { tick } from 'svelte';

async function revealListFocus(origin: Element | null, current: () => boolean, pending: boolean): Promise<void> {
  await tick();
  await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  if (!current() || document.querySelector('dialog[open]')) return;
  if (document.activeElement !== origin && document.activeElement !== document.body) return;
  const target = pending ? document.querySelector<HTMLElement>('[data-action="stop-list"]')
    : document.querySelector<HTMLElement>('[data-grid-index="0"]')
      ?? document.querySelector<HTMLElement>('[data-status="list-error"], [data-status="list-stopped"], [data-status="duplicates"], [data-status="empty-list"]');
  if (!target?.isConnected) return;
  target.focus({ preventScroll: true });
  target.scrollIntoView({ block: 'nearest' });
}

/** 明确翻页／刷新／停止后的落点；设置变化和后台读取不主动移动焦点。 */
export function revealListResult(origin: Element | null, current: () => boolean): Promise<void> {
  return revealListFocus(origin, current, false);
}

/** 发起按钮禁用后提供可操作的取消入口，快速完成的请求不再移动到旧按钮。 */
export function revealListPending(origin: Element | null, current: () => boolean): Promise<void> {
  return revealListFocus(origin, current, true);
}
