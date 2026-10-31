// ANIMEWALLPAPER_IMAGE_TAG_SEARCH_V1：独立离线数据／合成账号；真实DOM和IPC，不访问源站。
// ANIMEWALLPAPER_VARIANT_CAPABILITY_V1：版本提示、窄窗主题与展开零额外图片请求。
(async () => {
  const invoke=window.__TAURI_INTERNALS__.invoke, pause=ms=>new Promise(r=>setTimeout(r,ms));
  const action=name=>document.querySelector(`[data-action="${name}"]`);
  const field=name=>document.querySelector(`[data-setting="${name}"]`);
  const card=()=>document.querySelector('[data-grid-index="0"]');
  const wait=async test=>{const until=performance.now()+10000;while(!await test()){if(performance.now()>until)throw new Error('tag-search-timeout');await pause(25);}};
  let passed=false,checks=0,stage='tag-search-ready',diagnostic='';
  const assert=value=>{if(!value)throw new Error('tag-search-assertion');++checks;};
  const idle=async()=>{await pause(0);await wait(()=>!action('refresh-list').disabled);};
  const open=async button=>{button.focus();button.click();await wait(()=>document.querySelector('.image-viewer img[data-decoded="true"]'));await wait(()=>!action('toggle-favorite').disabled);};
  const tag=()=>[...document.querySelectorAll('.image-viewer .tag-chip')].find(button=>button.textContent.startsWith('tattoo'));
  const apply=async()=>{await wait(()=>tag());tag().focus();tag().click();await wait(()=>!document.querySelector('.image-viewer'));await idle();await pause(100);};
  const landed=async selector=>{assert(document.activeElement===document.querySelector(selector));const spec=(await invoke('get_settings')).lastSearch;assert(spec.tags.join(',')==='tattoo'&&spec.rating==='safe');assert(!document.querySelector('dialog[open]'));};
  try {
    await wait(()=>card()&&!action('refresh-list').disabled);
    field('rating').value='safe';field('rating').dispatchEvent(new Event('change',{bubbles:true}));await idle();
    stage='tag-search-grid';await open(card());
    stage='variant-capability-offline';
    const before=await invoke('preview_read_stats'),image=document.querySelector('.image-viewer img').src;
    document.querySelector('[data-file-variants]').open=true;
    assert(document.querySelectorAll('[data-variant-capability]').length===4);
    assert([...document.querySelectorAll('[data-variant-capability] [data-variant-save]')].every(node=>node.textContent.includes('离线模式不可用')));
    assert(document.querySelector('[data-variant-capability="preview"] [data-variant-view]').textContent.includes('基础预览'));
    const originalTheme=document.documentElement.dataset.theme;
    await invoke('resize_layout_smoke',{width:400,height:700});await pause(150);
    for(const theme of ['light','dark']){
      document.documentElement.dataset.theme=theme;await pause(50);
      const availability=document.querySelector('.variant-availability');availability.scrollIntoView({block:'nearest'});
      assert(availability.scrollWidth<=availability.clientWidth+1&&document.documentElement.scrollWidth<=innerWidth+1);
      assert(document.querySelector('.viewer-stage').clientHeight>=120);
    }
    document.documentElement.dataset.theme=originalTheme;
    assert(document.querySelector('.image-viewer img').src===image&&document.querySelectorAll('.image-viewer img').length===1&&(await invoke('preview_read_stats')).networkAttempts===before.networkAttempts);
    action('toggle-favorite').click();await wait(()=>!action('toggle-favorite').disabled&&action('toggle-favorite').getAttribute('aria-pressed')==='true');
    await apply();await landed('[data-grid-index="0"]');
    stage='tag-search-favorite';action('local-favorites').focus();action('local-favorites').click();await wait(()=>action('reopen-favorite')&&!action('reopen-favorite').disabled);
    await open(action('reopen-favorite'));await apply();await landed('[data-grid-index="0"]');
    stage='tag-search-history';action('view-history').focus();action('view-history').click();await wait(()=>action('reopen-history-post')&&!action('reopen-history-post').disabled);
    await open(action('reopen-history-post'));await apply();await landed('[data-grid-index="0"]');
    stage='tag-search-account';action('account-collections').focus();action('account-collections').click();await wait(()=>action('open-account-post')&&!action('open-account-post').disabled);
    await open(action('open-account-post'));await apply();await landed('[data-grid-index="0"]');
    const favorite=async()=>{action('local-favorites').focus();action('local-favorites').click();await wait(()=>action('reopen-favorite')&&!action('reopen-favorite').disabled);await open(action('reopen-favorite'));};
    const fault=control=>invoke('list_smoke_state',{control});
    stage='tag-search-empty';
    const width=field('width-min');width.value='100000';width.dispatchEvent(new Event('input',{bubbles:true}));width.closest('form').requestSubmit();await idle();
    await favorite();await apply();await landed('[data-status="empty-list"]');
    assert((await invoke('get_settings')).lastSearch.width.min===100000);
    action('clear-search-filters').click();await idle();
    stage='tag-search-user-focus';await favorite();await fault('delayReply');
    tag().focus();tag().click();await wait(()=>action('stop-list'));field('search').focus();await idle();await pause(100);
    assert(document.activeElement===field('search'));
    stage='tag-search-stale';await favorite();await fault('delayReply');
    tag().focus();tag().click();await wait(()=>action('stop-list'));
    field('search').value='no_such_tag';field('search').dispatchEvent(new Event('input',{bubbles:true}));field('search').focus();field('search').closest('form').requestSubmit();
    await wait(()=>document.querySelector('[data-status="empty-list"]')&&!action('refresh-list').disabled);await pause(500);
    assert((await invoke('get_settings')).lastSearch.tags.join(',')==='no_such_tag'&&!card());
    stage='tag-search-error';await favorite();await fault('delayReply');
    tag().focus();tag().click();await wait(()=>action('stop-list'));await fault('rejectCancel');action('stop-list').focus();action('stop-list').click();
    await wait(()=>document.querySelector('[data-status="list-error"]'));await pause(500);
    assert(document.activeElement===document.querySelector('[data-status="list-error"]')&&!card());
    stage='variant-capability-live-declaration';action('clear-search-filters').click();await idle();action('go-live').click();
    await wait(()=>document.querySelector('[data-connection="api"]')&&card());await open(card());
    document.querySelector('[data-file-variants]').open=true;
    assert(document.querySelector('[data-variant-capability="original"] [data-variant-view]').textContent.includes('声明不完整或无效'));
    assert(document.querySelector('[data-variant-capability="preview"] [data-variant-save]').textContent.includes('可提交保存'));
    assert([...document.querySelectorAll('[data-variant-capability]')].every(node=>!node.textContent.includes('离线模式不可用')));
    assert((await invoke('preview_read_stats')).networkAttempts===0);
    assert(document.visibilityState==='visible');passed=true;stage='image-tag-search-complete';
  } catch(error) {diagnostic=JSON.stringify({message:String(error?.message),active:document.activeElement?.outerHTML?.slice(0,240),dialogs:document.querySelectorAll('dialog[open]').length,capabilities:[...document.querySelectorAll('[data-variant-capability]')].map(node=>node.textContent)});}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'offline-image-tag-focus'}});
})();
