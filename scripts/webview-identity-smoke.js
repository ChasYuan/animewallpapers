// 仅测试构建：不存在账号＋人工占位密码，验证真实拒绝，不使用真实凭据。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = condition => { if (!condition) throw new Error('identity_ui_assertion'); };
  const wait = async condition => {
    const until = Date.now() + 25000;
    while (Date.now() < until) { if (condition()) return; await pause(50); }
    throw new Error('identity_ui_timeout');
  };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const field = name => document.querySelector(`[data-setting="account-${name}"]`);
  const panel = () => document.querySelector('.account-panel');
  const fill = () => {
    field('username').value = 'codex_contract_missing_7b82_20261012';
    field('password').value = 'synthetic_not_a_secret';
  };
  let stage = 'identity-start', passed = false;
  try {
    await wait(() => button('account') && !button('account').disabled);
    assert(document.visibilityState === 'visible');
    await new Promise(resolve => requestAnimationFrame(resolve));
    stage = 'identity-rejection'; button('account').click(); await wait(panel);
    assert(field('password').type === 'password' && field('password').autocomplete === 'off');
    fill(); panel().querySelector('form').requestSubmit();
    assert(field('password').value === '');
    await wait(() => panel()?.querySelector('[role="alert"]'));
    assert(panel().querySelector('[role="alert"]').textContent.includes('源站拒绝'));
    assert(!panel().querySelector('[data-status="account-check"]') && field('password').value === '');
    stage = 'identity-cancel'; fill(); panel().querySelector('form').requestSubmit();
    await wait(() => button('cancel-account')); button('cancel-account').click(); await pause(100);
    assert(field('password').value === '' && !button('check-account').disabled);
    stage = 'identity-close'; fill(); panel().querySelector('form').requestSubmit();
    button('close-account').click(); await wait(() => !panel());
    button('account').click(); await wait(panel); await pause(300);
    assert(field('password').value === '' && field('username').value === '' && !panel().querySelector('[role="alert"]'));
    stage = 'identity-site-isolation';
    field('password').value = 'synthetic_not_a_secret';
    field('site').value = 'konachan'; field('site').dispatchEvent(new Event('change', { bubbles: true })); await pause(0);
    assert(field('password').value === '' && button('check-account').disabled && field('password').disabled);
    try {
      await invoke('check_account_identity', { input: { site:'konachan', username:'synthetic_user', password:'synthetic_not_a_secret' }, generation:Date.now()*1024 });
      throw new Error('identity_ui_assertion');
    } catch (cause) { assert(cause?.code === 'auth_unverified'); }
    stage = 'identity-retry';
    field('site').value = 'yandere'; field('site').dispatchEvent(new Event('change', { bubbles:true })); await pause(0);
    fill(); panel().querySelector('form').requestSubmit(); assert(field('password').value === '');
    await wait(() => panel()?.querySelector('[role="alert"]'));
    assert(panel().querySelector('[role="alert"]').textContent.includes('源站拒绝'));
    button('close-account').click(); await wait(() => !panel());
    assert(document.visibilityState === 'visible');
    stage = 'identity-complete'; passed = true;
  } catch (cause) {
    // 不输出输入或任意异常原文。
    if (['identity_ui_assertion', 'identity_ui_timeout'].includes(cause?.message)) stage += '-' + cause.message;
  }
  await invoke('finish_smoke', { report:{ passed, mode:'live', posts:0, decoded:0, stage, alert:'', connection:'identity-api-visible-dom' } });
})();
