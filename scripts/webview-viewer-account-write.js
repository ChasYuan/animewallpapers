// ANIMEWALLPAPER_VIEWER_ACCOUNT_WRITE_V1：当前图片复用审阅／队列界面，只调用合成IPC，不认证或联网。
(async()=>{
  const invoke=window.__TAURI_INTERNALS__.invoke,first=1270237,second=1270235;
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const viewer=()=>document.querySelector('.image-viewer');
  const action=name=>viewer()?.querySelector(`[data-action="${name}"]`)??document.querySelector(`[data-action="${name}"]`);
  const setting=name=>viewer()?.querySelector(`[data-setting="${name}"]`);
  const status=name=>viewer()?.querySelector(`[data-status="${name}"]`);
  const type=(node,value)=>{node.value=value;node.dispatchEvent(new Event('input',{bubbles:true}));};
  const wait=async condition=>{const end=performance.now()+15000;while(!await condition()){if(performance.now()>end)throw Error('viewer-write-timeout');await pause(25);}};
  let passed=false,checks=0,decoded=0,stage='viewer-write-ready',diagnostic='';
  const assert=value=>{if(!value)throw Error('viewer-write-assertion');checks++;};
  const control=value=>invoke('configure_account_vote_smoke',{control:value});
  const mirror=()=>document.querySelector(`[data-account-post-id="${first}"]`);
  const open=async id=>{
    const button=document.querySelector(`[data-account-post-id="${id}"] [data-action="open-account-post"]`);
    await wait(()=>button&&!button.disabled);button.click();
    await wait(()=>document.querySelector('.image-viewer img[data-decoded="true"]'));decoded++;
  };
  const close=async()=>{action('close-viewer').click();await wait(()=>!document.querySelector('.image-viewer'));await pause(40);};
  const read=async()=>{
    document.querySelector('[data-viewer-account-score]').open=true;
    action('read-viewer-account-score').click();await pause(0);
    await wait(()=>!action('read-viewer-account-score').disabled);
  };
  const prepare=async target=>{
    document.querySelector('.image-viewer [data-account-vote]').open=true;
    await wait(()=>!action('review-account-vote').disabled);
    setting('vote-target').value=String(target);setting('vote-target').dispatchEvent(new Event('change',{bubbles:true}));
    action('review-account-vote').click();await wait(()=>document.querySelector('[data-vote-confirmation]')&&!action('review-account-vote').disabled);
  };
  const confirm=async()=>{type(setting('vote-confirm-id'),String(first));await wait(()=>!action('confirm-account-vote').disabled);action('confirm-account-vote').click();};
  try{
    await wait(()=>action('account-collections')&&!action('account-collections').disabled);
    await control('reset');action('account-collections').click();
    await wait(()=>document.querySelector(`[data-account-post-id="${first}"]`));
    await invoke('resize_layout_smoke',{width:400,height:500});
    await open(first);await read();
    await wait(()=>setting('vote-post-id')?.value===String(first)&&!action('review-account-vote').disabled);
    assert(document.visibilityState==='visible'&&document.querySelector('[data-viewer-account-write]')&&setting('vote-post-id').value===String(first)&&setting('vote-post-id').readOnly
      &&document.querySelector('[data-viewer-account-score] > summary').textContent.includes('受控修改')
      &&viewer().scrollWidth<=viewer().clientWidth+1);
    stage='viewer-write-review-current';await prepare(3);
    assert(status('account-vote-review').textContent.includes('#'+first)&&status('account-vote-review').textContent.includes('原评分 0')&&!status('viewer-account-result'));
    stage='viewer-write-editing-shortcuts';
    for(const [node,key,extra] of [[setting('vote-confirm-id'),'0',{}],[setting('vote-confirm-id'),'ArrowRight',{shiftKey:true}],
      [setting('vote-confirm-id'),'s',{ctrlKey:true}],[setting('vote-target'),'ArrowLeft',{}]]){
      const event=new KeyboardEvent('keydown',{key,...extra,bubbles:true,cancelable:true});node.dispatchEvent(event);
      if(event.defaultPrevented)throw Error('viewer-stole-form-key');
    }
    const reset=new KeyboardEvent('keydown',{key:'0',bubbles:true,cancelable:true});viewer().dispatchEvent(reset);
    const composing=new KeyboardEvent('keydown',{key:'0',isComposing:true,bubbles:true,cancelable:true});viewer().dispatchEvent(composing);
    assert(reset.defaultPrevented&&!composing.defaultPrevented);
    type(setting('vote-confirm-id'),String(second));assert(action('confirm-account-vote').disabled);
    await confirm();await wait(()=>status('account-vote-result')&&!action('review-account-vote').disabled);
    const sent=await control('normal');assert(sent.sent===1&&sent.score===3&&!status('viewer-account-result'));
    stage='viewer-write-history-current';action('open-vote-sync-history').focus();action('open-vote-sync-history').click();
    await wait(()=>document.querySelector('[data-sync-operation-id="77"]')&&!action('refresh-sync-history').disabled);
    assert(document.querySelector('[data-sync-operation-id="77"]').textContent.includes('#'+first)&&document.querySelector('[data-sync-operation-id="77"]').dataset.syncHighlight==='true');
    action('close-sync-history').focus();action('close-sync-history').click();await wait(()=>!document.querySelector('.image-viewer .sync-history'));await pause(50);
    assert(document.activeElement===action('open-vote-sync-history'));
    stage='viewer-write-return-confirmed-mirror';await close();
    await wait(()=>mirror().textContent.includes('个人评分 3'));
    assert(!mirror().textContent.includes('待核验'));
    await open(first);await read();
    await wait(()=>setting('vote-post-id')?.value===String(first)&&!action('review-account-vote').disabled);
    stage='viewer-write-stop-unknown';await prepare(0);await control('delayed');await confirm();
    await wait(()=>action('cancel-account-vote')&&!action('cancel-account-vote').disabled);await pause(100);action('cancel-account-vote').click();
    await wait(()=>!action('review-account-vote').disabled);await pause(600);
    const stopped=await control('normal');assert(stopped.sent===2&&stopped.score===0&&status('account-vote-unconfirmed')&&!status('account-vote-result'));
    action('open-vote-sync-history').click();await wait(()=>document.querySelector('[data-sync-operation-id="77"]')&&!action('refresh-sync-history').disabled);
    assert(document.querySelector('[data-sync-operation-id="77"]').textContent.includes('#'+first)&&action('inspect-sync-operation'));
    action('close-sync-history').click();await pause(40);
    stage='viewer-write-return-unknown-mirror';await close();
    await wait(()=>mirror().textContent.includes('个人评分 3')&&mirror().textContent.includes('待核验'));
    assert(!mirror().textContent.includes('个人评分 0'));
    await open(first);await read();
    await wait(()=>setting('vote-post-id')?.value===String(first)&&!action('review-account-vote').disabled);
    stage='viewer-write-close-late-review';await control('delayedReview');
    action('review-account-vote').click();await wait(()=>action('cancel-account-vote'));await close();await pause(650);
    assert((await control('normal')).sent===2&&!document.querySelector('[data-vote-confirmation]'));
    stage='viewer-write-outside-current';await open(second);await read();
    assert(status('viewer-account-write-availability')?.textContent.includes('不在本次受控写回范围内')&&!document.querySelector('.image-viewer [data-account-vote]'));
    await close();
    stage='viewer-write-session-expired';await open(first);await read();
    await invoke('configure_verification_smoke',{outcome:'highestScoreConfirmed',failure:false,delayed:false,fault:'disconnectedStatus'});
    document.querySelector('.image-viewer [data-account-vote]').open=true;action('review-account-vote').click();
    await wait(()=>!document.querySelector('.image-viewer [data-account-vote]'));
    assert(status('viewer-account-error')&&!document.querySelector('[data-vote-confirmation]')&&(await control('normal')).sent===2);
    await close();
    assert(checks===14);passed=true;stage='account-viewer-selection-complete';
  }catch(error){diagnostic=String(error?.message).slice(0,100);}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:2,decoded,stage,alert:JSON.stringify({viewerWriteChecks:checks,diagnostic}),connection:'synthetic-account-offline-lookup'}});
})();
