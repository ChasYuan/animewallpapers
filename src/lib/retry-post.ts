/** 重开完成前关闭则精确释放；开始重试后交给Rust，回执未知也不能提前撤销下载资源。 */
export async function retryWithSavedPost(
  load: () => Promise<string>,
  current: () => boolean,
  submit: (token: string) => Promise<unknown>,
  release: (token: string) => Promise<unknown>,
): Promise<boolean> {
  let token: string | null = null;
  let transferred = false;
  try {
    token = await load();
    if (!current()) return false;
    transferred = true;
    await submit(token);
    return true;
  } finally {
    if (token !== null && !transferred) await release(token);
  }
}
