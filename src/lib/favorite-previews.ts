import type { LocalFavorite } from './contracts.ts';

type PreviewItem = Pick<LocalFavorite, 'site' | 'postId'>;
export type FavoriteThumbnail = { token: string | null; error: string };
interface FavoritePreviewIO {
  load: (session: string, item: PreviewItem) => Promise<string>;
  cancel: (session: string) => Promise<unknown>;
  item: (id: string, value: FavoriteThumbnail) => void;
  busy: (value: boolean) => void;
  error: (cause: unknown) => string;
  failed: (message: string) => void;
  clear: () => void;
}
export class FavoritePreviewLoader {
  private revision = 0;
  private session: string | null = null;
  private readonly io: FavoritePreviewIO;
  constructor(io: FavoritePreviewIO) { this.io = io; }
  stop() {
    ++this.revision;
    const session = this.session;
    this.session = null;
    if (session !== null) void this.io.cancel(session).catch(() => {});
    this.io.clear(); this.io.busy(false);
  }
  async start(items: readonly PreviewItem[], begin: () => Promise<string>) {
    this.stop();
    const revision = this.revision;
    let halted = false;
    const current = () => revision === this.revision && !halted;
    this.io.busy(true);
    try {
      if (items.length > 24) throw new Error('收藏缩略图每页最多24条');
      const session = await begin();
      if (!current()) { void this.io.cancel(session).catch(() => {}); return; }
      if (typeof session !== 'string' || !/^[1-9][0-9]{0,19}$/.test(session)) throw new Error('缩略图会话无效');
      this.session = session;
      let next = 0;
      const worker = async () => {
        while (current() && next < items.length) {
          const item = items[next++];
          const id = String(item.postId);
          this.io.item(id, { token: null, error: '' });
          try {
            const token = await this.io.load(session, item);
            if (token !== `favorite-preview-${session}-${item.site}-${item.postId}`) throw new Error('缩略图回执无效');
            if (current()) this.io.item(id, { token, error: '' });
          } catch (cause) {
            if (!current()) return;
            const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : null;
            if (typeof code === 'string' && ['challenge', 'login_required', 'html_layout_changed', 'access_session_closed', 'cancelled'].includes(code)) {
              // 本站会话或页面失效时停止整页，不用后续图片反复触发验证。
              halted = true;
              this.session = null;
              void this.io.cancel(session).catch(() => {});
              this.io.clear();
              this.io.failed(this.io.error(cause));
              return;
            }
            this.io.item(id, { token: null, error: this.io.error(cause) });
          }
        }
      };
      await Promise.all([worker(), worker()]);
    } catch (cause) { if (current()) { this.io.clear(); this.io.failed(this.io.error(cause)); } }
    finally { if (revision === this.revision) this.io.busy(false); }
  }
}
