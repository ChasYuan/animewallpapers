// 专属XDG内真实Sample的外部目录备份；不恢复到当前业务库或源目录。
(async()=>{
 const snapshotManifest=({formatVersion,id,createdAt,schemaVersion,bytes,sha256})=>({formatVersion,id,createdAt,schemaVersion,bytes,sha256});
  const mode='__BACKUP_MODE__',invoke=window.__TAURI_INTERNALS__.invoke;
  const button=action=>document.querySelector(`[data-action="${action}"]`);
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const wait=async fn=>{const until=Date.now()+30000;while(Date.now()<until){if(await fn())return;await pause(100);}throw new Error('external_backup_timeout');};
  const assert=value=>{if(!value)throw new Error('external_backup_assertion');};
  const open=async()=>{button('settings').click();await wait(()=>button('database-snapshots'));button('database-snapshots').click();await wait(()=>button('create-snapshot')&&!button('refresh-snapshots').disabled);};
  const action=async(id,name,predicate)=>{
    await wait(()=>document.querySelector(`[data-snapshot-id="${id}"] [data-action="${name}"]`)?.disabled===false);
    document.querySelector(`[data-snapshot-id="${id}"] [data-action="${name}"]`).click();
    await wait(predicate);await wait(()=>!button('refresh-snapshots').disabled);
    assert(!document.querySelector('.snapshot-panel [role="alert"]'));
  };
  let passed=false,stage=mode,posts=0;
  try{
    await wait(()=>button('settings')&&button('latest')&&!button('latest').disabled);
    await wait(async()=>!(await invoke('get_download_recovery')).running);
    assert(document.visibilityState==='visible');
    const preferences=await invoke('get_download_directory_preferences');
    const tasks=(await invoke('get_download_tasks',{before:null})).items;
    assert(tasks.length===1&&tasks[0].variant==='sample');
    assert(preferences.remembered===!mode.endsWith('-denied'));
    if(mode.endsWith('-create')){
      assert(tasks[0].state==='completed'&&!tasks[0].needsVerification);
      await open();button('create-snapshot').click();
      await wait(async()=>(await invoke('get_database_snapshots')).items.length===1);
      const first=(await invoke('get_database_snapshots')).items[0];
      stage=mode+'-backup';
      await action(first.id,'backup-snapshot-previews',()=>document.querySelector(`[data-snapshot-backup="${first.id}"] [data-count="included"]`)?.textContent==='1');
      assert(document.querySelector(`[data-snapshot-backup="${first.id}"] [data-count="omitted"]`).textContent==='0');
      stage=mode+'-rehearse';
      await action(first.id,'rehearse-snapshot-previews',()=>document.querySelector(`[data-snapshot-restored="${first.id}"] [data-count="restored"]`)?.textContent==='1');
      // 第二份保留完整外部记录但不附加图片，用于跨进程撤权反例。
      button('create-snapshot').click();
      await wait(async()=>(await invoke('get_database_snapshots')).items.length===2);
      await wait(()=>!button('refresh-snapshots').disabled);
    }else{
      const snapshots=(await invoke('get_database_snapshots')).items.sort((a,b)=>a.createdAt-b.createdAt||a.id.localeCompare(b.id));
      assert(snapshots.length===2);const [first,second]=snapshots;
      await open();stage=mode+'-verify';
      await action(first.id,'verify-snapshot-previews',()=>document.querySelector(`[data-snapshot-backup="${first.id}"] [data-count="included"]`)?.textContent==='1');
      stage=mode+'-rehearse';
      await action(first.id,'rehearse-snapshot-previews',()=>document.querySelector(`[data-snapshot-restored="${first.id}"] [data-count="restored"]`)?.textContent==='1');
      if(mode.endsWith('-restore')){
        assert(tasks[0].errorCode==='file_missing'&&!tasks[0].needsVerification);
        stage=mode+'-forget';button('close-snapshots').click();
        document.querySelector('.settings-panel')?.close();
        await wait(()=>!document.querySelector('.snapshot-panel[open]'));
        button('downloads').click();
        await wait(()=>button('remember-download-directory')&&!button('remember-download-directory').disabled);
        button('remember-download-directory').click();
        await wait(async()=>!(await invoke('get_download_directory_preferences')).remembered);
        await wait(()=>!button('remember-download-directory').disabled);
      }else if(mode.endsWith('-denied')){
        stage=mode+'-reject';
        await wait(()=>document.querySelector(`[data-snapshot-id="${second.id}"] [data-action="backup-snapshot-previews"]`)?.disabled===false);
        document.querySelector(`[data-snapshot-id="${second.id}"] [data-action="backup-snapshot-previews"]`).click();
        await wait(()=>document.querySelector('.snapshot-panel [role="alert"]')?.textContent.includes('尚未授权或已变化'));
        let denied=false;try{await invoke('create_snapshot_preview_backup',{expected:snapshotManifest(second)});}catch(error){denied=error?.code==='snapshot_backup_directory_denied';}
        assert(denied);
        const backup=await invoke('verify_snapshot_preview_backup',{expected:snapshotManifest(first)});assert(backup.includedCount===1);
      }else throw new Error('external_backup_assertion');
      assert((await invoke('preview_read_stats')).networkAttempts===0);
    }
    posts=(await invoke('get_database_snapshots')).items.length;
    assert(posts===2&&document.visibilityState==='visible');stage=mode+'-complete';passed=true;
  }catch(error){if(['external_backup_assertion','external_backup_timeout'].includes(error?.message))stage+='-'+error.message;}
  await invoke('finish_smoke',{report:{passed,mode:'offline',posts,decoded:0,stage,alert:'',connection:'authorized-external-sample-backup-visible-dom'}});
})();
