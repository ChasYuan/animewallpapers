// ANIMEWALLPAPER_ACCOUNT_PREVIEWS_LIVE_V1：合成账号镜像许可，单张Safe真实匿名API／CDN；不认证，不写源站。
(async () => {
  const invoke=window.__TAURI_INTERNALS__.invoke,action=name=>document.querySelector(`[data-action="${name}"]`);
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async condition=>{const end=Date.now()+45000;while(!await condition()){if(Date.now()>end)throw new Error('account_live_timeout');await pause(50);}};
  const assert=value=>{if(!value)throw new Error('account_live_assertion');};
  let stage='account-preview-live-ready',passed=false,metrics=null;
  try {
    await wait(()=>action('settings')&&document.querySelector('img[data-decoded="true"]'));
    assert(document.visibilityState==='visible');
    action('settings').click();const rating=document.querySelector('[data-setting="rating"]');
    rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
    await wait(async()=>(await invoke('get_settings')).rating==='safe'&&!rating.disabled);
    assert(document.querySelector('[data-setting="mode"]').value==='offline');
    document.querySelector('.settings-panel').close();
    await wait(()=>action('account-collections')&&!action('account-collections').disabled);
    await invoke('seed_account_preview_smoke');action('account-collections').click();
    await wait(()=>document.querySelector('[data-account-post-id="1270237"]')&&!action('load-account-thumbnails').disabled);
    const before=await invoke('preview_read_stats');assert(before.networkAttempts===0);
    stage='account-preview-live-explicit';action('load-account-thumbnails').click();
    await wait(()=>document.querySelector('[data-account-thumbnail="1270237"] img[data-decoded="true"]')||document.querySelector('[data-account-thumbnail-error="1270237"]'));
    const image=document.querySelector('[data-account-thumbnail="1270237"] img[data-decoded="true"]');
    assert(image&&image.naturalWidth>0&&image.naturalHeight>0);
    const after=await invoke('preview_read_stats');assert(after.networkAttempts===1&&after.networkBytes>0);
    metrics={networkAttempts:after.networkAttempts,networkBytes:after.networkBytes,width:image.naturalWidth,height:image.naturalHeight};
    const page=await invoke('get_account_mirror',{query:{site:'yandere',sessionGeneration:1,rating:'safe',before:null}});
    assert(page.page.items.length===1&&page.page.items[0].myVote===3&&page.page.items[0].post.width===800&&page.page.items[0].post.height===600&&page.page.items[0].post.aggregateScore===10);
    stage='account-preview-live-logout';action('disconnect-account-read').click();await wait(()=>action('connect-account-read'));
    assert(!document.querySelector('[data-account-thumbnail]'));
    stage='account-previews-live-complete';passed=true;
  } catch(error) {stage+=':'+(['account_live_timeout','account_live_assertion'].includes(error?.message)?error.message:'failed');}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:passed?1:0,decoded:passed?1:0,stage,alert:'',connection:'synthetic-account-single-safe-real-anonymous-api-cdn',accountPreview:metrics}});
})();
