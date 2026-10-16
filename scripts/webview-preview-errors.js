// 测试构建限定：真实资源协议返回固定故障，不发送HTTP请求。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const report = {passed:false,mode:'offline',posts:0,decoded:0,stage:'preview-errors-ready',alert:'',connection:'offline'};
  try {
    const deadline = performance.now() + 25000;
    while (document.querySelectorAll('.post-card .failure').length !== 3) {
      if (performance.now() > deadline) throw new Error('ready-timeout');
      await new Promise(resolve => setTimeout(resolve,50));
    }
    const viewport = document.querySelector('.grid-viewport');
    viewport.scrollIntoView({block:'end'});
    const failures = [...document.querySelectorAll('.post-card .failure')];
    report.previewFailures = failures.map(node => node.dataset.previewError);
    report.posts = document.querySelectorAll('.post-card').length;
    report.decoded = document.querySelectorAll('.post-card img').length;
    const stats = await invoke('preview_read_stats');
    const labels = ['预览请求失败或超时','预览响应或格式不可用','预览无法显示'];
    report.passed = document.visibilityState === 'visible' && viewport.clientHeight > 0
      && report.posts === 3 && report.decoded === 0 && !document.querySelector('[role="alert"]')
      && JSON.stringify(report.previewFailures) === JSON.stringify(['network','response','display'])
      && failures.every((node,index) => node.textContent === labels[index])
      && stats.networkAttempts === 0;
    report.stage = report.passed ? 'preview-errors-complete' : 'preview-errors-invalid';
  } catch (error) {
    report.stage = error?.message === 'ready-timeout' ? 'preview-errors-timeout' : 'preview-errors-failed';
  }
  await invoke('finish_smoke',{report});
})();
