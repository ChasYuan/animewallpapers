// 仅smoke-test原生WebView：Rust账号IPC返回合成DTO；不认证、不访问私人库或源站。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
  const assert = condition => { if (!condition) throw new Error('verification_ui_assertion'); };
  const wait = async condition => {
    const until = Date.now() + 15000;
    while (Date.now() < until) { if (condition()) return; await pause(30); }
    throw new Error('verification_ui_timeout');
  };
  const button = action => document.querySelector(`[data-action="${action}"]`);
  const panel = () => document.querySelector('.account-read');
  const report = () => document.querySelector('[data-status="account-verification"]');
  const configure = (outcome, failure=false, delayed=false, fault=null) => invoke('configure_verification_smoke', { outcome, failure, delayed, fault });
  let stage='verification-start', passed=false, checks=0;
  const check = condition => { assert(condition); ++checks; };
  try {
    await wait(() => button('account-collections') && !button('account-collections').disabled);
    assert(document.visibilityState==='visible');
    button('account-collections').click();
    await wait(panel);
    await wait(() => button('verify-account-post'));
    // ANIMEWALLPAPER_ACCOUNT_VERIFICATION_SCOPE_V1：当前回执须绑定会话、图片及有效评分。
    for (const fault of ['wrongSession', 'wrongPost', 'invalidObservation']) {
      stage='verification-invalid-'+fault; await configure('highestScoreConfirmed',false,false,fault);
      button('verify-account-post').click();
      await pause(0); await wait(() => !button('verify-account-post').disabled);
      check(!report() && panel().querySelector('[role="alert"]'));
      check(panel().querySelector('[data-status="account-read-connected"]') && !panel().textContent.includes('synthetic_remote_content'));
    }
    for (const [value, message] of [['highestScoreConfirmed','原收藏状态已确认'],['lowerScoreObserved','观察到较低'],['noVoteEvidence','无个人评分证据'],['postUnavailable','无法区分隐藏']]) {
      stage='verification-'+value; await configure(value);
      button('verify-account-post').click();
      await wait(() => report()?.textContent.includes(message) && !button('verify-account-post').disabled);
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent.includes('个人评分 3'));
      assert(panel().querySelector('[data-account-post-id="1000"]').textContent.includes('待核验') === (value!=='highestScoreConfirmed'));
    }
    stage='verification-failure'; await configure('highestScoreConfirmed', true); button('verify-account-post').click();
    await wait(() => panel()?.querySelector('[role="alert"]') && !button('verify-account-post').disabled);
    assert(!report() && !panel().textContent.includes('synthetic_remote_content'));
    assert(panel().querySelector('[data-status="account-read-connected"]'));
    await configure('highestScoreConfirmed', false, true);
    stage='verification-cancel'; button('verify-account-post').click(); await wait(() => button('cancel-account-read'));
    check(button('refresh-account-mirror').disabled && button('verify-account-post').disabled);
    check(button('account-mirror-next').disabled && button('account-mirror-previous').disabled);
    button('cancel-account-read').click(); await wait(() => !button('verify-account-post').disabled);
    await pause(600); assert(!report());
    stage='verification-close-late'; button('verify-account-post').click(); await wait(() => button('cancel-account-read'));
    button('close-account-read').click(); await wait(() => !panel());
    button('account-collections').click(); await wait(() => button('verify-account-post'));
    await pause(600); assert(!report());
    // ANIMEWALLPAPER_ACCOUNT_SCORE_TWO_V1：明确评分2只更新账号镜像状态，不删除记录或写源站。
    stage='verification-score-two';
    await invoke('configure_verification_smoke',{outcome:'lowerScoreObserved',failure:false,delayed:false,score:2});
    button('verify-account-post').click();
    await wait(()=>report()?.textContent.includes('已核验为非收藏')&&!button('cancel-account-read'));
    check(!panel().querySelector('[data-account-post-id="1000"]') && panel().querySelector('[data-status="account-list-empty"]'));
    check(panel().querySelector('[data-status="account-read-connected"]') && report().textContent.includes('镜像记录保留'));
    stage='verification-logout'; button('disconnect-account-read').click(); await wait(() => button('connect-account-read'));
    assert(!button('verify-account-post') && !report() && !panel().querySelector('[data-account-post-id]'));
    button('close-account-read').click(); await wait(() => !panel());
    assert(document.visibilityState==='visible');
    stage='account-verification-complete'; passed=true;
  } catch (cause) {
    if (['verification_ui_assertion','verification_ui_timeout'].includes(cause?.message)) stage+='-'+cause.message;
  }
  await invoke('finish_smoke', { report:{ passed, mode:'offline', posts:checks, decoded:0, stage, alert:'', connection:'account-verification-visible-synthetic-ipc' } });
})();
