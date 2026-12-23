<script lang="ts">
  import BusyLabel from './BusyLabel.svelte';
  import Icon from './Icon.svelte';
  import StatusTone from './StatusTone.svelte';
  import KonachanAccess from './KonachanAccess.svelte';
  import { onMount, onDestroy, untrack } from 'svelte';
  import { accountSession } from './account-api';
  import { siteCapability, platformCapability } from './capabilities.svelte.ts';
  import type { AccountReadStatus, Site } from './contracts';
  import { identityError, nextIdentityCheck } from './account-check';
  import { guardFormComposition } from './form-composition';
  import { text } from './text';
  import { isElectron } from './desktop';

  let { initialSite, onclose }: { initialSite: Site; onclose: (visitedKonachan?: boolean) => void } = $props();
  let site = $state<Site>(untrack(() => initialSite));
  let visitedKonachan = untrack(() => initialSite === 'konachan');
  let dialog: HTMLDialogElement;
  let usernameValue = $state('');
  let password = $state<HTMLInputElement>();
  let status = $state<AccountReadStatus | null>(null);
  let ready = $state(false), busy = $state(false), switching = $state(false), remember = $state(platformCapability().secureStorage);
  let saved = $state(false);
  let error = $state('');
  let disposed = false, revision = 0, pending = 0;

  async function readStatus(current: number, keepForm = false) {
    if (!keepForm) ready = false;
    const requestedSite = site;
    try {
      const value = await accountSession.status(requestedSite);
      if (disposed || current !== revision) return;
      const hasSaved = isElectron() && !value.identity ? await accountSession.saved(requestedSite) : false;
      if (!disposed && current === revision) { status = value; saved = hasSaved; ready = true; }
    } catch (cause) { if (!disposed && current === revision) error = identityError(cause); }
  }
  async function connect(event?: SubmitEvent) {
    event?.preventDefault();
    if (!ready || busy || !siteCapability(site).accountRead || !password) return;
    const current = ++revision, generation = nextIdentityCheck();
    pending = generation; busy = true; error = '';
    try {
      const request = accountSession.connect({
        input: { site, username: usernameValue, password: password.value }, generation,
        remember: remember && platformCapability().secureStorage,
      });
      password.value = '';
      const value = await request;
      if (disposed || current !== revision) return;
      status = value; switching = false;
      if (value.identity) {
        // 成功后关闭不能经过取消分支，否则卸载会撤销刚保存的登录。
        usernameValue = '';
        pending = 0; busy = false; dialog.close();
      } else error = identityError({ code: 'identity_unverified' });
    } catch (cause) {
      if (!disposed && current === revision) { error = identityError(cause); await readStatus(current, true); }
    } finally { if (!disposed && current === revision) { busy = false; pending = 0; } }
  }
  async function logout() {
    if (busy) return;
    const current = ++revision;
    busy = true; error = '';
    try {
      await accountSession.disconnect(site, nextIdentityCheck());
      if (!disposed && current === revision) { status = null; saved = false; switching = false; ready = true; }
    } catch (cause) {
      if (!disposed && current === revision) { error = identityError(cause); await readStatus(current, true); }
    } finally { if (!disposed && current === revision) { busy = false; } }
  }
  async function restore() {
    if (!ready || busy || !saved) return;
    const current = ++revision, generation = nextIdentityCheck();
    pending = generation; busy = true; error = '';
    try {
      const value = await accountSession.restore(site, generation);
      if (disposed || current !== revision) return;
      status = value;
      if (value.identity) { pending = 0; busy = false; dialog.close(); }
    } catch (cause) {
      if (!disposed && current === revision) { error = identityError(cause); await readStatus(current, true); }
    } finally { if (!disposed && current === revision) { busy = false; pending = 0; } }
  }
  function cancelPending() {
    const generation = pending;
    pending = 0; ++revision;
    if (password) password.value = '';
    if (generation) void accountSession.cancel(site, generation).catch(() => {});
  }
  function switchSite(next: Site) {
    if (busy || site === next) return;
    cancelPending();
    usernameValue = '';
    if (password) password.value = '';
    if (next === 'konachan') visitedKonachan = true;
    site = next; status = null; saved = false; switching = false; error = ''; ready = false;
    if (siteCapability(next).accountRead) void readStatus(++revision);
  }
  function close() { cancelPending(); dialog.close(); }
  onMount(() => { dialog.showModal(); if (siteCapability(site).accountRead) void readStatus(++revision); });
  onDestroy(() => { disposed = true; cancelPending(); usernameValue = ''; });
