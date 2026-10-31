import type { ApplicationCapabilities, Site, SiteCapabilities } from './contracts.ts';

const record = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);
export function validCapabilities(value: unknown): value is ApplicationCapabilities {
  if (!record(value) || value.version !== 1 || !Array.isArray(value.sites) || value.sites.length !== 2 || !record(value.platform)) return false;
  const platform = value.platform;
  if (!['directoryPicker','persistentDirectory','secureStorage','recoverySelection','systemOpen'].every(key => typeof platform[key] === 'boolean')) return false;
  const sites = new Set<unknown>();
  for (const site of value.sites) {
    if (!record(site) || !['yandere','konachan'].includes(String(site.site)) || sites.has(site.site)
      || !['browsing','api','webpage','tags','uploader','accountRead','accountWrite','images'].every(key => typeof site[key] === 'boolean')
      || !record(site.query) || !Number.isSafeInteger(site.query.maxTags) || typeof site.query.maxTags !== 'number' || site.query.maxTags < 0 || site.query.maxTags > 20
      || !['geometry','score','dates','ranking','random','ascending','ratioAscending'].every(key => record(site.query) && typeof site.query[key] === 'boolean')) return false;
    sites.add(site.site);
  }
  return true;
}
export function closedSite(site: Site): SiteCapabilities {
  return {site, browsing:false, api:false, webpage:false, tags:false, uploader:false, accountRead:false, accountWrite:false, images:false,
    query:{maxTags:0,geometry:false,score:false,dates:false,ranking:false,random:false,ascending:false,ratioAscending:false}};
}

let installed: ApplicationCapabilities | null = null;
export function installCapabilities(value: unknown): ApplicationCapabilities {
  if (!validCapabilities(value)) throw new Error('功能能力说明无效，请重试');
  installed = value;
  return value;
}
export function sitePolicy(site: Site): SiteCapabilities {
  return installed?.sites.find(item => item.site === site) ?? closedSite(site);
}
