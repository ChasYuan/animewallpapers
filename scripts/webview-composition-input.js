// ANIMEWALLPAPER_COMPOSITION_INPUT_V1：合成键盘／八条候选夹具与真实离线补全；非实体IME验收。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke, pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!await condition()) { if (performance.now() > until) throw new Error('composition-timeout'); await pause(40); }
  };
  const input = () => document.querySelector('[data-setting="search"]');
  const stats = () => invoke('input_smoke_state');
  const type = (value, composing = false) => {
    const field = input(); field.value = value; field.setSelectionRange(value.length, value.length);
    field.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: composing ? 'insertCompositionText' : 'insertText', isComposing: composing }));
  };
  const composition = (kind, data = '') => input().dispatchEvent(new CompositionEvent('composition' + kind, { bubbles: true, data }));
  const key = (value, composing = false) => input().dispatchEvent(new KeyboardEvent('keydown', { key: value, isComposing: composing, bubbles: true, cancelable: true }));
  const submit = () => input().closest('form').dispatchEvent(new SubmitEvent('submit', { bubbles: true, cancelable: true }));
  let stage = 'composition-ready', passed = false, checks = 0, diagnostic = '';
  const assert = condition => { if (!condition) throw new Error('composition-assertion'); ++checks; };
  try {
    await wait(() => document.querySelectorAll('.post-card img[data-decoded="true"]').length === 3 && !input().disabled);
    input().focus(); type('tat');
    await wait(() => document.querySelector('[data-tag-candidate="tattoo"]'));
    // ANIMEWALLPAPER_IME_LEGACY_KEY_V1：组合先结束、确认键仍为229但isComposing=false。
    stage = 'composition-legacy-confirm-enter';
    const beforeLegacy = await stats();
    composition('start'); type('tat', true); composition('end', 'tat');
    const confirm = new KeyboardEvent('keydown', { key:'Enter', keyCode:229, isComposing:false, bubbles:true, cancelable:true });
    assert(confirm.keyCode === 229);
    // 合成keydown不触发浏览器默认提交；仅未取消时显式模拟隐式表单提交。
    if (input().dispatchEvent(confirm)) submit();
    await pause(100);
    assert((await stats()).lists === beforeLegacy.lists && input().value === 'tat');
    await wait(() => document.querySelector('[data-tag-candidate="tattoo"]'));
    const imeArrow = new KeyboardEvent('keydown', {key:'ArrowDown',keyCode:229,bubbles:true,cancelable:true});
    input().dispatchEvent(imeArrow); await pause(0);
    assert(!input().getAttribute('aria-activedescendant'));
    stage = 'composition-keyboard-candidate-visibility';
    const popup = document.querySelector('.tag-popup'), candidate = document.querySelector('[data-tag-candidate="tattoo"]');
    // 缩小真实候选容器，模拟窄屏／多行说明使选项落到可视区域之外。
    popup.style.maxHeight = '80px'; popup.querySelector('p').style.minHeight = '72px';
    popup.scrollTop = 0; await pause(40);
    assert(candidate.getBoundingClientRect().bottom > popup.getBoundingClientRect().bottom);
    const pageTop = window.scrollY;
    key('ArrowDown'); await pause(80);
    assert(candidate.getAttribute('aria-selected') === 'true' && popup.scrollTop > 0
      && candidate.getBoundingClientRect().top >= popup.getBoundingClientRect().top
      && candidate.getBoundingClientRect().bottom <= popup.getBoundingClientRect().bottom + 1
      && document.activeElement === input() && window.scrollY === pageTop);
    popup.style.maxHeight = ''; popup.querySelector('p').style.minHeight = '';
    key('Escape'); await wait(() => !document.querySelector('[data-tag-completion]'));
    type('tat'); await wait(() => document.querySelector('[data-tag-candidate="tattoo"]'));
    const before = await stats(), saved = JSON.stringify((await invoke('get_settings')).lastSearch);
    stage = 'composition-suspend';
    const stale = document.querySelector('[data-tag-candidate="tattoo"]');
    composition('start'); stale.click(); assert(input().value === 'tat');
    type('ta', true); key('ArrowDown'); key('Enter', true); assert(submit() === false);
    await pause(400);
    const during = await stats();
    assert(during.suggestions === before.suggestions && during.lists === before.lists && during.cancels > before.cancels);
    assert(!document.querySelector('[data-tag-completion]') && input().getAttribute('aria-expanded') === 'false');
    assert(JSON.stringify((await invoke('get_settings')).lastSearch) === saved);
    stage = 'composition-commit';
    type('tat', true); composition('end', 'tat');
    await wait(() => document.querySelector('[data-tag-candidate="tattoo"]'));
    assert((await stats()).suggestions === before.suggestions + 1 && (await stats()).lists === before.lists);
    key('ArrowDown'); key('Enter');
    await wait(() => input().value === 'tattoo' && !document.querySelector('[data-tag-completion]'));
    assert((await stats()).lists === before.lists);
    stage = 'composition-caret-reopen';
    input().setSelectionRange(3, 3);
    input().dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowLeft', bubbles: true }));
    await wait(() => document.querySelector('[data-tag-candidate="tattoo"]'));
    assert((await stats()).suggestions === before.suggestions + 2 && (await stats()).lists === before.lists);
    key('Escape');
    input().dispatchEvent(new KeyboardEvent('keyup', { key: 'Escape', bubbles: true }));
    await pause(250);
    assert(!document.querySelector('[data-tag-completion]') && (await stats()).suggestions === before.suggestions + 2);
    submit();
    await wait(async () => document.querySelectorAll('.post-card').length === 2 && (await invoke('get_settings')).lastSearch?.tags?.[0] === 'tattoo');
    assert((await stats()).lists === before.lists + 1);
    stage = 'composition-blur';
    input().focus(); composition('start'); type('ta', true); input().blur(); composition('end', 'ta');
    const afterCommit = await stats(); await pause(400);
    assert((await stats()).suggestions === afterCommit.suggestions && !document.querySelector('[data-tag-completion]'));
    stage = 'composition-disabled';
    input().focus(); composition('start'); type('ta', true);
    const site = document.querySelector('[data-setting="site"]');
    site.value = 'konachan'; site.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(() => input().disabled); composition('end', 'ta'); await pause(400);
    assert((await stats()).suggestions === afterCommit.suggestions && !document.querySelector('[data-tag-completion]'));
    site.value = 'yandere'; site.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(() => !input().disabled && document.querySelectorAll('.post-card').length === 3);
    input().focus(); type('tat');
    await wait(() => document.querySelector('[data-tag-candidate="tattoo"]'));
    assert((await stats()).suggestions === afterCommit.suggestions + 1);
    key('Escape'); type(''); submit();
    await wait(async () => (await invoke('get_settings')).lastSearch?.tags?.length === 0 && !document.querySelector('[data-tag-completion]'));
    assert((await invoke('preview_read_stats')).networkAttempts === 0 && document.visibilityState === 'visible');
    passed = true; stage = 'composition-input-complete';
  } catch (error) {
    if (['composition-timeout', 'composition-assertion'].includes(error?.message)) stage += '-' + error.message;
    diagnostic = JSON.stringify({ name: error?.name, message: String(error?.message).slice(0, 160),
      stats: await stats(), disabled: input()?.disabled, candidates: document.querySelectorAll('[data-tag-candidate]').length,
      viewport: {width:innerWidth,height:innerHeight,dpr:devicePixelRatio}, popup:document.querySelector('.tag-popup')?.getBoundingClientRect().toJSON(),
      active:input()?.getAttribute('aria-activedescendant'),focused:document.activeElement===input(),documentFocused:document.hasFocus(),
      last:document.querySelector('[data-tag-candidate="tattoo_fixture_7"]')?.getBoundingClientRect().toJSON() });
  }
  const calls = await stats();
  await invoke('finish_smoke', { report: { passed, mode: 'offline', posts: checks, decoded: 0, stage, alert: diagnostic, connection: `composition-suggestions-${calls.suggestions}-lists-${calls.lists}-cancels-${calls.cancels}` } });
})();
