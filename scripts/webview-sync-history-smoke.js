// 仅smoke-test合成账号IPC；不读取真实凭据、私人库或源站。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  let checks = 0;
  const assert = condition => { if (!condition) throw new Error('sync_history_ui_assertion'); ++checks; };
  const wait = async condition => { const until = Date.now() + 15000; while (Date.now() < until) { if (condition()) return; await pause(30); } throw new Error('sync_history_ui_timeout'); };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const panel = () => document.querySelector('.sync-history');
  const rows = () => panel()?.querySelectorAll('[data-sync-operation-id]') ?? [];
  const idle = () => panel() && !button('refresh-sync-history').disabled;
  const configure = (failure=false, delayed=false, control=null) => invoke('configure_sync_history_smoke', { failure, delayed, control });
  let stage='sync-history-start', passed=false, diagnostic='';
  try {
    await wait(() => button('account-collections') && !button('account-collections').disabled);
    assert(document.visibilityState === 'visible');
    button('account-collections').click(); await wait(() => button('open-sync-history'));
    button('open-sync-history').click(); await wait(() => idle() && rows().length === 24);
    stage='sync-history-unresolved';button('sync-unresolved-records').click();await wait(()=>idle()&&rows().length===4);
    assert([...rows()].map(row=>row.dataset.syncOperationId).join(',')==='27,28,29,31'&&!button('review-clear-sync-history')&&button('sync-unresolved-records').getAttribute('aria-pressed')==='true');
    assert(button('sync-history-next').disabled&&panel().querySelector('[data-status="sync-history-unresolved-hint"]'));
    const conflict=panel().querySelector('[data-sync-operation-id="29"]');
    assert(conflict?.querySelector('[data-action="inspect-sync-operation"]')&&conflict.querySelector('[data-status="sync-conflict-guidance"]'));
    await invoke('configure_verification_smoke',{outcome:'lowerScoreObserved',failure:false,delayed:false});
    conflict.querySelector('[data-action="inspect-sync-operation"]').click();await wait(()=>idle()&&rows().length===4);
    assert(panel().querySelector('[data-sync-operation-id="29"] [data-action="inspect-sync-operation"]'));
    await invoke('configure_verification_smoke',{outcome:'highestScoreConfirmed',failure:false,delayed:false});
    panel().querySelector('[data-sync-operation-id="29"] [data-action="inspect-sync-operation"]').click();
    await wait(()=>idle()&&rows().length===3&&!panel().querySelector('[data-sync-operation-id="29"]'));
    await configure(false,false,'unresolvedEmpty');button('refresh-sync-history').click();await wait(()=>idle()&&rows().length===0);
    assert(panel().querySelector('[data-status="sync-history-empty"]')&&!panel().querySelector('[role="alert"]')&&!button('review-clear-sync-history'));
    await configure(false,false,'reset');button('sync-all-records').click();await wait(()=>idle()&&rows().length===24);
    stage='sync-history-invalid-clear-count';await configure(false,false,'wrongClearCount');
    button('sync-confirmed-records').click();await wait(()=>idle()&&rows().length===24&&button('review-clear-sync-history'));
    button('review-clear-sync-history').click();await wait(()=>button('confirm-clear-sync-history'));
    button('confirm-clear-sync-history').focus();button('confirm-clear-sync-history').click();
    await wait(()=>idle()&&rows().length===2&&panel().querySelector('[data-status="sync-history-clear-unconfirmed"]'));
    const invalidCount=panel().querySelector('[data-status="sync-history-clear-error"]');
    assert(invalidCount&&invalidCount.textContent.includes('数量不符')&&!panel().querySelector('[data-status="sync-history-cleared"]'));
    await wait(()=>document.activeElement===invalidCount);
    const countStats=await configure();assert(countStats.clears===1&&countStats.remaining===7);
    await configure(false,false,'reset');button('sync-all-records').click();await wait(()=>idle()&&rows().length===24);
    // ANIMEWALLPAPER_SYNC_HISTORY_SCOPE_MISMATCH_V1：拒绝当前响应的错误会话，不显示假空页。
    stage='sync-history-current-scope-mismatch';await configure(false,false,'wrongSession');
    button('refresh-sync-history').click();await pause(0);await wait(idle);
    assert(!rows().length && panel().querySelector('[role="alert"]') && !panel().querySelector('[data-status="sync-history-empty"]'));
    await configure(false,false,'resumeRead');button('refresh-sync-history').click();await wait(() => idle()&&rows().length===24);
    // ANIMEWALLPAPER_SYNC_HISTORY_CLEAR_UNKNOWN_V1：仅合成账号本地记录，不写源站。
    stage='sync-history-unknown-clear';
    button('sync-confirmed-records').click(); await wait(() => idle() && rows().length === 24 && button('review-clear-sync-history'));
    await configure(false,false,'loseReceiptAndRead');
    button('review-clear-sync-history').click(); await wait(() => button('confirm-clear-sync-history')); button('confirm-clear-sync-history').click();
    await wait(() => idle() && panel().querySelector('[role="alert"]'));
    assert(rows().length === 0 && !button('review-clear-sync-history') && !panel().querySelector('[data-status="sync-history-empty"]'));
    assert(panel().querySelector('[data-status="sync-history-clear-unconfirmed"]'));
    const unknown = await configure(); assert(unknown.clears===1 && unknown.remaining===7);
    await configure(false,false,'resumeRead');button('refresh-sync-history').click();await wait(() => idle() && rows().length===2);
    assert(!panel().querySelector('[role="alert"]') && !panel().textContent.includes('synthetic_private'));
    stage='sync-history-lost-receipt-readback';await configure(false,false,'loseReceipt');
    button('review-clear-sync-history').click();await wait(() => button('confirm-clear-sync-history'));button('confirm-clear-sync-history').click();
    await wait(() => idle() && rows().length===0 && panel().querySelector('[data-status="sync-history-clear-unconfirmed"]'));
    assert(panel().querySelector('[data-status="sync-history-empty"]') && !panel().querySelector('[data-status="sync-history-cleared"]'));
    const readback=await configure();assert(readback.clears===2&&readback.remaining===5);
    assert(!panel().textContent.includes('synthetic_private'));
    await configure(false,false,'reset');button('sync-all-records').click();await wait(() => idle() && rows().length===24);
    stage='sync-history-pagination'; assert(!button('review-clear-sync-history'));
    button('sync-history-next').focus(); button('sync-history-next').click(); await wait(() => idle() && rows().length === 7);
    await pause(100);
    assert(document.activeElement === rows()[0] || rows()[0].contains(document.activeElement));
    const dialog = panel().closest('dialog');
    const visible = target => { const bounds=target.getBoundingClientRect(), viewport=dialog.getBoundingClientRect(), footer=dialog.querySelector('[data-account-pagination-footer]').getBoundingClientRect(); return bounds.top>=viewport.top && bounds.bottom<=footer.top; };
    assert(visible(document.activeElement));
    // ANIMEWALLPAPER_SYNC_PAGE_FOCUS_V1：本地只读翻页／关闭，绝不发送源站操作。
    stage='sync-history-previous-focus';
    dialog.scrollTop = dialog.scrollHeight;
    button('sync-history-previous').focus(); button('sync-history-previous').click();
    await wait(() => idle() && rows().length === 24);
    await wait(() => document.activeElement === rows()[0] || rows()[0].contains(document.activeElement));
    assert(visible(document.activeElement));
    stage='sync-history-page-focus-protection';await configure(false,true);
    button('sync-history-next').focus(); button('sync-history-next').click();
    await wait(() => button('refresh-sync-history').disabled); button('close-sync-history').focus();
    await wait(() => idle() && rows().length === 7); await pause(100);
    assert(document.activeElement === button('close-sync-history'));
    stage='sync-history-page-error-focus';await configure(false,false,'wrongSession');
    button('sync-history-previous').focus();button('sync-history-previous').click();
    await wait(() => idle() && panel().querySelector('[data-status="sync-history-error"]'));
    await wait(() => document.activeElement === panel().querySelector('[data-status="sync-history-error"]'));
    assert(!rows().length && visible(document.activeElement));
    await configure(false,false,'resumeRead');button('refresh-sync-history').click();await wait(() => idle() && rows().length===24);
    button('sync-history-next').focus();button('sync-history-next').click();await wait(() => idle()&&rows().length===7);
    assert(panel().textContent.includes('提交结果未知') && panel().textContent.includes('冲突') && panel().textContent.includes('失败') && panel().textContent.includes('已暂停'));
    button('sync-confirmed-records').click(); await wait(() => idle() && rows().length === 24);
    stage='sync-history-review-cancel'; button('review-clear-sync-history').click(); await wait(() => button('confirm-clear-sync-history'));
    assert(panel().querySelector('[data-status="sync-review-count"]').textContent.includes('24'));
    button('cancel-clear-sync-history').click(); await wait(() => !button('confirm-clear-sync-history')); assert(rows().length === 24);
    stage='sync-history-cleanup'; button('review-clear-sync-history').click(); await wait(() => button('confirm-clear-sync-history')); button('confirm-clear-sync-history').click();
    await wait(() => idle() && rows().length === 2 && panel().querySelector('[data-status="sync-history-cleared"]'));
    assert(panel().querySelector('[data-status="sync-history-cleared"]').textContent.includes('24'));
    await wait(()=>document.activeElement===panel().querySelector('[data-status="sync-history-cleared"]'));
    assert(document.querySelector('[data-account-post-id="1000"]'));
    stage='sync-history-cleanup-stale'; await configure(true); button('review-clear-sync-history').click(); await wait(() => button('confirm-clear-sync-history')); button('confirm-clear-sync-history').click();
    await wait(() => idle() && panel().querySelector('[role="alert"]'));
    assert(panel().textContent.includes('审阅已失效') && !panel().textContent.includes('synthetic_private_history_response'));
    assert(rows().length === 2 && button('review-clear-sync-history'));
    await configure(); button('sync-all-records').click(); await wait(() => idle() && rows().length === 7);
    stage='sync-history-close-late'; await configure(false, true); button('refresh-sync-history').click(); button('close-sync-history').focus(); button('close-sync-history').click(); await wait(() => !panel());
    await wait(() => document.activeElement === button('open-sync-history')); assert(true);
    await configure(); button('open-sync-history').click(); await wait(() => idle() && rows().length === 7);
    await pause(600); assert(rows().length === 7 && !panel().querySelector('[role="alert"]'));
    button('close-sync-history').focus();button('close-sync-history').click();button('reload-account-mirror').focus();
    await wait(() => !panel());await pause(30);assert(document.activeElement===button('reload-account-mirror'));
    button('open-sync-history').click();await wait(() => idle()&&rows().length===7);
    const inspection = id => panel()?.querySelector(`[data-sync-operation-id="${id}"] [data-action="inspect-sync-operation"]`);
    const configureInspection = (outcome, failure=false, delayed=false) => invoke('configure_verification_smoke', { outcome, failure, delayed });
    // ANIMEWALLPAPER_SYNC_INSPECTION_SCOPE_V1：后台仍可更新本地记录，错误回执不能静默成功。
    for (const fault of ['wrongSession', 'wrongPost']) {
      stage='sync-inspection-'+fault;
      await invoke('configure_verification_smoke',{outcome:'lowerScoreObserved',failure:false,delayed:false,fault});
      inspection(27).focus();inspection(27).click(); await pause(0); await wait(idle);
      assert(panel().querySelector('[role="alert"]') && !panel().textContent.includes('当前证据确认已达到目标'));
      await wait(()=>document.activeElement===panel().querySelector('[data-status="sync-inspection-error"]'));
      assert(inspection(27) && panel().querySelector('[data-sync-operation-id="27"]').textContent.includes('提交结果未知'));
    }
    stage='sync-inspection-lower'; await configureInspection('lowerScoreObserved'); inspection(27).focus();inspection(27).click();
    await wait(() => idle() && panel().textContent.includes('证据不足，结果仍未知，未重试'));
    assert(panel().querySelector('[data-sync-operation-id="27"]').textContent.includes('提交结果未知'));
    await wait(()=>document.activeElement===panel().querySelector('[data-status="sync-history-cleared"]'));
    stage='sync-inspection-confirmed'; await configureInspection('highestScoreConfirmed'); inspection(27).click();
    await wait(() => idle() && panel().textContent.includes('当前证据确认已达到目标'));
    assert(!inspection(27) && panel().querySelector('[data-sync-operation-id="27"]').textContent.includes('已确认'));
    stage='sync-inspection-lost-receipt';
    await invoke('configure_verification_smoke',{outcome:'lowerScoreObserved',failure:false,delayed:false,fault:'lostReceipt'});
    inspection(31).click();await pause(0);await wait(idle);
    assert(panel().querySelector('[data-status="sync-inspection-error"]') && panel().querySelector('[data-status="sync-inspection-unconfirmed"]'));
    assert(panel().querySelector('[data-sync-operation-id="31"]').textContent.includes('提交结果未知') && inspection(31));
    stage='sync-inspection-lost-receipt-and-read';
    await invoke('configure_verification_smoke',{outcome:'highestScoreConfirmed',failure:false,delayed:false,fault:'lostReceiptAndRead'});
    inspection(31).click();await pause(0);await wait(idle);
    assert(rows().length===0 && panel().querySelector('[data-status="sync-inspection-error"]') && panel().querySelector('[data-status="sync-inspection-unconfirmed"]'));
    assert(panel().querySelectorAll('[role="alert"]').length===2 && !panel().querySelector('[data-status="sync-history-empty"]'));
    assert(!panel().textContent.includes('synthetic_private'));
    await configure(false,false,'resumeRead');button('refresh-sync-history').click();await wait(()=>idle()&&rows().length===7);
    assert(!inspection(31) && panel().querySelector('[data-sync-operation-id="31"]').textContent.includes('已确认'));
    assert(!panel().querySelector('[data-status="sync-inspection-error"]'));
    stage='sync-inspection-failure'; await configureInspection('highestScoreConfirmed', true); inspection(28).click();
    await wait(() => idle() && panel().querySelector('[role="alert"]'));
    assert(!panel().textContent.includes('synthetic_private_inspection_response') && inspection(28));
    stage='sync-inspection-cancel'; await configureInspection('lowerScoreObserved', false, true); inspection(28).click();
    await wait(() => button('cancel-sync-inspection'));
    assert(button('refresh-account-mirror').disabled && button('disconnect-account-read').disabled);
    button('cancel-sync-inspection').focus();button('cancel-sync-inspection').click(); await wait(() => idle() && !button('cancel-sync-inspection'));
    await wait(()=>document.activeElement===panel().querySelector('[data-status="sync-history-cleared"]'));
    assert(panel().querySelector('[data-status="sync-history-cleared"]').textContent.includes('已请求停止核验'));
    await pause(600); assert(!panel().textContent.includes('当前证据确认已达到目标'));
    stage='sync-inspection-preserve-user-focus';await configureInspection('lowerScoreObserved',false,true);inspection(28).focus();inspection(28).click();
    await wait(()=>button('cancel-sync-inspection'));button('close-sync-history').focus();await wait(idle);await pause(80);
    assert(document.activeElement===button('close-sync-history'));
    stage='sync-inspection-close-late'; inspection(28).click(); await wait(() => button('cancel-sync-inspection'));
    button('close-sync-history').click(); await wait(() => !panel()); await configureInspection('highestScoreConfirmed');
    button('open-sync-history').click(); await wait(() => idle()); await pause(600);
    assert(!panel().textContent.includes('当前证据确认已达到目标') && !panel().querySelector('[role="alert"]'));
    // ANIMEWALLPAPER_SYNC_CANCEL_UNKNOWN_V1：取消已丢回执或未处理，均不沿用旧记录、不重发。
    const resetPending=async()=>{
      await configure(false,false,'reset');button('sync-all-records').click();await wait(()=>idle()&&rows().length===24);
      button('sync-history-next').click();await wait(()=>idle()&&rows().length===7);
    };
    for(const fault of ['cancelReceipt','cancelReceiptAndRead','cancelBeforeProcessing']){
      stage='sync-inspection-'+fault;await resetPending();
      await invoke('configure_verification_smoke',{outcome:'highestScoreConfirmed',failure:false,delayed:true,fault});
      inspection(28).click();await wait(()=>button('cancel-sync-inspection'));button('cancel-sync-inspection').focus();button('cancel-sync-inspection').click();
      await wait(()=>idle()&&panel().querySelector('[data-status="sync-inspection-cancel-unconfirmed"]'));
      assert(panel().querySelector('[data-status="sync-inspection-error"]')&&!panel().textContent.includes('synthetic_private_cancel_inspection_receipt'));
      await wait(()=>document.activeElement===panel().querySelector('[data-status="sync-inspection-error"]'));
      if(fault==='cancelReceiptAndRead'){
        assert(rows().length===0&&panel().querySelectorAll('[role="alert"]').length===2&&!panel().querySelector('[data-status="sync-history-empty"]'));
        await configure(false,false,'resumeRead');button('refresh-sync-history').click();await wait(()=>idle()&&rows().length===7&&!inspection(28));
        assert(!panel().querySelector('[data-status="sync-inspection-cancel-unconfirmed"]'));
      }else if(fault==='cancelBeforeProcessing'){
        await wait(()=>document.querySelector('[data-status="account-backend-pending"]')&&inspection(28)?.disabled);
        await wait(()=>idle()&&!inspection(28)&&panel().querySelector('[data-sync-operation-id="28"]')?.textContent.includes('已确认'));
        assert(panel().querySelector('[data-status="sync-inspection-cancel-unconfirmed"]')&&!panel().textContent.includes('当前证据确认已达到目标'));
      }else{
        assert(!inspection(28)&&panel().querySelector('[data-sync-operation-id="28"]').textContent.includes('已确认'));
      }
      await pause(650);
    }
    await resetPending();await configureInspection('highestScoreConfirmed');
    // ANIMEWALLPAPER_SYNC_INTEGER_V1：真实IPC序列化的大ID分页／核验／清理。
    stage='sync-history-large-integers';
    await configure(false,false,'largeIntegers');
    button('sync-all-records').click();
    const large = id => String(9007199254741000n+BigInt(id));
    await wait(()=>idle()&&rows().length===24&&rows()[0].dataset.syncOperationId===large(1));
    assert(rows()[23].dataset.syncOperationId===large(24));
    button('sync-history-next').click();
    await wait(()=>idle()&&rows().length===7&&rows()[0].dataset.syncOperationId===large(25));
    assert(rows()[6].dataset.syncOperationId===large(31));
    await configureInspection('highestScoreConfirmed');
    inspection(large(28)).click();
    await wait(()=>idle()&&!inspection(large(28)));
    assert(panel().querySelector(`[data-sync-operation-id="${large(28)}"]`).textContent.includes('已确认'));
    assert(!panel().querySelector('[data-status="sync-inspection-error"]'));
    let unsafeRejected=false;
    try { await invoke('inspect_account_sync',{query:{site:'yandere',sessionGeneration:1,operationId:Number(large(28))},generation:999999}); }
    catch { unsafeRejected=true; }
    assert(unsafeRejected);
    button('sync-confirmed-records').click();await wait(()=>idle()&&rows().length===24);
    button('review-clear-sync-history').click();await wait(()=>button('confirm-clear-sync-history'));
    button('confirm-clear-sync-history').click();
    await wait(()=>idle()&&rows().length===3&&panel().querySelector('[data-status="sync-history-cleared"]'));
    assert(rows()[0].dataset.syncOperationId===large(25)&&rows()[2].dataset.syncOperationId===large(28));
    await configure(false,false,'reset');button('sync-all-records').click();await wait(()=>idle()&&rows().length===24);
    button('sync-history-next').click();await wait(()=>idle()&&rows().length===7);
    stage='sync-inspection-rejection'; await invoke('configure_sync_rejection_smoke', { rejected: true }); inspection(28).click();
    await wait(() => button('connect-account-read'));
    assert(!panel() && !document.querySelector('[data-account-post-id]'));
    assert(!document.querySelector('.account-read').textContent.includes('synthetic_private_rejection'));
    button('close-account-read').click(); assert(document.visibilityState === 'visible');
    stage='account-sync-history-complete'; passed=true;
  } catch (cause) {
    if (['sync_history_ui_assertion','sync_history_ui_timeout'].includes(cause?.message)) stage+='-'+cause.message;
    diagnostic=JSON.stringify({rows:rows().length,stats:await configure(),clearUnconfirmed:!!panel()?.querySelector('[data-status="sync-history-clear-unconfirmed"]')});
  }
  await invoke('finish_smoke', { report: { passed, mode:'offline', posts:checks, decoded:0, stage, alert:diagnostic, connection:'account-sync-history-visible-synthetic-ipc' } });
})();
