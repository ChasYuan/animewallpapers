import type { ImportReview } from './contracts.ts';
import { text } from './text.ts';

export function validImportReview(value: unknown, previous?: Pick<ImportReview,'digest'|'total'>): value is ImportReview {
  if (typeof value !== 'object' || value === null || Object.keys(value).length !== 4
    || !('digest' in value) || typeof value.digest !== 'string' || !/^[a-f0-9]{64}$/.test(value.digest)
    || !('total' in value) || typeof value.total !== 'number' || !Number.isSafeInteger(value.total) || value.total < 0 || value.total > 5000
    || !('existing' in value) || typeof value.existing !== 'number' || !Number.isSafeInteger(value.existing) || value.existing < 0
    || !('added' in value) || typeof value.added !== 'number' || !Number.isSafeInteger(value.added) || value.added < 0
    || value.added + value.existing !== value.total) return false;
  return previous === undefined || value.digest === previous.digest && value.total === previous.total;
}

export function favoriteImportError(cause: unknown, submitting = false): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  switch (code) {
    case 'import_format': return text.favoriteImportInvalid;
    case 'import_limit': return text.favoriteImportCapacity;
    case 'import_changed': return text.favoriteImportChanged;
    default: return submitting ? text.favoriteImportUnknown : text.favoriteImportReadFailed;
  }
}
