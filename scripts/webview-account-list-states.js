// ANIMEWALLPAPER_ACCOUNT_PAGE_READ_TRANSITION_V1 ANIMEWALLPAPER_ACCOUNT_LIST_STATES_V1 ANIMEWALLPAPER_ACCOUNT_CONNECT_RECONCILE_V1 ANIMEWALLPAPER_ACCOUNT_LIST_RESULT_FOCUS_V1：合成身份／镜像与本地输入拒绝，零源站。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke, pause = ms => new Promise(resolve => setTimeout(resolve,ms));
  const action = name => document.querySelector(`[data-action="${name}"]`);
  const status = name => document.querySelector(`[data-status="account-list-${name}"]`);
  const rows = () => [...document.querySelectorAll('[data-account-post-id]')];
  const configure = (failure=false,delayed=false) => invoke('configure_verification_smoke',{outcome:'highestScoreConfirmed',failure,delayed});
  const wait = async condition => {
    const until = performance.now()+12000;
    while (!await condition()) { if(performance.now()>until) throw new Error('account-list-timeout'); await pause(30); }
  };
  const idle = async () => { await pause(0); await wait(() => action('reload-account-mirror') && !action('reload-account-mirror').disabled); };
  const reload = async () => { action('reload-account-mirror').focus();action('reload-account-mirror').click(); await idle();await pause(70); };
  const site = () => document.querySelector('[data-setting="account-read-site"]');
  let stage='account-list-ready',checks=0,passed=false,diagnostic='';
  const assert = value => { if(!value) throw new Error('account-list-assertion'); ++checks; };
  try {
    await wait(() => action('account-collections') && !action('account-collections').disabled);
    // ANIMEWALLPAPER_ACCOUNT_INITIAL_STATUS_V1：本机身份读回前不显示未连接表单。
    stage='account-initial-status-pending';
    await invoke('configure_account_transition_smoke',{control:'delayStatus'});
    action('account-collections').click();
    await wait(() => document.querySelector('.account-read'));
    assert(!action('connect-account-read') && !document.querySelector('[data-status="account-read-connected"]') && !rows().length);
    assert(document.querySelector('[data-status="account-state-loading"]'));
    await idle();assert(rows().length===24&&!document.querySelector('[data-status="account-state-loading"]'));
    stage='account-initial-status-close-late';
    action('close-account-read').click();await wait(() => !document.querySelector('.account-read'));
    await invoke('configure_account_transition_smoke',{control:'delayStatus'});action('account-collections').click();
    await wait(() => document.querySelector('[data-status="account-state-loading"]'));
    site().value='konachan';site().dispatchEvent(new Event('change',{bubbles:true}));await pause(550);
    assert(!rows().length && !action('connect-account-read') && !document.querySelector('[data-status="account-state-loading"]'));
    site().value='yandere';site().dispatchEvent(new Event('change',{bubbles:true}));await idle();
    action('close-account-read').click();await wait(() => !document.querySelector('.account-read'));
    await configure(true,true); action('account-collections').click();
    await wait(() => status('loading'));
    assert(!status('empty') && !rows().length);
    await idle(); assert(status('error') && !status('empty') && !status('stale'));
    stage='account-list-retry'; await configure(); await reload();
    assert(rows().length===24 && !status('error') && !action('account-mirror-next').disabled);
    stage='account-page-active-focus';
    await configure(false,true);action('account-mirror-next').focus();action('account-mirror-next').click();
    await wait(()=>status('loading'));site().focus();await pause(40);
    const panel=document.querySelector('.account-read'),scroll=panel.scrollTop;
    await idle();assert(rows().length===2 && document.activeElement===site() && Math.abs(panel.scrollTop-scroll)<2);
    stage='account-page-first-previous';
    await configure();action('account-mirror-previous').focus();action('account-mirror-previous').click();await idle();
    await wait(()=>rows().length===24 && rows()[0].getBoundingClientRect().top>=panel.getBoundingClientRect().top+2 && rows()[0].getBoundingClientRect().top<document.querySelector('[data-account-pagination-footer]').getBoundingClientRect().top-20);
    assert(rows().length===24 && rows()[0].getBoundingClientRect().top<document.querySelector('[data-account-pagination-footer]').getBoundingClientRect().top-20);
    // ANIMEWALLPAPER_ACCOUNT_FORM_COMPOSITION_V1：一次性假登录，不转发输入或认证源站。
    let compositionChecked=false;
    const syntheticConnect=async()=>{
      await wait(()=>action('connect-account-read')&&!action('connect-account-read').disabled);
      await invoke('configure_account_transition_smoke',{control:'acceptLogin'});
      const username=document.querySelector('[data-setting="account-read-username"]'),password=document.querySelector('[data-setting="account-read-password"]');
      username.value='synthetic_user';password.value='synthetic_not_a_secret';
      if(!compositionChecked){
        stage='account-form-composition';
        assert(!action('connect-account-read').disabled);
        const form=username.closest('form');
        const submit=()=>form.dispatchEvent(new SubmitEvent('submit',{bubbles:true,cancelable:true,submitter:action('connect-account-read')}));
        for(const field of [username,password]){
          field.focus();field.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));submit();await pause(50);
          assert(document.querySelector('[data-setting="account-read-password"]')===password&&password.value==='synthetic_not_a_secret'&&!action('connect-account-read').disabled);
          field.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));
          const lateConfirm=new KeyboardEvent('keydown',{key:'Enter',keyCode:229,isComposing:true,bubbles:true,cancelable:true});
          if(field.dispatchEvent(lateConfirm))submit();await pause(50);
          assert(document.querySelector('[data-setting="account-read-password"]')===password&&password.value==='synthetic_not_a_secret');
          const confirm=new KeyboardEvent('keydown',{key:'Enter',keyCode:229,isComposing:false,bubbles:true,cancelable:true});
          if(field.dispatchEvent(confirm))submit();await pause(50);
          assert(document.querySelector('[data-setting="account-read-password"]')===password&&password.value==='synthetic_not_a_secret');
        }
        compositionChecked=true;
      }
      action('connect-account-read').dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}));
      action('connect-account-read').click();await idle();
      assert(rows().length===24&&!status('loading')&&!document.querySelector('[data-status="account-backend-pending"]'));
    };
    stage='account-page-switch-while-reading';
    await configure(false,true);action('reload-account-mirror').click();await wait(()=>status('loading'));
    action('switch-account-read').click();await wait(()=>action('connect-account-read'));
    await syntheticConnect();await configure();
    stage='account-page-logout-while-reading';
    await configure(false,true);action('reload-account-mirror').click();await wait(()=>status('loading'));
    action('disconnect-account-read').click();await wait(()=>action('connect-account-read')&&!action('connect-account-read').disabled);
    await syntheticConnect();await configure();
    // ANIMEWALLPAPER_ACCOUNT_SCOPE_MISMATCH_V1：当前请求的不符代次必须明确报错。
    stage='account-list-current-scope-mismatch';
    await invoke('configure_account_transition_smoke',{control:'wrongMirrorSession'});await reload();
    assert(rows().length===24 && status('error') && status('stale') && !status('empty'));
    await invoke('configure_account_transition_smoke',{control:'reset'});await reload();
    assert(rows().length===24&&!status('error'));
    // ANIMEWALLPAPER_ACCOUNT_SCAN_SEEN_V1：旧镜像不冒充当前会话已读取的集合条目。
    stage='account-list-old-scan';
    await invoke('configure_account_transition_smoke',{control:'oldMirrorScan'});await reload();
    assert(rows().length===24 && document.querySelectorAll('[data-status="account-row-old-scan"]').length===24);
    assert(!document.querySelector('[data-status="account-row-current-scan"]'));
    await invoke('configure_account_transition_smoke',{control:'reset'});await reload();
    assert(document.querySelectorAll('[data-status="account-row-current-scan"]').length===24 && !document.querySelector('[data-status="account-row-old-scan"]'));
    stage='account-list-pending-authority';
    action('close-account-read').click();await wait(()=>!document.querySelector('.account-read'));
    await invoke('configure_account_transition_smoke',{control:'pendingStatus'});
    action('account-collections').click();await idle();
    await wait(()=>document.querySelectorAll('[data-status="account-row-scan-unconfirmed"]').length===24);
    assert(!document.querySelector('[data-status="account-row-current-scan"]') && document.querySelector('[data-status="account-backend-pending"]') && rows().every(row=>row.querySelector('[data-action="open-account-post"]').disabled));
    action('account-mirror-next').click();await idle();
    assert(rows().length===2&&rows()[0].dataset.accountPostId==='2');
    await invoke('configure_account_transition_smoke',{control:'reset'});
    await wait(()=>document.querySelectorAll('[data-status="account-row-current-scan"]').length===2);
    assert(!document.querySelector('[data-status="account-row-scan-unconfirmed"]')&&!action('account-mirror-previous').disabled);
    action('account-mirror-previous').click();await idle();
    stage='account-list-same-page-loading';const rowHeight=rows()[0].getBoundingClientRect().height;
    await configure(false,true); action('reload-account-mirror').click();
    await wait(() => status('loading')); assert(rows().length===24 && !status('empty'));
    assert(!document.querySelector('[data-status="account-row-current-scan"]') && document.querySelectorAll('[data-status="account-row-scan-unconfirmed"]').length===24 && Math.abs(rows()[0].getBoundingClientRect().height-rowHeight)<1);
    await idle();
    stage='account-list-same-page-failure'; await configure(true); await reload();
    assert(rows().length===24 && status('error') && status('stale') && !status('empty'));
    assert(document.activeElement===status('error'));
    assert(!document.querySelector('[data-status="account-row-current-scan"]') && [...document.querySelectorAll('[data-status="account-row-scan-unconfirmed"]')].every(node=>getComputedStyle(node).visibility==='hidden'&&node.getAttribute('aria-hidden')==='true'));
    stage='account-list-next-page-failure'; await configure(); await reload(); await configure(true);
    action('account-mirror-next').focus();action('account-mirror-next').click(); await idle();
    assert(!rows().length && status('error') && !status('stale') && !status('empty'));
    await wait(()=>document.activeElement===status('error'));
    stage='account-list-retry-current-page'; await configure(); await reload();
    assert(rows().length===2 && rows()[0].dataset.accountPostId==='2' && !action('account-mirror-previous').disabled);
    assert(document.activeElement===rows()[0].querySelector('[data-action="open-account-post"]'));
    stage='account-list-second-page-stale'; await configure(true); await reload();
    assert(rows().length===2 && status('error') && status('stale'));
    stage='account-list-previous'; await configure(); action('account-mirror-previous').focus();action('account-mirror-previous').click(); await idle();
    assert(rows().length===24 && action('account-mirror-previous').disabled && !status('error'));
    await wait(()=>document.activeElement===rows()[0].querySelector('[data-action="open-account-post"]'));
    const focusedBounds=document.activeElement.getBoundingClientRect(),pageBounds=document.querySelector('.account-read').getBoundingClientRect();
    assert(focusedBounds.top>=pageBounds.top&&focusedBounds.bottom<=pageBounds.bottom);
    stage='account-list-active-focus';await configure(false,true);
    action('reload-account-mirror').focus();action('reload-account-mirror').click();await wait(()=>status('loading'));site().focus();
    await idle();await pause(80);assert(document.activeElement===site());
    await configure();
    stage='account-list-switch-late'; await configure(true,true); action('reload-account-mirror').click(); await wait(() => status('loading'));
    site().value='konachan';site().dispatchEvent(new Event('change',{bubbles:true}));await pause(500);
    assert(!rows().length && !document.querySelector('[data-status="account-read-connected"]'));
    await configure();site().value='yandere';site().dispatchEvent(new Event('change',{bubbles:true}));await idle();
    assert(rows().length===24 && !status('error') && !status('stale'));
    stage='account-list-close-late';await configure(true,true);action('reload-account-mirror').click();await wait(() => status('loading'));
    action('close-account-read').click();await wait(() => !document.querySelector('.account-read'));
    await configure();action('account-collections').click();await idle();await pause(500);
    assert(rows().length===24 && !status('error') && !status('stale'));
    stage='account-list-connect-input-failure';
    const before=await invoke('get_account_read_status',{site:'yandere'});
    action('switch-account-read').click(); await pause(0);
    const username=document.querySelector('[data-setting="account-read-username"]');
    const password=document.querySelector('[data-setting="account-read-password"]');
    username.value=' synthetic_user'; password.value='synthetic_not_a_secret';
    action('restore-account-mirror').click();
    await wait(() => action('restore-account-mirror') && !action('restore-account-mirror').disabled && document.querySelector('.account-read [role="alert"]'));
    assert(document.querySelector('[data-status="account-read-connected"]') && rows().length===24 && password.value==='');
    const after=await invoke('get_account_read_status',{site:'yandere'});
    assert(after.sessionGeneration===before.sessionGeneration && after.identity.remoteUserId===before.identity.remoteUserId);
    action('switch-account-read').click(); await pause(0);
    for (const operation of ['logout', 'cancel']) {
      for (const lost of [false, true]) {
        stage=`account-transition-${operation}-${lost ? 'lost' : 'rejected'}`;
        await invoke('configure_account_transition_smoke', {control:'reset'});
        await configure();
        action('close-account-read').click(); await wait(() => !document.querySelector('.account-read'));
        action('account-collections').click(); await idle();
        assert(rows().length===24 && document.querySelector('[data-status="account-read-connected"]'));
        const control=operation==='logout' ? (lost?'lostLogout':'rejectLogout') : (lost?'lostCancel':'rejectCancel');
        await invoke('configure_account_transition_smoke', {control});
        if(operation==='logout') action('disconnect-account-read').click();
        else {
          await configure(false,true);
          document.querySelector('[data-account-samples]').open=true;
          const field=document.querySelector('[data-setting="account-sample-id"]');
          field.value='26';field.dispatchEvent(new Event('input',{bubbles:true}));
          action('probe-account-post').click();await wait(() => action('cancel-account-read'));
          action('cancel-account-read').click();
        }
        await wait(() => document.querySelector('.account-read [role="alert"]') && !site().disabled);
        if(lost) assert(!document.querySelector('[data-status="account-read-connected"]') && !rows().length && action('connect-account-read'));
        else assert(document.querySelector('[data-status="account-read-connected"]') && rows().length===24 && !status('error') && !status('empty'));
        await pause(650);
        assert(!document.querySelector('[data-status="account-sample"]') && !action('cancel-account-read')
          && Boolean(document.querySelector('[data-status="account-read-connected"]'))===!lost);
      }
    }
    stage='account-transition-status-unknown';
    await invoke('configure_account_transition_smoke',{control:'reset'});await configure();
    action('close-account-read').click();await wait(() => !document.querySelector('.account-read'));
    action('account-collections').click();await idle();
    await invoke('configure_account_transition_smoke',{control:'rejectLogout'});
    await invoke('configure_account_transition_smoke',{control:'rejectStatus'});
    action('disconnect-account-read').click();
    await wait(() => document.querySelector('.account-read [role="alert"]') && !site().disabled);
    assert(!rows().length && !document.querySelector('[data-status="account-read-connected"]')
      && !action('connect-account-read') && action('retry-account-status') && document.querySelector('[data-status="account-state-unknown"]'));
    stage='account-transition-status-retry-failure';
    await invoke('configure_account_transition_smoke',{control:'rejectStatus'});
    action('retry-account-status').click();await pause(0);await wait(() => !action('retry-account-status').disabled);
    assert(document.querySelector('[data-status="account-state-unknown"]') && !rows().length && !action('connect-account-read'));
    stage='account-transition-status-retry-restored';
    action('retry-account-status').click();await idle();
    assert(rows().length===24 && document.querySelector('[data-status="account-read-connected"]')
      && !document.querySelector('[data-status="account-state-unknown"]') && !document.querySelector('.account-read [role="alert"]'));
    stage='account-transition-initial-status-failure';
    action('close-account-read').click();await wait(() => !document.querySelector('.account-read'));
    await invoke('configure_account_transition_smoke',{control:'rejectStatus'});
    action('account-collections').click();await wait(() => action('retry-account-status'));
    assert(!rows().length && !action('connect-account-read') && !document.querySelector('[data-status="account-read-connected"]'));
    action('retry-account-status').click();await idle();
    assert(rows().length===24 && !document.querySelector('[data-status="account-state-unknown"]'));
    stage='account-list-empty-focus';action('close-account-read').click();await wait(()=>!document.querySelector('.account-read'));
    const rating=document.querySelector('[data-setting="rating"]');rating.value='explicit';rating.dispatchEvent(new Event('change',{bubbles:true}));
    await pause(0);await wait(()=>!rating.disabled);action('account-collections').click();await idle();
    assert(status('empty')&&!rows().length);await reload();assert(document.activeElement===status('empty'));
    action('close-account-read').click();await wait(()=>!document.querySelector('.account-read'));
    rating.value='all';rating.dispatchEvent(new Event('change',{bubbles:true}));await pause(0);await wait(()=>!rating.disabled);
    action('account-collections').click();await idle();assert(rows().length===24);
    stage='account-transition-successful-logout';
    action('disconnect-account-read').click();await wait(() => action('connect-account-read') && !action('connect-account-read').disabled);
    assert(!rows().length && !action('retry-account-status') && !document.querySelector('[data-status="account-read-connected"]')
      && !document.querySelector('.account-read [role="alert"]'));
    assert((await invoke('preview_read_stats')).networkAttempts===0 && document.visibilityState==='visible');
    action('close-account-read').click();await wait(() => !document.querySelector('.account-read'));
    passed=true;stage='account-list-states-complete';
  } catch(error) {
    diagnostic=JSON.stringify({message:String(error?.message).slice(0,160),rows:rows().length,error:status('error')?.textContent,site:site()?.value,activeTag:document.activeElement?.tagName,activeSetting:document.activeElement?.getAttribute('data-setting'),activeAction:document.activeElement?.getAttribute('data-action'),panelTop:document.querySelector('.account-read')?.getBoundingClientRect().top,firstTop:rows()[0]?.getBoundingClientRect().top,scroll:document.querySelector('.account-read')?.scrollTop});
  }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:checks,decoded:0,stage,alert:diagnostic,connection:'synthetic-account-mirror-page-faults-no-source-write'}});
})();
