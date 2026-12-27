import { sitePolicy } from './capabilities.ts';
import { isQueryField, literalImageTag, parseTagSearch } from './search.ts';
import type { ConnectionPath, ConnectionPreference, Mode, Site } from './contracts';

function tagTokensFrom(input: string): string[] {
  return input
    .trim()
    .split(/\s+/)
    .filter((token) => token.length > 0 && (!token.includes(':') || !isQueryField(token.replace(/^-/, ''))));
}

export interface TagSuggestion { name: string; postCount: number | null; tagType: number | null }
export interface SuggestionPage { items: TagSuggestion[]; connection: ConnectionPath; fallbackReason: string | null }
export interface CompletionTarget { input: string; start: number; end: number; prefix: string; excluded: boolean }
export interface CompletionContext { site: Site; mode: Mode; connection: ConnectionPreference; prefix: string }
export function completionTarget(input: string, caret: number, maxTags = 2): CompletionTarget | null {
  if (!Number.isInteger(caret) || caret < 0 || caret > input.length || input.length > 1024) return null;
  let start = caret, end = caret;
  while (start > 0 && !/\s/u.test(input[start - 1])) start--;
  while (end < input.length && !/\s/u.test(input[end])) end++;
  const token = input.slice(start, end), excluded = token.startsWith('-');
  if (!token || (token.includes(':') && isQueryField(token.replace(/^-/, '')))) return null;
  const prefix = input.slice(start + (excluded ? 1 : 0), caret).toLowerCase();
  if ([...prefix].length < 2) return null;
  try {
    literalImageTag(prefix);
    parseTagSearch(tagTokensFrom(input).join(' '), maxTags);
  } catch { return null; }
  return { input, start, end, prefix, excluded };
}
export function insertCompletion(input: string, target: CompletionTarget, name: string, maxTags = 2): { value: string; caret: number } {
  if (input !== target.input) throw new Error('stale');
  literalImageTag(name);
  if (!name.startsWith(target.prefix)) throw new Error('contract');
  const token = `${target.excluded ? '-' : ''}${name}`;
  const value = input.slice(0, target.start) + token + input.slice(target.end);
  if (value.length > 1024) throw new Error('limit');
  parseTagSearch(tagTokensFrom(value).join(' '), maxTags);
  return { value, caret: target.start + token.length };
}
export interface CompletionState { items: TagSuggestion[]; busy: boolean; failed: boolean; connection?: ConnectionPath; fallbackReason?: string | null; errorMessage?: string }
export function candidateIndex(current: number, key: 'ArrowDown' | 'ArrowUp', length: number): number {
  if (length === 0) return -1;
  if (current < 0) return key === 'ArrowDown' ? 0 : length - 1;
  return (current + (key === 'ArrowDown' ? 1 : length - 1)) % length;
}
type Schedule = (callback: () => void, delay: number) => () => void;
export class CompletionController {
  private generation = Date.now() * 1000;
  private stop: (() => void) | null = null;
  private inflight = false;
  private key = '';
  private disposed = false;
  private nextGeneration(): number { this.generation = Math.max(this.generation + 1, Date.now() * 1000); return this.generation; }
  private request: (query: CompletionContext & { generation: number }) => Promise<SuggestionPage>;
  private cancel: (generation: number) => Promise<unknown>;
  private publish: (state: CompletionState) => void;
  private schedule: Schedule;
  constructor(
    request: (query: CompletionContext & { generation: number }) => Promise<SuggestionPage>,
    cancel: (generation: number) => Promise<unknown>,
    publish: (state: CompletionState) => void,
    schedule: Schedule = (callback, delay) => { const timer = setTimeout(callback, delay); return () => clearTimeout(timer); },
  ) { this.request = request; this.cancel = cancel; this.publish = publish; this.schedule = schedule; }
  update(context: CompletionContext | null): void {
    if (this.disposed) return;
    if (context && (!sitePolicy(context.site).tags
      || context.site === 'konachan' && (context.mode === 'offline' || context.connection === 'api'))) context = null;
    const key = context ? JSON.stringify(context) : '';
    if (key === this.key) return;
    this.clear(); this.key = key;
    if (!context) return;
    const generation = this.nextGeneration();
    const query = { ...context, generation };
    this.publish({ items: [], busy: true, failed: false });
    this.stop = this.schedule(() => {
      this.stop = null;
      this.inflight = true;
      void this.request(query).then((result) => {
        if (generation === this.generation) this.inflight = false;
        if (!this.disposed && generation === this.generation) this.publish({ items: result.items, connection: result.connection, fallbackReason: result.fallbackReason, busy: false, failed: false });
      }, (cause) => {
        if (generation === this.generation) this.inflight = false;
        const errorMessage = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : undefined;
        if (!this.disposed && generation === this.generation) this.publish({ items: [], busy: false, failed: true, errorMessage });
      });
    }, 300);
  }
  clear(): void {
    this.stop?.(); this.stop = null; this.key = '';
    const generation = this.nextGeneration();
    if (this.inflight) {
      this.inflight = false;
      void this.cancel(generation).catch(() => {});
    }
    this.publish({ items: [], busy: false, failed: false });
  }
  dispose(): void { this.clear(); this.disposed = true; }
}
