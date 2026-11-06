import { text } from './text.ts';

export function tagKindLabel(kind: string | undefined): string {
  return kind === 'general' ? text.tagGeneral : kind === 'artist' ? text.tagArtist : kind === 'copyright' ? text.tagCopyright : kind === 'character' ? text.tagCharacter : kind === 'circle' ? text.tagCircle : kind === 'faults' ? text.tagFaults : kind === 'style' ? text.tagStyle : text.tagTypeUnknown;
}

/** 只使用源站声明的类别；未知类别不推断为普通标签。 */
export function tagKind(value: string | number | null | undefined): string {
  if (typeof value === 'number') return ({0:'general',1:'artist',3:'copyright',4:'character'} as Record<number, string>)[value] ?? 'unknown';
  return value && ['general','artist','copyright','character','circle','style','faults'].includes(value) ? value : 'unknown';
}
