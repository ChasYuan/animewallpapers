<script lang="ts">
  import { onMount, onDestroy, untrack } from 'svelte';
  import { accountSession } from './account-api';
  import { siteCapability, platformCapability } from './capabilities.svelte.ts';
  import type { AccountReadStatus, Site } from './contracts';
  import { identityError, nextIdentityCheck } from './account-check';
  import { guardFormComposition } from './form-composition';
  import { text } from './text';

  let { initialSite, onclose }: { initialSite: Site; onclose: () => void } = $props();
  const site = untrack(() => initialSite);
  let dialog: HTMLDialogElement;
  let username = $state<HTMLInputElement>(), password = $state<HTMLInputElement>();
  let status = $state<AccountReadStatus | null>(null);
  let ready = $state(false), busy = $state(false), switching = $state(false), remember = $state(true);
  let error = $state('');
  let disposed = false, revision = 0, pending = 0;

  async function readStatus(current: number) {
    ready = false;
    try {
      const value = await accountSession.status(site);
      if (!disposed && current === revision) { status = value; ready = true; }
    } catch (cause) { if (!disposed && current === revision) error = identityError(cause); }
  }
  async function connect(event: SubmitEvent) {
    event.preventDefault();
    if (!ready || busy || !siteCapability(site).accountRead || !username || !password) return;
    const current = ++revision, generation = nextIdentityCheck();
    pending = generation; busy = true; error = '';
    try {
      const request = accountSession.connect({
        input: { site, username: username.value, password: password.value }, generation, remember: remember && platformCapability().secureStorage,
      });
      password.value = '';
      const value = await request;
      if (disposed || current !== revision) return;
      status = value; switching = false;
      if (value.identity) {
        // 成功后关闭不能经过取消分支，否则卸载会撤销刚保存的登录。
        pending = 0; busy = false; dialog.close();
      } else error = identityError({ code: 'identity_unverified' });
    } catch (cause) {
      if (!disposed && current === revision) { error = identityError(cause); await readStatus(current); }
    } finally { if (!disposed && current === revision) { busy = false; pending = 0; } }
  }
  async function logout() {
    if (busy) return;
    const current = ++revision;
    busy = true; error = '';
    try {
      await accountSession.disconnect(site, nextIdentityCheck());
      if (!disposed && current === revision) { status = null; switching = false; ready = true; }
    } catch (cause) {
      if (!disposed && current === revision) { error = identityError(cause); await readStatus(current); }
    } finally { if (!disposed && current === revision) busy = false; }
  }
  function cancelPending() {
    const generation = pending;
    pending = 0; ++revision;
    if (password) password.value = '';
    if (generation) void accountSession.cancel(site, generation).catch(() => {});
  }
  function close() { cancelPending(); dialog.close(); }
  onMount(() => { dialog.showModal(); if (siteCapability(site).accountRead) void readStatus(++revision); });
  onDestroy(() => { disposed = true; cancelPending(); if (username) username.value = ''; });
</script>

<dialog bind:this={dialog} class="favorites-panel account-login" aria-labelledby="login-title" oncancel={cancelPending} onclose={onclose}>
  <div class="panel-heading"><h2 id="login-title">{text.accountMenu}</h2><button class="circle-button" aria-label={text.close} onclick={close}>×</button></div>
  <p class="login-site">{siteCapability(site).accountRead ? 'yande.re' : 'Konachan'}</p>
  {#if !siteCapability(site).accountRead}<p class="notice">{text.accountSiteUnavailable}</p>
  {:else}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if !ready}<p class="notice" role="status">{text.loading}</p>{#if error}<button onclick={() => { error = ''; void readStatus(++revision); }}>{text.retry}</button>{/if}
    {:else if !status?.identity || switching}
      <form use:guardFormComposition onsubmit={connect} autocomplete="off">
        <label>{text.accountUsername}<input bind:this={username} data-setting="account-read-username" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="128" required disabled={busy} /></label>
        <label>{text.accountPassword}<input bind:this={password} data-setting="account-read-password" type="password" autocomplete="off" maxlength="1024" required disabled={busy} /></label>
        <label class="remember" title={text.rememberLogin}><input type="checkbox" bind:checked={remember} disabled={busy || !platformCapability().secureStorage} />{text.rememberLoginShort}</label>
        <div class="actions"><button class="primary-button" data-action="connect-account-read" disabled={busy}>{busy ? text.loggingIn : text.accountReadConnect}</button>{#if switching}<button type="button" disabled={busy} onclick={() => { if (password) password.value = ''; switching = false; }}>{text.cancel}</button>{/if}</div>
      </form>
    {:else}
      <p data-status="account-read-connected">{text.accountReadConnected}：{status.identity.username}</p>
      <div class="actions"><button data-action="switch-account-read" disabled={busy} onclick={() => { switching = true; }}>{text.accountReadSwitch}</button><button data-action="disconnect-account-read" disabled={busy} onclick={logout}>{text.accountReadLogout}</button></div>
    {/if}
  {/if}
</dialog>

<style>
  .account-login { width: 400px; }
  .login-site { color: var(--muted); margin-top: 0; }
  form { display: grid; gap: 16px; }
  input { width: 100%; }
  .remember, .actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .remember input { width: auto; }
</style>