</script>

<dialog bind:this={dialog} class="favorites-panel account-login" aria-labelledby="login-title" oncancel={cancelPending} onclose={() => onclose(visitedKonachan)}>
  <div class="panel-heading">
    <h2 id="login-title">{text.accountMenu}</h2>
    <button class="circle-button" aria-label={text.close} title={text.close} onclick={close}><Icon name="close" size={18} /></button>
  </div>
  <div class="site-switch login-site-switch" role="group" aria-label={text.site}>
    {#each ['yandere', 'konachan'] as value}
      <button type="button" data-setting="account-login-site" data-site={value} aria-pressed={site === value} disabled={busy}
        onclick={() => switchSite(value as Site)}>{value === 'yandere' ? 'Yande.re' : 'Konachan'}</button>
    {/each}
  </div>
  {#if !siteCapability(site).accountRead}<p class="notice">{text.accountSiteUnavailable}</p>
  {:else}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if !ready}
      {#if error}<button onclick={() => { error = ''; void readStatus(++revision); }}>{text.retry}</button>
      {:else}<p class="notice" role="status"><StatusTone label={text.loading} /></p>{/if}
    {:else if !status?.identity || switching}
      <form use:guardFormComposition onsubmit={connect} autocomplete="off">
        <label>{text.accountUsername}<input bind:value={usernameValue} data-setting="account-read-username" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="128" required disabled={busy} /></label>
        <label>{text.accountPassword}<input bind:this={password} data-setting="account-read-password" type="password" autocomplete="off" maxlength="1024" required disabled={busy} /></label>
        <label class="remember" title={text.rememberLogin}><input type="checkbox" bind:checked={remember} disabled={busy || !platformCapability().secureStorage} />{text.rememberLoginShort}</label>
        <div class="actions"><button class="primary-button" data-action="connect-account-read" disabled={busy}><BusyLabel label={text.accountReadConnect} busy={busy} message={text.loggingIn} /></button>{#if switching}<button type="button" disabled={busy} onclick={() => { if (password) password.value = ''; switching = false; }}>{text.cancel}</button>{/if}</div>
      </form>
    {:else}
      <p data-status="account-read-connected">{text.accountReadConnected}：{status.identity.username}</p>
      <div class="actions"><button data-action="switch-account-read" disabled={busy} onclick={() => { switching = true; }}>{text.accountReadSwitch}</button><button data-action="disconnect-account-read" disabled={busy} onclick={logout}>{text.accountReadLogout}</button></div>
    {/if}
    <p class="login-memory notice">{site === 'konachan' ? text.konachanApiLoginMemory : text.apiLoginMemory}</p>
    {#if isElectron() && !status?.identity}
      <details class="login-recovery"><summary>{text.loginRecovery}</summary>
        {#if site === 'konachan'}
          <KonachanAccess titleId="konachan-login-access-title" disabled={busy} allowClose={false} onready={() => { if (busy || disposed) return; error = ''; if (saved) void restore(); else void readStatus(++revision, true); }} />
        {/if}
        {#if saved}<button type="button" disabled={busy || !ready} onclick={restore}>{text.restoreSavedLogin}</button>{/if}
        <button type="button" data-action="retry-api-login-cleanup" disabled={busy} onclick={logout}>{text.apiClearLogin}</button>
      </details>
    {/if}
  {/if}
</dialog>

<style>
  .account-login { width: min(420px, calc(100vw - 32px)); padding: 24px; }
  .login-site-switch { margin-bottom: 16px; }
  .login-memory { font-size: 12px; line-height: 1.7; margin: 20px 0 0; }
  .login-recovery { margin-top: 16px; border-top: 1px solid var(--border); padding-top: 12px; }
  .login-recovery summary { color: var(--muted); cursor: pointer; font-size: 12px; }
  .primary-button { flex: 1; min-height: 40px; }
  form { display: grid; gap: 16px; }
  input:not([type="checkbox"]) { width: 100%; }
  .remember, .actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .remember { width: fit-content; }
</style>
