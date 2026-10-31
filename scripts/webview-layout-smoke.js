(async()=>{
  const invoke=window.__TAURI_INTERNALS__.invoke,pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async fn=>{const until=Date.now()+15000;while(Date.now()<until){if(await fn())return;await pause(50);}throw new Error('layout-timeout');};
  const samples=[];let passed=false,stage='layout-start';
  const panels=async()=>{
    for(const selector of ['[data-action="settings"]','.app-header button[aria-label="帮助"]',
      '[data-action="saved-searches"]','[data-action="local-favorites"]','[data-action="search-history"]',
      '[data-action="view-history"]','[data-action="account"]','[data-action="account-collections"]','[data-action="downloads"]']){
      stage='layout-panel-'+selector;
      const opener=document.querySelector(selector);opener.click();
      await wait(()=>document.querySelector('dialog[open]'));
      if(document.querySelector('.help-panel[open]')){
        const version=document.querySelector('[data-app-version]');
        if(!version?.dataset.appVersion||!version.textContent.includes('animewallpapers'))throw new Error('layout-help-version-missing');
        for(const summary of document.querySelectorAll('.help-panel .help-section summary'))if(!summary.parentElement.open)summary.click();
        if(document.querySelectorAll('.help-panel details[open]').length!==3)throw new Error('layout-help-guides-missing');
      }
      await new Promise(requestAnimationFrame);
      const panel=document.querySelector('dialog[open]'),rect=panel.getBoundingClientRect();
      if(rect.left<0||rect.right>innerWidth+1||panel.scrollWidth>panel.clientWidth+1)throw new Error('layout-panel-overflow');
      const close=panel.querySelector('.panel-heading button');
      if(!close||close.disabled)throw new Error('layout-panel-close-unavailable');
      close.click();await wait(()=>!document.querySelector('dialog[open]'));
    }
  };
  try{
    await wait(()=>document.querySelectorAll('.post-card').length>0&&!document.querySelector('[data-action="latest"]').disabled);
    for(const [width,height] of [[400,400],[640,480],[900,600],[1050,700],[1100,760],[1500,950]]){
      await invoke('resize_layout_smoke',{width,height});await pause(300);
      for(const [density,theme] of [['compact','light'],['standard','dark'],['spacious','system']]){
        document.querySelector('[data-action="settings"]').click();
        for(const [key,value] of [['density',density],['theme',theme]]){
          const select=document.querySelector(`[data-setting="${key}"]`);await wait(()=>!select.disabled);
          select.value=value;select.dispatchEvent(new Event('change',{bubbles:true}));
          await wait(async()=> (await invoke('get_settings')).display[key]===value&&!select.disabled);
        }
        document.querySelector('.settings-panel').close();await pause(100);
        const controls=[...document.querySelectorAll('.app-header button,.app-header input')];
        const viewport=document.querySelector('.grid-viewport');viewport.scrollIntoView({block:'nearest'});await pause(50);
        const gridRect=viewport.getBoundingClientRect(),mainRect=document.querySelector('main').getBoundingClientRect();
        const sample={width:innerWidth,height:innerHeight,dpr:devicePixelRatio,density,theme,
          gridHeight:viewport.clientHeight,
          controls:controls.length,gridVisible:gridRect.top>=Math.max(0,mainRect.top)-1&&gridRect.bottom<=Math.min(innerHeight,mainRect.bottom)+1,
          headerInside:controls.length===7&&controls.every(control=>{const rect=control.getBoundingClientRect();return rect.width>0&&rect.left>=-1&&rect.right<=innerWidth+1&&rect.top>=0&&rect.bottom<=innerHeight;}),
          horizontalOverflow:document.documentElement.scrollWidth>innerWidth+1,
          mounted:document.querySelectorAll('.post-card').length};
        samples.push(sample);
        if((width===400||width===1100)&&theme!=='system')await panels();
      }
    }
    passed=document.visibilityState==='visible'&&samples.length===18&&samples.every(sample=>sample.headerInside&&sample.gridVisible&&!sample.horizontalOverflow&&sample.gridHeight>=90&&sample.mounted>0);
    stage=passed?'layout-complete':'layout-overflow';
  }catch(error){
    const known=['layout-panel-overflow','layout-help-version-missing','layout-help-guides-missing','layout-panel-close-unavailable'];
    stage=error?.message==='layout-timeout'?'layout-timeout':stage+'-'+(known.includes(error?.message)?error.message:'failed');
  }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:samples.length,decoded:0,stage,alert:'',connection:'visible-native-resize',layout:samples}});
})();
