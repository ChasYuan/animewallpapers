import { invoke } from '@tauri-apps/api/core';
import type { ApplicationCapabilities, Site } from './contracts';
import { closedSite, installCapabilities } from './capabilities';

export const applicationCapabilities = $state<{value: ApplicationCapabilities | null}>({value:null});
let pending: Promise<void> | null = null;
export function siteCapability(site: Site) {
  return applicationCapabilities.value?.sites.find(item => item.site === site) ?? closedSite(site);
}
export async function loadCapabilities(): Promise<void> {
  if (applicationCapabilities.value) return;
  if (!pending) pending = (async () => {
    const value = await invoke<unknown>('get_capabilities');
    applicationCapabilities.value = installCapabilities(value);
  })();
  const request = pending;
  try { await request; } finally { if (pending === request) pending = null; }
}

export function platformCapability() {
  return applicationCapabilities.value?.platform ?? {directoryPicker:false,persistentDirectory:false,secureStorage:false,recoverySelection:false,systemOpen:false};
}
