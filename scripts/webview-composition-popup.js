// ANIMEWALLPAPER_TAG_POPUP_BOUNDS_V1：固定短窗口／八条候选夹具；合成输入，不是实体键盘验收。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async condition => {
    const until = performance.now() + 12000;
    while (!condition()) { if (performance.now() > until) throw new Error('popup-timeout'); await pause(30); }
  };
  const input = () => document.querySelector('[data-setting="search"]');
  const popup = () => document.querySelector('.tag-popup');
  const option = index => document.querySelector(`[data-tag-candidate="tattoo_fixture_${index}"]`);
  const type = value => { input().value = value; input().setSelectionRange(value.length,value.length); input().dispatchEvent(new InputEvent('input',{bubbles:true,inputType:'insertText'})); };
  const key = value => input().dispatchEvent(new KeyboardEvent('keydown',{key:value,bubbles:true,cancelable:true}));
  const visible = index => {
    const element = option(index), container = popup();
    if (!element || !container) return false;
    const rect = element.getBoundingClientRect(), bounds = container.getBoundingClientRect();
    return element.getAttribute('aria-selected') === 'true' && rect.top >= bounds.top - 1 && rect.bottom <= Math.min(innerHeight - 7,bounds.bottom) + 1;
  };
  let passed=false,checks=0,stage='popup-ready',diagnostic='';
  const assert = value => { if (!value) throw new Error('popup-assertion'); ++checks; };
  let geometry;
  try {
    await wait(() => input() && !input().disabled && document.querySelector('.post-card img[data-decoded="true"]'));
    await pause(400);
    await invoke('input_smoke_state',{expanded:true});
    input().focus(); type('tat'); await wait(() => document.querySelectorAll('[data-tag-candidate]').length===8);
    stage='popup-window-bounds';
    const rect=popup().getBoundingClientRect();
    geometry={viewport:{width:innerWidth,height:innerHeight,dpr:devicePixelRatio},popup:rect.toJSON()};
    assert(innerWidth<=400 && innerHeight<=400 && rect.top>=0 && rect.bottom<=innerHeight-7 && rect.height>50);
    const pageTop=window.scrollY;
    stage='popup-last-visible'; key('ArrowUp'); await wait(() => visible(7)); assert(visible(7));
    assert(document.activeElement===input() && window.scrollY===pageTop);
    stage='popup-first-visible'; key('ArrowDown'); await wait(() => visible(0)); assert(visible(0));
    stage='popup-close-reopen'; key('Escape'); await wait(() => !popup());
    type('ta'); await pause(50); type('tat'); await wait(() => document.querySelectorAll('[data-tag-candidate]').length===8);
    assert(popup().getBoundingClientRect().bottom<=innerHeight-7);
    input().blur(); await wait(() => !popup()); await pause(100);
    assert(input().getAttribute('aria-expanded')==='false' && window.scrollY===pageTop);
    assert((await invoke('preview_read_stats')).networkAttempts===0 && document.visibilityState==='visible');
    passed=true;stage='composition-popup-complete';
  } catch(error) {
    diagnostic=JSON.stringify({message:String(error?.message).slice(0,120),geometry,active:input()?.getAttribute('aria-activedescendant'),focused:document.activeElement===input(),documentFocused:document.hasFocus(),last:option(7)?.getBoundingClientRect().toJSON()});
  }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic||JSON.stringify(geometry),connection:'fixed-short-window-eight-synthetic-candidates-no-network'}});
})();
