// 仅smoke：30秒相同滚动，限速回环正文与生产任务；rAF不等于最终呈现。
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const control = __COMPETITION_CONTROL__;
  const report = { passed:false, stage:'competition-ready', readyMs:0, phases:[], maxMounted:0, maxDecoded:0,
    viewportWidth:0, viewportHeight:0, devicePixelRatio:devicePixelRatio };
  let timer = null, inFlight = false, failed = false;
  const wait = async condition => {
    const deadline = performance.now()+25000;
    while (!condition()) { if (performance.now()>deadline) throw new Error('timeout'); await new Promise(r=>setTimeout(r,25)); }
  };
  const decoded = image => image.dataset.decoded==='true' && image.complete && image.naturalWidth>0;
  try {
    await wait(()=>document.querySelector('.grid-viewport')?.dataset.total==='1000'
      && document.querySelectorAll('.post-card img').length>0 && [...document.querySelectorAll('.post-card img')].every(decoded));
    const viewport=document.querySelector('.grid-viewport'); viewport.scrollIntoView({block:'end'});
    await new Promise(r=>setTimeout(r,100));
    report.viewportWidth=viewport.clientWidth; report.viewportHeight=viewport.clientHeight;
    const rect=viewport.getBoundingClientRect();
    if(viewport.clientHeight<100 || rect.top < -1 || rect.bottom>innerHeight+1) throw new Error('viewport');
    report.stage='competition-start';
    const fixture=await invoke('start_local_competition');
    const metrics={control,fixture,samples:[],operations:[],server:{requests:[],failed:false}};
    report.localCompetition=metrics;
    const origin=performance.now(); report.readyMs=origin;
    const sample=async()=>{
      if(inFlight) return; inFlight=true;
      try {
        const [active,page]=await Promise.all([invoke('get_download_activity'),invoke('get_download_tasks',{before:null})]);
        if(metrics.samples.length>=600) throw new Error('sample-limit');
        metrics.samples.push({atMs:performance.now()-origin,active:active.length,reading:active.filter(x=>x.phase==='reading').length,
          receivedBytes:active.reduce((n,x)=>n+x.receivedBytes,0),completed:page.items.filter(x=>x.state==='completed' && !x.needsVerification).length});
      } catch {failed=true;} finally {inFlight=false;}
    };
    await sample(); timer=setInterval(()=>{void sample();},100);
    const operation=async(name,action)=>{
      const active=(await invoke('get_download_activity')).length, start=performance.now();
      await action(); metrics.operations.push({name,elapsedMs:performance.now()-start,active});
    };
    const actions=(async()=>{
      await new Promise(r=>setTimeout(r,1000));
      await operation('page',()=>invoke('get_download_tasks',{before:null}));
      await operation('settings-open',async()=>{document.querySelector('[data-action="settings"]').click();await wait(()=>document.querySelector('.settings-panel')?.open);});
      await operation('settings-close',async()=>{document.querySelector('.settings-panel').close();await wait(()=>!document.querySelector('.settings-panel')?.open);});
      await operation('activity',()=>invoke('get_download_activity'));
    })();
    report.stage='competition-scroll';
    const phase={name:'local-competition',timestampsMs:[]};report.phases.push(phase);
    let bounded=true;
    await new Promise((resolve,reject)=>{
      let start;
      const tick=timestamp=>{
        if(document.visibilityState!=='visible' || viewport.clientHeight<100){reject(new Error('hidden'));return;}
        start??=timestamp;phase.timestampsMs.push(timestamp);
        const mounted=document.querySelectorAll('.post-card').length;
        report.maxMounted=Math.max(report.maxMounted,mounted);
        report.maxDecoded=Math.max(report.maxDecoded,[...document.querySelectorAll('.post-card img')].filter(decoded).length);
        bounded &&= mounted <= (Math.ceil(viewport.clientHeight/Number(viewport.dataset.stride))+3)*Number(viewport.dataset.columns);
        const elapsed=timestamp-start, cycle=(elapsed%6000)/3000;
        viewport.scrollTop=(viewport.scrollHeight-viewport.clientHeight)*(cycle<=1?cycle:2-cycle);
        if(elapsed<30000 && phase.timestampsMs.length<10000) requestAnimationFrame(tick);
        else if(elapsed<30000) reject(new Error('frame-limit')); else resolve();
      };requestAnimationFrame(tick);
    });
    await actions;
    const deadline=performance.now()+20000;
    while(metrics.samples.at(-1)?.active!==0 || metrics.samples.at(-1)?.completed!==(control?0:2)) {
      if(performance.now()>deadline) throw new Error('download-timeout'); await new Promise(r=>setTimeout(r,100));
    }
    clearInterval(timer);timer=null;await wait(()=>!inFlight);await sample();
    metrics.server=await invoke('get_local_competition');
    viewport.scrollTop=0;await wait(()=>[...document.querySelectorAll('.post-card img')].every(decoded));
    const dual=metrics.samples.filter(x=>x.active===2);
    report.localCompetition=metrics;
    report.passed=bounded && !failed && !metrics.server.failed && metrics.server.requests.length===(control?0:2)
      && metrics.operations.length===4 && metrics.operations.every(x=>x.active===(control?0:2))
      && (control || dual.length>80 && dual.at(-1).atMs-dual[0].atMs>=10000)
      && !document.querySelector('[role="alert"]');
    report.stage='competition-complete';
  } catch(error) { report.stage+='-'+(['timeout','viewport','hidden','frame-limit','download-timeout'].includes(error?.message)?error.message:'failed'); }
  if(timer!==null)clearInterval(timer);
  await wait(()=>!inFlight).catch(()=>{});
  if(report.localCompetition) report.localCompetition.server=await invoke('get_local_competition').catch(()=>report.localCompetition.server);
  await invoke('finish_performance',{report});
})();
