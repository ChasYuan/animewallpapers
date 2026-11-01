// 合成分页元数据，复用产品网格、页码与Rust资源；不访问源站或账号写入。
(async () => {
 const invoke=window.__TAURI_INTERNALS__.invoke,pause=ms=>new Promise(r=>setTimeout(r,ms));
 const action=name=>document.querySelector(`[data-action="${name}"]`);
 const wait=async fn=>{const end=Date.now()+12000;while(!await fn()){if(Date.now()>end)throw new Error('timeout');await pause(30);}};
 const current=()=>Number(document.querySelector('[data-page][aria-current="page"]')?.dataset.page);
 const total=()=>Number(document.querySelector('.grid-viewport')?.dataset.total);
 const idle=async()=>{await pause(100);await wait(()=>!action('refresh-list').disabled);};
 const select=async page=>{await wait(()=>document.querySelector(`[data-page="${page}"]`));document.querySelector(`[data-page="${page}"]`).click();await idle();await wait(()=>current()===page);};
 let checks=0,stage='numbered-pages-ready',passed=false;
 const assert=v=>{if(!v)throw new Error('assertion');++checks;};
 const capture=name=>invoke('capture_render_validation',{capture:name,geometry:{x:0,y:0,width:innerWidth,height:innerHeight,viewportWidth:innerWidth,viewportHeight:innerHeight,clipX:0,clipY:0,clipWidth:innerWidth,clipHeight:innerHeight,dpr:devicePixelRatio}});
 try {
  await wait(()=>action('latest')&&!action('latest').disabled);action('latest').click();await idle();await wait(()=>total()===24&&current()===1);
  assert(document.querySelector('.brand-icon').src.includes('brand-tile'));
  assert(!document.querySelector('.brand').textContent.includes('yande.re'));
  await invoke('smoke_stage',{stage:'numbered-pages-icon-ready'});await pause(1500);
  const viewport=document.querySelector('.grid-viewport');
  const scroll=async top=>{viewport.scrollTop=top;viewport.dispatchEvent(new Event('scroll'));await pause(150);};
  stage='numbered-pages-auto-load';await scroll(viewport.scrollHeight-viewport.clientHeight);await wait(()=>total()>=48);await idle();
  const stride=Number(viewport.dataset.stride),columns=Number(viewport.dataset.columns);
  await scroll(Math.ceil(24/columns)*stride);await wait(()=>current()===2);assert(current()===2);
  await scroll(0);await wait(()=>current()===1);assert(current()===1);
  stage='numbered-pages-loaded-link';const retained=total();await select(2);assert(total()===retained);
  stage='numbered-pages-direct-jump';await select(5);assert(total()===24);await select(7);assert(total()===24);
  action('previous-page').click();await idle();await wait(()=>current()===6);assert(total()===24);
  stage='numbered-pages-window';await scroll(viewport.scrollHeight-viewport.clientHeight);await wait(()=>total()>=48);await idle();
  await scroll(0);await wait(()=>current()===6);
  const before=total();action('next-page').click();await idle();await wait(()=>current()===7);assert(total()===before);
  stage='numbered-pages-last';await select(9);await select(11);await select(12);
  assert(action('next-page').disabled);assert(document.querySelector('[data-page="12"]').getAttribute('aria-current')==='page');
  await capture('grid');
  await select(1);assert(action('previous-page').disabled);assert(current()===1);
  stage='numbered-pages-input';
  const input=document.querySelector('[data-setting="jump-page"]');
  const enter=async value=>{input.value=value;input.dispatchEvent(new Event('input',{bubbles:true}));input.form.requestSubmit();await pause(100);};
  await enter('10');await idle();await wait(()=>current()===10);assert(current()===10);
  for(const value of ['0','-1','1.5','1e2','1001']) {await enter(value);assert(current()===10&&input.getAttribute('aria-invalid')==='true');}
  await enter('12');await idle();await wait(()=>current()===12);assert(action('next-page').disabled);
  await enter('13');assert(current()===12&&input.getAttribute('aria-invalid')==='true');
  await enter('1');await idle();await wait(()=>current()===1);assert(input.getAttribute('aria-invalid')==='false');
  assert(document.visibilityState==='visible');passed=true;stage='numbered-pages-complete';
 }catch(error){stage+='-'+String(error?.message??'failed');}
 const alert=[...document.querySelectorAll('.error')].map(n=>n.textContent).join(' | ').slice(0,400);
 await invoke('finish_smoke',{report:{passed,mode:'live',posts:checks,decoded:0,stage,alert,connection:'synthetic-numbered-pagination'}});
})();
