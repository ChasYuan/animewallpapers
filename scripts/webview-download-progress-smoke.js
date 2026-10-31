// 仅测试构建：固定合成进度验证UI；不代表真实传输速度或正文写盘。
(async () => {
  // ANIMEWALLPAPER_DOWNLOAD_PROGRESS_LARGE_V1
  const large = __PROGRESS_LARGE__, total = large ? 16 * 1024 * 1024 : 100;
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const wait = async predicate => { const deadline=Date.now()+10000; while(Date.now()<deadline) { if(await predicate()) return; await pause(50); } throw new Error('progress_timeout'); };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const assert = value => { if(!value) throw new Error('progress_assertion'); };
  let passed=false, stage='download-progress-start';
  try {
    await wait(()=>button('downloads') && !button('downloads').disabled);
    await wait(async()=>!(await invoke('get_download_recovery')).running);
    await invoke('configure_download_progress_smoke',{step:0});
    button('downloads').click();
    await wait(()=>document.querySelectorAll('[data-download-phase="waiting"]').length===2);
    const seen=[];
    for (const [step,phase,bytes] of [[1,'reading',String(large ? total-1 : 24)],[2,'validating',String(total)],[3,'writing',`0 / ${total}`],[4,'writing',`${total} / ${total}`],[5,'committing',null]]) {
      stage='download-progress-'+phase;
      await invoke('configure_download_progress_smoke',{step});
      await wait(()=>[...document.querySelectorAll('[data-download-phase]')].filter(node=>node.dataset.downloadPhase===phase && (!bytes || node.textContent.includes(bytes))).length===2);
      assert(!document.querySelector('[data-download-state="completed"]'));
      const active=await invoke('get_download_activity');
      assert(active.length===2 && active.every(item=>item.writtenBytes<=item.receivedBytes));
      seen.push(phase);
    }
    stage='download-progress-cancel';
    await wait(()=>button('cancel-download') && !button('cancel-download').disabled);
    button('cancel-download').click();
    await wait(()=>[...document.querySelectorAll('[data-download-phase]')].some(node=>node.textContent.includes('正在取消')));
    await wait(()=>document.querySelector('[data-status="download-opened"]')?.textContent.includes('已请求停止下载'));
    await wait(()=>document.activeElement===document.querySelector('[data-status="download-opened"]'));
    const active=await invoke('get_download_activity');
    assert(active.length===2 && active.filter(item=>item.cancelRequested).length===1);
    assert(active.every(item=>item.phase==='committing' && item.writtenBytes===total));
    await invoke('configure_download_progress_smoke',{step:6});
    await wait(()=>document.querySelectorAll('[data-download-state="paused"]').length===2 && !document.querySelector('[data-download-phase]'));
    assert((await invoke('get_download_activity')).length===0);
    assert([...document.querySelectorAll('[data-action="open-download-file"]')].every(node=>node.disabled));
    assert((await invoke('preview_read_stats')).networkAttempts===0);
    assert(seen.length===5 && document.visibilityState==='visible');
    stage='download-progress-complete'; passed=true;
  } catch(error) { if(['progress_timeout','progress_assertion'].includes(error?.message)) stage+='-'+error.message; }
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts:2,decoded:0,stage,alert:'',connection:large ? 'synthetic-large-progress-orphan-visible-dom' : 'synthetic-progress-orphan-visible-dom'}});
})();
