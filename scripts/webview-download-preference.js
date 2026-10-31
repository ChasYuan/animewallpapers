// ANIMEWALLPAPER_DOWNLOAD_PREFERENCE_UI_V1：真实本地偏好及保存命令IPC；Rust测试构建返回可辨识拒绝，列表用离线样本，不访问源站。
(async () => {
  const mode = __DOWNLOAD_PREFERENCE_MODE__, original = window.__TAURI_INTERNALS__.invoke;
  const saves = [];
  const capture = async (variant,count) => {
    await new Promise(requestAnimationFrame);
    await wait(()=>document.querySelector('[data-save-status]')?.textContent.includes('保存请求的结果尚未确认') && !button('save-preferred').disabled);
    saves.push('save_post_'+variant);assert(saves.length===count);
  };
  const button = name => document.querySelector(`[data-action="${name}"]`);
  const assert = value => { if (!value) throw new Error('preference_assertion'); };
  const wait = async fn => {
    const until = performance.now()+15000;
    while (!await fn()) { if (performance.now()>until) throw new Error('preference_timeout'); await new Promise(r=>setTimeout(r,50)); }
  };
  const choose = async variant => {
    stage+='-choose-open';button('downloads').click();
    await wait(()=>document.querySelector('[data-setting="download-preference"]')?.disabled===false);
    const select=document.querySelector('[data-setting="download-preference"]');
    select.focus();
    select.value=variant;select.dispatchEvent(new Event('change',{bubbles:true}));
    stage+='-choose-save';await wait(async()=>await original('get_download_preference')===variant && !select.disabled);
    assert(select.value===variant && !document.querySelector('.download-panel [role="alert"]'));
    await wait(()=>document.activeElement===document.querySelector('[data-status="download-opened"]'));
    button('close-downloads').click();await wait(()=>!document.querySelector('.download-panel[open]'));
  };
  const open = async () => {
    stage+='-grid';await wait(()=>document.querySelector('.post-card img[data-decoded="true"]'));
    stage+='-viewer';document.querySelector('.post-card button.preview').click();
    await wait(()=>document.querySelector('.image-viewer[open]') && button('save-preferred') && button('save-preferred').textContent.includes('）'));
  };
  const close = async () => {stage+='-close';button('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer'));};
  const shortcut = (repeat=false) => document.querySelector('.image-viewer').dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,repeat,bubbles:true,cancelable:true}));
  let passed=false,stage=mode+'-ready',diagnostic='';
  try {
    await wait(()=>button('downloads') && !button('downloads').disabled);
    assert(await original('get_download_preference') === (mode.endsWith('restart') ? 'jpeg' : 'preview'));
    const site=document.querySelector('[data-setting="site"]');site.value='yandere';site.dispatchEvent(new Event('change',{bubbles:true}));
    // 先提交换站后的loading DOM，不能以旧的可点击状态对已禁用按钮发click。
    await new Promise(requestAnimationFrame);
    if (!mode.endsWith('restart')) {
      stage=mode+'-offline';await choose('sample');await open();
      assert(button('save-preferred').disabled);shortcut();await new Promise(r=>setTimeout(r,100));assert(saves.length===0);await close();
    }
    stage=mode+'-explicit-live-entry';await wait(()=>button('go-live')&&!button('go-live').disabled);
    assert(document.querySelector('[data-setting="mode"]').value==='offline');
    button('go-live').click();
    stage=mode+'-live-list';await wait(()=>document.querySelector('[data-connection="api"]') && document.querySelector('.post-card[data-sample-download="true"] img[data-decoded="true"]'));
    assert(!button('go-live')&&document.querySelector('[data-setting="mode"]').value==='live');
    if (mode.endsWith('restart')) {
      stage=mode+'-restored';await open();assert(button('save-preferred').textContent.includes('JPEG') && !button('save-preferred').disabled);
      shortcut();await capture('jpeg',1);await close();
    } else {
      stage=mode+'-sample-open';await open();assert(!button('save-preferred').disabled);
      stage=mode+'-sample-button';button('save-preferred').click();await capture('sample',1);
      shortcut(true);await new Promise(r=>setTimeout(r,100));
      stage=mode+'-sample-key';shortcut();await new Promise(r=>setTimeout(r,100));await capture('sample',2);await close();
      stage=mode+'-unavailable';await choose('original');await open();assert(button('save-preferred').disabled && document.querySelector('[data-preferred-unavailable]'));
      shortcut();await new Promise(r=>setTimeout(r,100));assert(saves.length===2);
      button('save-preview').click();await new Promise(requestAnimationFrame);await wait(()=>document.querySelector('[data-save-status]')?.textContent.includes('保存请求的结果尚未确认'));saves.push('save_post_preview');await close();
      stage=mode+'-jpeg';await choose('jpeg');await open();button('save-preferred').click();await capture('jpeg',4);await close();
    }
    assert((await original('get_download_tasks',{before:null})).items.length===0);
    assert((await original('preview_read_stats')).networkAttempts===0 && document.visibilityState==='visible');
    passed=true;stage=mode+'-complete';
  } catch (error) {passed=false;if (['preference_assertion','preference_timeout'].includes(error?.message)) stage+='-'+error.message;
    diagnostic=JSON.stringify({saves,preferenceSelect:document.querySelector('[data-setting="download-preference"]')?.value,
      mode:document.querySelector('[data-setting="mode"]')?.value,site:document.querySelector('[data-setting="site"]')?.value,
      connection:document.querySelector('[data-connection]')?.dataset.connection,loading:document.querySelector('.grid-viewport')?.getAttribute('aria-busy'),
      cards:document.querySelectorAll('.post-card').length,sampleCards:document.querySelectorAll('.post-card[data-sample-download="true"]').length,
      decoded:document.querySelectorAll('.post-card img[data-decoded="true"]').length,disabled:button('save-preferred')?.disabled,viewerCount:document.querySelectorAll('.image-viewer').length,
      alerts:[...document.querySelectorAll('[role="alert"]')].map(x=>x.textContent?.slice(0,150))});}
  await original('finish_smoke',{report:{passed,mode:'offline',posts:saves.length,decoded:0,stage,alert:diagnostic,connection:'synthetic-save-routing-real-preference-storage'}});
})();
