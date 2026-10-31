import type { ConnectionPath, DownloadPreference, ImageVariant } from './contracts.ts';
import { text } from './text.ts';

export type DirectoryPreferences = { remembered: boolean; external: boolean; restoreError: string | null };
export function validDirectoryPreferences(value: unknown): value is DirectoryPreferences {
  return typeof value === 'object' && value !== null && 'remembered' in value && typeof value.remembered === 'boolean'
    && 'external' in value && typeof value.external === 'boolean' && (!value.remembered || value.external)
    && 'restoreError' in value && (value.restoreError === null || typeof value.restoreError === 'string' && /^[a-z_]{1,64}$/.test(value.restoreError));
}

export function validDownloadPreference(value: unknown): value is DownloadPreference {
  return value === 'preview' || value === 'sample' || value === 'jpeg' || value === 'original';
}
export function downloadPreferenceLabel(value: DownloadPreference): string {
  return value === 'original' ? text.variantOriginal : value === 'jpeg' ? text.variantJpeg
    : value === 'sample' ? text.variantSample : text.variantPreview;
}
export function preferredDownloadAvailable(value: DownloadPreference, variants: ImageVariant[], connection: ConnectionPath | null): boolean {
  return connection !== null && connection !== 'offline' && (value === 'preview'
    || variants.some(variant => variant.kind === value && variant.downloadAvailable === true));
}
export function preferredDownloadCommand(value: DownloadPreference): string {
  switch (value) {
    case 'preview': return 'save_post_preview';
    case 'sample': return 'save_post_sample';
    case 'jpeg': return 'save_post_jpeg';
    case 'original': return 'save_post_original';
  }
}
