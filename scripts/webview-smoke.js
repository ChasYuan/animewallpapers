// 仅 smoke-test 特性构建会注入：验证真实 WebView 中的 IPC、DOM 与资源解码。
(async () => {
  const requestedMode = '__SMOKE_MODE__';
  const thousand = ['grid', 'grid-keyboard', 'display-save', 'display-restore'].includes(requestedMode);
  const settingsTest = requestedMode.startsWith('settings-');
  const isDecoded = (image) => image.dataset.decoded === 'true' && image.complete && image.naturalWidth > 0;
  let maxPublishBatch = 0;
  const batches = new MutationObserver((records) => {
    const published = records.filter((record) => record.target.dataset.decoded === 'true').length;
    maxPublishBatch = Math.max(maxPublishBatch, published);
  });
  batches.observe(document, { subtree: true, attributes: true, attributeFilter: ['data-decoded'] });
  const mode = ['live', 'webpage', 'search-api', 'search-webpage'].includes(requestedMode) ? 'live' : 'offline';
  const waitFor = async (condition) => {
    const deadline = Date.now() + 25000;
    while (Date.now() < deadline) {
      if (condition()) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw new Error('冒烟测试超时');
  };
  const checkPriorities = async () => {
    const deadline = Date.now() + 3000;
    while (Date.now() < deadline) {
      const images = [...document.querySelectorAll('.post-card img')];
      let matches = images.length >= 3;
      for (const image of images) {
        if (!image.getAttribute('src')) { matches = false; continue; }
        const resource = decodeURIComponent(new URL(image.src).pathname.slice(1));
        const actual = await window.__TAURI_INTERNALS__.invoke('preview_lease_priority', { resource });
        if (actual !== image.dataset.priority) matches = false;
      }
      if (matches) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw new Error('预览优先级未更新');
  };
  let passed = false;
  let posts = 0;
  let decoded = 0;
  let firstPreview = '';
  let stage = 'offline-list';
  try {
    await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage });
    await waitFor(() => thousand
      ? document.querySelector('.grid-viewport')?.dataset.total === '1000' && document.querySelectorAll('.post-card').length > 0
      : document.querySelectorAll('.post-card').length === (['query-restore', 'home-restore'].includes(requestedMode) ? 1 : 3));
    stage = 'offline-images';
    await waitFor(() => document.querySelectorAll('img').length >= (['query-restore', 'home-restore'].includes(requestedMode) ? 1 : 3) && [...document.querySelectorAll('img')].every(isDecoded));
    firstPreview = document.querySelector('img').src;
    await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage: 'decoded' });
    if(requestedMode === 'tag-completion' || requestedMode === 'tag-completion-api') {
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const input=document.querySelector('[data-setting="search"]');
      const type=(value)=>{input.focus();input.value=value;input.setSelectionRange(value.length,value.length);input.dispatchEvent(new Event('input',{bubbles:true}));};
      const key=(value)=>input.dispatchEvent(new KeyboardEvent('keydown',{key:value,bubbles:true,cancelable:true}));
      const submit=()=>input.closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
      let snapshot=await invoke('get_settings');
      if(requestedMode==='tag-completion-api') {
        stage='tag-completion-api-contract';let generation=Date.now()*1000+500;
        for(const prefix of ['tat','fortune×','tate_no','zzzz_contract_no_tag']) {
          const page=await invoke('suggest_tags',{query:{site:'yandere',mode:'live',connection:'api',prefix,generation:++generation}});
          const rows=page.items;if(page.connection!=='api' || page.fallbackReason!==null)throw new Error('补全实际路径错误');
          if(rows.length>8 || rows.some((row,i)=>!row.name.startsWith(prefix)||row.postCount===null||row.tagType===null||(i>0&&rows[i-1].postCount<row.postCount)))throw new Error('补全前缀契约错误');
          if(prefix==='tat' && rows[0]?.name!=='tattoo' || prefix==='fortune×' && rows[0]?.name!=='fortune×world' || prefix.startsWith('zzzz') && rows.length)throw new Error('补全样本不符');
        }
        // 高代次IPC探测使用完后，新窗口UI代次仍须可继续；UI在此之前未发起补全。
        await invoke('cancel_tag_suggestions',{generation:++generation});
        stage='tag-completion-api-ui';
        const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
        await waitFor(()=>document.querySelector('.grid-viewport')?.dataset.total==='3' && !rating.disabled);
        const modeSelect=document.querySelector('[data-setting="mode"]');modeSelect.value='live';modeSelect.dispatchEvent(new Event('change',{bubbles:true}));
        await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection==='api' && document.querySelector('.grid-viewport')?.dataset.total==='24');
        type('tat');await waitFor(()=>document.querySelectorAll('[data-tag-candidate]').length===8);
        key('ArrowUp');await waitFor(()=>document.querySelector('#tag-option-7')?.getAttribute('aria-selected')==='true');
        key('ArrowDown');await waitFor(()=>document.querySelector('#tag-option-0')?.getAttribute('aria-selected')==='true');
        if(!document.querySelector('[data-tag-candidate="tatekawa_mako"]').textContent.includes('画师') || !document.querySelector('[data-tag-candidate="tatsumaki_(one_punch_man)"]').textContent.includes('角色'))throw new Error('实时类型未显示');
        document.querySelector('[data-tag-candidate="tattoo"]').click();await waitFor(()=>input.value==='tattoo' && !document.querySelector('[data-tag-candidate]'));
        if(document.querySelector('.grid-viewport')?.dataset.total!=='24' || (await invoke('get_settings')).lastSearch?.tags?.length)throw new Error('实时选择自动提交');
        stage='tag-completion-webpage-candidate';
        const connection=document.querySelector('[data-setting="connection"]');connection.value='webpage';connection.dispatchEvent(new Event('change',{bubbles:true}));
        await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection==='webpage');
        type('tat');await waitFor(()=>document.querySelector('[data-tag-candidate="tattoo"]'));
        if(document.querySelector('[data-tag-connection]')?.dataset.tagConnection!=='webpage' || document.querySelectorAll('[data-tag-candidate]').length!==8 || !document.querySelector('[data-tag-candidate="tatekawa_mako"]').textContent.includes('画师'))throw new Error('网页候选或类型未显示');
        document.querySelector('[data-tag-candidate="tattoo"]').click();await waitFor(()=>input.value==='tattoo' && !document.querySelector('[data-tag-candidate]'));
        if(document.querySelector('.grid-viewport')?.dataset.total!=='24' || (await invoke('get_settings')).lastSearch?.tags?.length)throw new Error('网页选择自动提交');
        modeSelect.value='offline';modeSelect.dispatchEvent(new Event('change',{bubbles:true}));
        type('');submit();await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection==='offline' && document.querySelector('.grid-viewport')?.dataset.total==='3');
        snapshot=await invoke('get_settings');
      }
      stage='tag-completion-offline-candidate';type('tat');
      await waitFor(()=>document.querySelector('[data-tag-candidate="tattoo"]') || document.querySelector('[data-tag-completion]')?.textContent.includes('标签补全失败'));
      stage='tag-completion-offline-count';
      if(document.querySelectorAll('[data-tag-candidate]').length!==1)throw new Error('离线候选条数错误');
      stage='tag-completion-offline-metadata';
      if(!document.querySelector('[data-tag-completion]').textContent.includes('数量未知'))throw new Error('离线候选泄漏全站元数据');
      stage='tag-completion-keyboard-draft';key('ArrowDown');key('Enter');
      await waitFor(()=>input.value==='tattoo' && !document.querySelector('[data-tag-candidate]'));
      if(document.querySelectorAll('.post-card').length!==3 || JSON.stringify((await invoke('get_settings')).lastSearch)!==JSON.stringify(snapshot.lastSearch))throw new Error('选择候选自动提交了查询');
      stage='tag-completion-submit';submit();await waitFor(()=>document.querySelector('.grid-viewport')?.dataset.total==='2');
      stage='tag-completion-exclusion';type('-tat');await waitFor(()=>document.querySelector('[data-tag-candidate="tattoo"]'));
      document.querySelector('[data-tag-candidate="tattoo"]').click();await waitFor(()=>input.value==='-tattoo');submit();await waitFor(()=>document.querySelector('.grid-viewport')?.dataset.total==='1');
      stage='tag-completion-stale-input';type('tat');type('sei');await waitFor(()=>document.querySelector('[data-tag-candidate="seifuku"]'));
      if(document.querySelector('[data-tag-candidate="tattoo"]'))throw new Error('旧候选未清除');key('Escape');await waitFor(()=>!document.querySelector('[data-tag-completion]'));
      stage='tag-completion-reset';type('');submit();await waitFor(()=>document.querySelector('.grid-viewport')?.dataset.total==='3');
      await waitFor(()=>[...document.querySelectorAll('.post-card img')].every(isDecoded));
    }
    if(requestedMode.startsWith('aspect-range-')) {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      if(requestedMode.endsWith('-api') || requestedMode.endsWith('-webpage')) {
        const preference=requestedMode.endsWith('-api')?'api':'webpage';let generation=Date.now()*1000+500;
        const cases=[[0.5,2,1],[0.5,2,2],[1.5,null,1],[null,0.7,1],[1,1,1],[1.778,1.778,1],[1.778,null,1],[null,0.667,1],[100,100,1]];
        for(const [min,max,page] of cases) {
          stage=`${requestedMode}-${min}-${max}-${page}-list`;
          const result=await invoke('list_posts',{spec:{site:'yandere',rating:'safe',limit:3,page,aspectRatio:{min,max}},mode:'live',connection:preference,generation:++generation});
          if(result.connection!==preference || result.posts.some(post=>{const width=BigInt(post.width),height=BigInt(post.height);if(width<=0n || height<=0n)return true;const units=(width*2000n+height)/(height*2n);return post.contentRating!=='safe' || post.tags.includes('flash') || min!=null && units<BigInt(Math.round(min*1000)) || max!=null && units>BigInt(Math.round(max*1000));}))throw new Error('站点比例范围契约错误');
          if(min===100){if(result.posts.length)throw new Error('比例应为空结果');}else if(result.posts.length!==3)throw new Error('比例条数错误');
          if(min===0.5 && page===1) {
            if(preference==='webpage' && result.hasNext!==true)throw new Error('比例网页分页丢失');
            for(const post of result.posts) {
              stage=`${requestedMode}-preview-${post.postId}-acquire`;
              const resource=await invoke('acquire_preview',{token:post.previewToken,priority:'visible'});const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
              stage=`${requestedMode}-preview-${post.postId}-decode`;await image.decode();if(!image.naturalWidth)throw new Error('比例预览未解码');image.remove();await invoke('release_preview',{resource});
            }
          }
        }
      } else {
        const fields=['aspect-min','aspect-max','width-min','width-max','height-min','height-max','score-min','score-max','search'].map(name=>document.querySelector(`[data-setting="${name}"]`));
        const ids=()=>[...document.querySelectorAll('.post-card')].map(card=>card.dataset.postId).join();
        const apply=(values)=>{fields.forEach((input,index)=>{input.value=values[index]??'';input.dispatchEvent(new Event('input',{bubbles:true}));});fields[0].closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));};
        const ready=expected=>ids()===expected && document.querySelector('.grid-viewport')?.getAttribute('aria-busy')==='false' && !document.querySelector('[role="alert"]');
        const persisted=async(condition)=>{const deadline=Date.now()+5000;while(Date.now()<deadline){const settings=await invoke('get_settings');if(condition(settings.lastSearch))return;await new Promise(resolve=>setTimeout(resolve,50));}throw new Error('比例最近查询未保存');};
        if(requestedMode.endsWith('-save')) {
          apply(['1.5']);await waitFor(()=>ready('1270237'));await persisted(spec=>spec.aspectRatio?.min===1.5 && spec.aspectRatio.max==null);
          apply(['2','0.5','','','','','6','11','tattoo']);await waitFor(()=>document.querySelector('[role="alert"]'));
          const previous=await invoke('get_settings');if(ids()!=='1270237' || previous.lastSearch.aspectRatio.min!==1.5 || previous.lastSearch.aggregateScore!=null || previous.lastSearch.tags.length)throw new Error('非法比例污染查询');
          apply(['','0.7']);await waitFor(()=>ready('1270233'));await persisted(spec=>spec.aspectRatio?.min==null && spec.aspectRatio.max===0.7);
          apply(['1.778','1.778']);await waitFor(()=>ready('1270237'));await persisted(spec=>spec.aspectRatio?.min===1.778 && spec.aspectRatio.max===1.778);
          apply(['100','100']);await waitFor(()=>ready(''));await persisted(spec=>spec.aspectRatio?.min===100 && spec.aspectRatio.max===100);
          apply(['0.5','2','2400','4000','2000','4100','3','11','tattoo']);await waitFor(()=>ready('1270237,1270233'));
          document.querySelector('[data-action="saved-searches"]').click();await waitFor(()=>document.querySelector('[data-action="create-saved"]') && !document.querySelector('[data-action="create-saved"]').disabled);
          const name=document.querySelector('[data-setting="saved-name"]');name.value='比例尺寸总分标签';name.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('[data-action="create-saved"]').click();await waitFor(()=>document.querySelector('[data-action="apply-saved"]'));document.querySelector('[data-action="close-saved"]').click();
          apply([]);await waitFor(()=>ready('1270237,1270235,1270233'));await persisted(spec=>spec.aspectRatio==null && spec.width==null);
          document.querySelector('[data-saved-search]').click();await waitFor(()=>ready('1270237,1270233') && fields[0].value==='0.5' && fields[1].value==='2' && fields[8].value==='tattoo');
          apply(['0.5','2','2400','4000','2000','4100','3','11']);
        }
        await waitFor(()=>ready('1270237,1270235,1270233') && fields[0].value==='0.5' && fields[1].value==='2' && fields[2].value==='2400' && fields[4].value==='2000' && [...document.querySelectorAll('.post-card img')].every(isDecoded));
        await persisted(spec=>spec.aspectRatio?.min===0.5 && spec.aspectRatio.max===2 && spec.width?.min===2400 && spec.height?.max===4100 && spec.aggregateScore?.max===11 && spec.tags.length===0);
        const saved=await invoke('get_saved_searches');if(saved[0]?.spec.aspectRatio?.min!==0.5 || saved[0]?.spec.aspectRatio.max!==2 || saved[0]?.spec.width?.min!==2400 || saved[0]?.spec.height?.max!==4100 || saved[0]?.spec.aggregateScore?.min!==3 || saved[0]?.spec.tags.join()!=='tattoo')throw new Error('比例保存定义丢失');
        if(!document.querySelector('[data-status="aspect"]')?.textContent.includes('站点比例'))throw new Error('站点比例提示丢失');
      }
    }
    if(requestedMode.startsWith('dimensions-')) {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      if(requestedMode.endsWith('-api') || requestedMode.endsWith('-webpage')) {
        const preference=requestedMode.endsWith('-api')?'api':'webpage';let generation=Date.now()*1000+500;
        const cases=[{width:{min:2400,max:4000},height:{min:2000,max:4100},page:1},{width:{min:2400,max:4000},height:{min:2000,max:4100},page:2},{width:{min:4000},page:1},{height:{max:2250},page:1},{width:{min:4000,max:4000},page:1},{width:{min:100000,max:100000},page:1}];
        for(const spec of cases) {
          stage=`${requestedMode}-${cases.indexOf(spec)}-list`;
          const result=await invoke('list_posts',{spec:{site:'yandere',rating:'safe',limit:3,...spec},mode:'live',connection:preference,generation:++generation});
          if(result.connection!==preference || result.posts.some(post=>post.contentRating!=='safe' || post.width<=0 || post.height<=0 || post.tags.includes('flash') || spec.width?.min!=null&&post.width<spec.width.min || spec.width?.max!=null&&post.width>spec.width.max || spec.height?.min!=null&&post.height<spec.height.min || spec.height?.max!=null&&post.height>spec.height.max))throw new Error('尺寸范围契约错误');
          if(spec.width?.min===100000){if(result.posts.length)throw new Error('尺寸应为空结果');}else if(result.posts.length!==3)throw new Error('尺寸条数错误');
          if(cases.indexOf(spec)===0) {
            if(preference==='webpage' && result.hasNext!==true)throw new Error('尺寸网页分页丢失');
            for(const post of result.posts) {
              stage=`${requestedMode}-preview-${post.postId}-acquire`;
              const resource=await invoke('acquire_preview',{token:post.previewToken,priority:'visible'});const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
              stage=`${requestedMode}-preview-${post.postId}-decode`;
              await image.decode();if(!image.naturalWidth)throw new Error('尺寸预览未解码');image.remove();await invoke('release_preview',{resource});
            }
          }
        }
      } else {
        const fields=['width-min','width-max','height-min','height-max','score-min','score-max','search'].map(name=>document.querySelector(`[data-setting="${name}"]`));
        const ids=()=>[...document.querySelectorAll('.post-card')].map(card=>card.dataset.postId).join();
        const apply=(values)=>{fields.forEach((input,index)=>{input.value=values[index]??'';input.dispatchEvent(new Event('input',{bubbles:true}));});fields[0].closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));};
        const ready=(expected)=>ids()===expected && document.querySelector('.grid-viewport')?.getAttribute('aria-busy')==='false' && !document.querySelector('[role="alert"]');
        const persisted=async(condition)=>{const deadline=Date.now()+5000;while(Date.now()<deadline){const settings=await invoke('get_settings');if(condition(settings.lastSearch))return;await new Promise(resolve=>setTimeout(resolve,50));}throw new Error('尺寸最近查询未保存');};
        if(requestedMode.endsWith('-save')) {
          apply(['3000']);await waitFor(()=>ready('1270237'));await persisted(spec=>spec.width?.min===3000 && spec.height==null);
          apply(['4100','3000','','','6','11','tattoo']);await waitFor(()=>document.querySelector('[role="alert"]'));
          const previous=await invoke('get_settings');if(ids()!=='1270237' || previous.lastSearch.width.min!==3000 || previous.lastSearch.aggregateScore!=null || previous.lastSearch.tags.length)throw new Error('非法尺寸污染查询');
          apply(['','','','2250']);await waitFor(()=>ready('1270237'));await persisted(spec=>spec.width==null && spec.height?.max===2250);
          apply(['4000','4000']);await waitFor(()=>ready('1270237'));await persisted(spec=>spec.width?.min===4000 && spec.width.max===4000 && spec.height==null);
          apply(['2400','4000','2000','4100','3','11','tattoo']);await waitFor(()=>ready('1270237,1270233'));
          document.querySelector('[data-action="saved-searches"]').click();await waitFor(()=>document.querySelector('[data-action="create-saved"]') && !document.querySelector('[data-action="create-saved"]').disabled);
          const name=document.querySelector('[data-setting="saved-name"]');name.value='尺寸总分标签';name.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('[data-action="create-saved"]').click();await waitFor(()=>document.querySelector('[data-action="apply-saved"]'));document.querySelector('[data-action="close-saved"]').click();
          apply([]);await waitFor(()=>ready('1270237,1270235,1270233'));await persisted(spec=>spec.width==null && spec.height==null);
          document.querySelector('[data-saved-search]').click();await waitFor(()=>ready('1270237,1270233') && fields[0].value==='2400' && fields[2].value==='2000' && fields[6].value==='tattoo');
          apply(['2400','4000','2000','4100','3','11']);
        }
        await waitFor(()=>ready('1270237,1270235,1270233') && fields[0].value==='2400' && fields[1].value==='4000' && fields[2].value==='2000' && fields[3].value==='4100' && [...document.querySelectorAll('.post-card img')].every(isDecoded));
        await persisted(spec=>spec.width?.min===2400 && spec.width.max===4000 && spec.height?.min===2000 && spec.height.max===4100 && spec.aggregateScore?.min===3 && spec.aggregateScore.max===11 && spec.tags.length===0);
        const saved=await invoke('get_saved_searches');if(saved[0]?.spec.width?.min!==2400 || saved[0]?.spec.width.max!==4000 || saved[0]?.spec.height?.min!==2000 || saved[0]?.spec.height.max!==4100 || saved[0]?.spec.aggregateScore?.min!==3 || saved[0]?.spec.tags.join()!=='tattoo')throw new Error('尺寸保存定义丢失');
      }
    }
    if (requestedMode.startsWith('score-range-')) {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      if(requestedMode.endsWith('-api') || requestedMode.endsWith('-webpage')) {
        const preference=requestedMode.endsWith('-api')?'api':'webpage';let generation=Date.now()*1000+500;
        for(const [min,max,page] of [[10,20,1],[10,20,2],[100,null,1],[null,5,1],[1000000000,1000000000,1],[-5,-1,1]]) {
          stage=`${requestedMode}-${min}-${max}-${page}`;
          const result=await invoke('list_posts',{spec:{site:'yandere',rating:'safe',page,limit:3,aggregateScore:{min,max}},mode:'live',connection:preference,generation:++generation});
          if(result.connection!==preference || result.posts.some(post=>post.contentRating!=='safe' || min!==null&&post.aggregateScore<min || max!==null&&post.aggregateScore>max))throw new Error('总分范围契约错误');
          if(min===1000000000 || min===-5){if(result.posts.length)throw new Error('应为空结果');}else if(result.posts.length!==3)throw new Error('范围结果条数错误');
          if(min===10 && page===1)for(const post of result.posts) {
            const resource=await invoke('acquire_preview',{token:post.previewToken,priority:'visible'});
            const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
            await image.decode();if(!image.naturalWidth)throw new Error('范围预览未解码');image.remove();await invoke('release_preview',{resource});
          }
        }
      } else {
        const minimum=document.querySelector('[data-setting="score-min"]'),maximum=document.querySelector('[data-setting="score-max"]'),tags=document.querySelector('[data-setting="search"]');
        const ids=()=>[...document.querySelectorAll('.post-card')].map(card=>card.dataset.postId).join();
        const apply=(min,max,tag='')=>{for(const [input,value] of [[minimum,min],[maximum,max],[tags,tag]]){input.value=value;input.dispatchEvent(new Event('input',{bubbles:true}));}minimum.closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));};
        if(requestedMode.endsWith('-save')) {
          apply('6','11');await waitFor(()=>ids()==='1270235,1270233');
          apply('12','6','tattoo');await waitFor(()=>document.querySelector('[role="alert"]'));
          const before=await invoke('get_settings');if(ids()!=='1270235,1270233' || before.lastSearch.aggregateScore.min!==6 || before.lastSearch.tags.length)throw new Error('非法范围污染已应用查询');
          apply('','5');await waitFor(()=>ids()==='1270237');
          apply('10','');await waitFor(()=>ids()==='1270233');
          apply('3','11','tattoo');await waitFor(()=>ids()==='1270237,1270233');
          document.querySelector('[data-action="saved-searches"]').click();await waitFor(()=>document.querySelector('[data-action="create-saved"]') && !document.querySelector('[data-action="create-saved"]').disabled);
          const name=document.querySelector('[data-setting="saved-name"]');name.value='范围标签';name.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('[data-action="create-saved"]').click();await waitFor(()=>document.querySelector('[data-action="apply-saved"]'));document.querySelector('[data-action="close-saved"]').click();
          apply('','');await waitFor(()=>ids()==='1270237,1270235,1270233');
          document.querySelector('[data-saved-search]').click();await waitFor(()=>minimum.value==='3' && maximum.value==='11' && tags.value==='tattoo' && ids()==='1270237,1270233');
          apply('3','11');
        }
        await waitFor(()=>minimum.value==='3' && maximum.value==='11' && ids()==='1270237,1270235,1270233' && [...document.querySelectorAll('.post-card img')].every(isDecoded));
        const settings=await invoke('get_settings'),saved=await invoke('get_saved_searches');
        if(settings.lastSearch.aggregateScore.min!==3 || settings.lastSearch.aggregateScore.max!==11 || saved[0]?.spec.aggregateScore.min!==3 || saved[0]?.spec.aggregateScore.max!==11 || saved[0]?.spec.tags.join()!=='tattoo')throw new Error('范围持久化丢失');
      }
    }
    if(requestedMode==='order-api' || requestedMode==='order-webpage') {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const preference=requestedMode==='order-api'?'api':'webpage';
      const generation=Date.now()*1000+500;
      const get=(page)=>invoke('list_posts',{spec:{site:'yandere',rating:'safe',page,limit:3,direction:'asc'},mode:'live',connection:preference,generation:generation+page});
      const first=await get(1);
      if(first.connection!==preference || first.posts.map(post=>post.postId).join()!=='3,5,7')throw new Error('源站升序首页身份／路径错误');
      if(preference==='webpage' && first.hasNext!==true)throw new Error('升序网页下一页丢失');
      for(const post of first.posts) {
        const resource=await invoke('acquire_preview',{token:post.previewToken,priority:'visible'});
        const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
        await image.decode();if(!image.naturalWidth)throw new Error('升序真实预览未解码');image.remove();await invoke('release_preview',{resource});
      }
      const second=await get(2);
      if(second.connection!==preference || second.posts.map(post=>post.postId).join()!=='10,13,17')throw new Error('源站升序第二页身份／路径错误');
    }
    if(['score-api','score-webpage','area-api','area-webpage','ratio-api','ratio-webpage'].includes(requestedMode)) {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const preference=requestedMode.endsWith('-api')?'api':'webpage';
      const areaOrder=requestedMode.startsWith('area-');
      const ratioOrder=requestedMode.startsWith('ratio-');
      const selectedSort=ratioOrder?'ratio':areaOrder?'area':'score';
      let generation=Date.now()*1000+500;
      if(ratioOrder) {
        let rejected=false;
        try { await invoke('list_posts',{spec:{site:'yandere',rating:'safe',page:1,limit:3,sort:'ratio',direction:'asc'},mode:'live',connection:preference,generation:++generation}); }
        catch(cause){rejected=cause?.code==='query_unverified';}
        if(!rejected)throw new Error('宽高比升序未在源站请求前拒绝');
      }
      for(const direction of ratioOrder?['desc']:['desc','asc']) {
        let previous=null;let previousPost=null;
        for(const page of [1,2]) {
          stage=`${requestedMode}-${direction}-${page}-list`;
          const result=await invoke('list_posts',{spec:{site:'yandere',rating:'safe',page,limit:3,sort:selectedSort,direction},mode:'live',connection:preference,generation:++generation});
          stage=`${requestedMode}-${direction}-${page}-order`;
          if(result.connection!==preference || result.posts.length!==3 || result.posts.some(post=>post.contentRating!=='safe'))throw new Error('排序路径／条数／分级错误');
          for(const post of result.posts) {
            const value=areaOrder?BigInt(post.width)*BigInt(post.height):BigInt(post.aggregateScore);
            if((areaOrder || ratioOrder) && (post.width<=0 || post.height<=0 || post.tags.includes('flash')))throw new Error('几何排序范围错误');
            if(ratioOrder && previousPost) {
              const left=BigInt(previousPost.width)*BigInt(post.height);const right=BigInt(post.width)*BigInt(previousPost.height);
              if(direction==='asc'?left>right:left<right)throw new Error('宽高比方向错误');
            } else if(!ratioOrder && previous!==null && (direction==='asc'?value<previous:value>previous))throw new Error('排序方向错误');
            previous=value;previousPost=post;
            if(page===1 && direction==='desc') {
              stage=`${requestedMode}-${direction}-preview-acquire`;
              const resource=await invoke('acquire_preview',{token:post.previewToken,priority:'visible'});
              const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
              stage=`${requestedMode}-${direction}-preview-decode`;
              await image.decode();if(!image.naturalWidth)throw new Error('排序真实预览未解码');image.remove();await invoke('release_preview',{resource});
            }
          }
          stage=`${requestedMode}-${direction}-${page}-pagination`;
          if(preference==='webpage' && page===1 && result.hasNext!==true)throw new Error('排序网页分页丢失');
        }
      }
    }
    if(['order-save','order-restore','score-save','score-restore','area-save','area-restore','ratio-save','ratio-restore'].includes(requestedMode)) {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const direction=document.querySelector('[data-setting="direction"]');
      const scoreOrder=requestedMode.startsWith('score-');
      const areaOrder=requestedMode.startsWith('area-');
      const ratioOrder=requestedMode.startsWith('ratio-');
      const selectedSort=ratioOrder?'ratio':areaOrder?'area':scoreOrder?'score':'latest';
      const storedDirection=ratioOrder?'desc':'asc';
      const sort=document.querySelector('[data-setting="sort"]');
      const ascIds=ratioOrder?'1270237,1270235,1270233':areaOrder?'1270237,1270233,1270235':scoreOrder?'1270237,1270235,1270233':'1270233,1270235,1270237';
      const ascTags=ratioOrder?'1270237,1270233':scoreOrder || areaOrder?'1270237,1270233':'1270233,1270237';
      const descTags=ratioOrder?'1270233,1270237':scoreOrder || areaOrder?'1270233,1270237':'1270237,1270233';
      const ids=()=>[...document.querySelectorAll('.post-card')].map(card=>card.dataset.postId).join();
      const input=document.querySelector('[data-setting="search"]');
      if(requestedMode.endsWith('-save')) {
        if(scoreOrder || areaOrder || ratioOrder){sort.value=selectedSort;sort.dispatchEvent(new Event('change',{bubbles:true}));await waitFor(()=>ids()===(ratioOrder?'1270237,1270235,1270233':areaOrder?'1270235,1270233,1270237':'1270233,1270235,1270237'));}
        direction.value=storedDirection;direction.dispatchEvent(new Event('change',{bubbles:true}));
        await waitFor(()=>ids()===ascIds);
        input.value='tattoo';input.dispatchEvent(new Event('input',{bubbles:true}));input.closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
        await waitFor(()=>ids()===ascTags);
        document.querySelector('[data-action="saved-searches"]').click();
        await waitFor(()=>document.querySelector('[data-action="create-saved"]') && !document.querySelector('[data-action="create-saved"]').disabled);
        const name=document.querySelector('[data-setting="saved-name"]');name.value=ratioOrder?'宽高比降序':'升序标签';name.dispatchEvent(new Event('input',{bubbles:true}));
        document.querySelector('[data-action="create-saved"]').click();await waitFor(()=>document.querySelector('[data-action="apply-saved"]'));
        const saved=await invoke('get_saved_searches');if(saved[0]?.spec.direction!==storedDirection || saved[0]?.spec.tags.join()!=='tattoo' || saved[0]?.spec.sort!==selectedSort)throw new Error('保存搜索丢失排序');
        document.querySelector('[data-action="close-saved"]').click();
        // 切回默认再应用固定入口，确认恢复排序并从第一页检索。
        if(ratioOrder){sort.value='area';sort.dispatchEvent(new Event('change',{bubbles:true}));}
        direction.value='desc';direction.dispatchEvent(new Event('change',{bubbles:true}));await waitFor(()=>ids()===descTags);
        document.querySelector('[data-saved-search]').click();await waitFor(()=>direction.value===storedDirection && sort.value===selectedSort && ids()===ascTags);
        input.value='';input.dispatchEvent(new Event('input',{bubbles:true}));input.closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
      }
      await waitFor(()=>direction.value===storedDirection && ids()===ascIds && [...document.querySelectorAll('.post-card img')].every(isDecoded));
      if(areaOrder && !document.querySelector('[data-status="area-scope"]')?.textContent.includes('flash'))throw new Error('面积范围提示丢失');
      if(ratioOrder && !document.querySelector('[data-status="ratio-scope"]')?.textContent.includes('flash'))throw new Error('宽高比范围提示丢失');
      if(ratioOrder && !direction.querySelector('option[value="asc"]').disabled)throw new Error('未验证宽高比方向仍可选');
      const until=Date.now()+5000;let persisted=false;
      while(Date.now()<until){const settings=await invoke('get_settings');if(settings.lastSearch?.direction===storedDirection && settings.lastSearch.page===1 && !settings.lastSearch.tags.length && settings.lastSearch.sort===selectedSort){persisted=true;break;}await new Promise(resolve=>setTimeout(resolve,50));}
      if(!persisted)throw new Error('重启排序未持久化');
      const saved=await invoke('get_saved_searches');if(saved[0]?.spec.direction!==storedDirection || saved[0]?.spec.sort!==selectedSort || sort.value!==selectedSort)throw new Error('命名排序未恢复');
    }
    if(requestedMode==='saved-tag-search') {
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const viewer=()=>document.querySelector('.image-viewer');
      const favorites=()=>document.querySelector('[aria-labelledby="favorites-title"]');
      const history=()=>document.querySelector('[aria-labelledby="view-history-title"]');
      const input=document.querySelector('[data-setting="search"]');
      const rating=document.querySelector('[data-setting="rating"]');
      const site=document.querySelector('[data-setting="site"]');
      const tag=(name)=>[...viewer().querySelectorAll('.tag-chip')].find(button=>button.getAttribute('aria-label').endsWith(`：${name}`));
      const waitGrid=async(count)=>{await waitFor(()=>document.querySelector('.grid-viewport')?.dataset.total===String(count) && [...document.querySelectorAll('.post-card img')].length===count && [...document.querySelectorAll('.post-card img')].every(isDecoded));};
      const waitStored=async(name)=>{
        const until=Date.now()+5000;
        while(Date.now()<until){const settings=await invoke('get_settings');if(settings.lastSearch?.tags.join()===name && settings.lastSearch?.page===1 && settings.rating==='safe')return;await new Promise(resolve=>setTimeout(resolve,50));}
        throw new Error('标签查询未按当前分级保存');
      };
      stage='saved-tag-seed';rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
      await waitFor(()=>!rating.disabled);await waitGrid(3);
      document.querySelector('.post-card .preview').click();await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
      viewer().querySelector('[data-action="toggle-favorite"]').click();await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
      viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());
      const read=()=>invoke('get_local_favorites',{query:{site:'yandere',rating:'all',tag:null,before:null,limit:48}});
      const before=JSON.stringify(await read());
      stage='saved-tag-failure';document.querySelector('[data-action="local-favorites"]').click();await waitFor(()=>favorites()?.querySelector('[data-action="reopen-favorite"]'));
      favorites().querySelector('[data-action="reopen-favorite"]').click();await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
      viewer().querySelector('[data-action="toggle-favorite"]').click();await new Promise(requestAnimationFrame);
      tag('tattoo').click();await new Promise(requestAnimationFrame);
      if(!viewer() || input.value!=='')throw new Error('标签切换没有等待本地写入');
      await waitFor(()=>viewer()?.textContent.includes('已暂停自动关闭'));
      if(!favorites() || input.value!=='' || JSON.stringify(await read())!==before)throw new Error('写入失败仍切换搜索或删除收藏');
      stage='saved-tag-favorites';tag('tattoo').click();await waitFor(()=>!viewer() && !favorites());
      await waitGrid(2);await waitStored('tattoo');
      if(input.value!=='tattoo' || site.value!=='yandere')throw new Error('收藏标签未进入搜索');
      stage='saved-tag-history';site.value='konachan';site.dispatchEvent(new Event('change',{bubbles:true}));
      await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection!=='offline');
      document.querySelector('[data-action="view-history"]').click();await waitFor(()=>history()?.querySelector('ol').getAttribute('aria-busy')==='false');
      const historySite=history().querySelector('[data-setting="view-history-site"]');historySite.value='yandere';historySite.dispatchEvent(new Event('change',{bubbles:true}));
      await waitFor(()=>history().querySelector('[data-action="reopen-history-post"]'));
      history().querySelector('[data-action="reopen-history-post"]').click();await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      tag('abby_(wuthering_waves)').click();await new Promise(requestAnimationFrame);
      if(!viewer() || site.value!=='konachan')throw new Error('历史标签未等待写入或过早换站');
      await waitFor(()=>!viewer() && !history());await waitGrid(1);await waitStored('abby_(wuthering_waves)');
      if(site.value!=='yandere' || input.value!=='abby_(wuthering_waves)' || rating.value!=='safe' || document.querySelector('[data-setting="mode"]').value!=='offline' || document.querySelector('[data-setting="connection"]').value!=='auto')throw new Error('历史标签身份／分级／模式／连接被错误改写');
      if(JSON.stringify(await read())!==before)throw new Error('标签检索修改收藏');
      input.value='';input.dispatchEvent(new Event('input',{bubbles:true}));input.closest('form').dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));await waitGrid(3);await waitStored('');
    }
    if (requestedMode === 'saved-reconcile') {
      const viewer=()=>document.querySelector('.image-viewer');
      const favorites=()=>document.querySelector('[aria-labelledby="favorites-title"]');
      const history=()=>document.querySelector('[aria-labelledby="view-history-title"]');
      const closeViewer=async()=>{viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());};
      // 保存两个真实离线样本，等待查看写入后返回，随后重开较旧一项。
      stage='reconcile-seed';
      for(const card of [...document.querySelectorAll('.post-card')].slice(0,2)) {
        card.querySelector('.preview').click();await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
        await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
        viewer().querySelector('[data-action="toggle-favorite"]').click();await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
        await closeViewer();
      }
      stage='reconcile-remove';
      document.querySelector('[data-action="local-favorites"]').click();await waitFor(()=>favorites()?.querySelectorAll('li').length===2);
      const oldId=favorites().querySelector('li:last-child').dataset.favoriteId;
      const selected=()=>favorites().querySelector(`[data-favorite-id="${oldId}"]`);
      selected().querySelector('[data-action="reopen-favorite"]').click();
      await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
      viewer().querySelector('[data-action="toggle-favorite"]').click();await new Promise(requestAnimationFrame);
      viewer().querySelector('[data-action="close-viewer"]').click();await new Promise(requestAnimationFrame);
      if(!viewer() || !viewer().querySelector('[data-action="toggle-favorite"]').disabled) throw new Error('写入未完成就关闭查看页');
      // Esc也应保留尚未完成的写入。
      const cancelled=new Event('cancel',{cancelable:true});viewer().dispatchEvent(cancelled);
      if(!cancelled.defaultPrevented || !viewer()) throw new Error('Esc未阻止提前关闭');
      await waitFor(()=>viewer()?.querySelector('[role="alert"]') && viewer().querySelector('[data-action="retry-favorite-state"]'));
      if(!viewer().querySelector('[data-action="toggle-favorite"]').disabled) throw new Error('收藏写入未知仍可继续切换');
      if(!viewer().textContent.includes('已暂停自动关闭') || !selected()) throw new Error('失败被关闭隐藏或原行消失');
      const afterFailure=await window.__TAURI_INTERNALS__.invoke('get_local_favorites',{query:{site:'yandere',rating:'all',tag:null,before:null,limit:48}});
      if(!afterFailure.items.some(item=>String(item.postId)===oldId)) throw new Error('失败取消删除了原收藏');
      viewer().querySelector('[data-action="retry-favorite-state"]').click();
      await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
      viewer().querySelector('[data-action="toggle-favorite"]').click();await new Promise(requestAnimationFrame);
      viewer().querySelector('[data-action="close-viewer"]').click();
      await waitFor(()=>!viewer() && !selected() && favorites().querySelector('ol').getAttribute('aria-busy')==='false');
      await waitFor(()=>document.activeElement===favorites().querySelector('[data-action="refresh-favorites"]'));
      if(favorites().querySelectorAll('li').length!==1) throw new Error('取消收藏后未自动重读管理页');
      favorites().querySelector('[data-action="close-favorites"]').click();await waitFor(()=>!favorites());
      stage='reconcile-history';
      document.querySelector('[data-action="view-history"]').click();await waitFor(()=>history()?.querySelectorAll('li').length===2);
      // 选较旧记录；成功解码后的延迟写入完成才关闭并提升到首页首项。
      const row=history().querySelector('li:last-child');const id=row.dataset.viewPostId;
      row.querySelector('[data-action="reopen-history-post"]').click();
      await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      await closeViewer();
      await waitFor(()=>history().querySelector('ol').getAttribute('aria-busy')==='false' && history().querySelector('li')?.dataset.viewPostId===id);
      await waitFor(()=>document.activeElement===history().querySelector(`[data-view-post-id="${id}"] [data-action="reopen-history-post"]`));
      history().querySelector('[data-action="close-view-history"]').click();await waitFor(()=>!history());
      if(document.querySelector('.post-card img').src!==firstPreview) throw new Error('返回破坏原网格');
    }
    if (requestedMode==='variants') {
      stage='variants-help-scope';
      document.querySelector('.app-header button[aria-label="帮助"]').click();
      await waitFor(()=>document.querySelector('.help-panel[open]'));
      const help=document.querySelector('.help-panel');
      if(!help.textContent.includes('JPEG／PNG原文件')||help.textContent.includes('下载与壁纸尚未开放'))throw new Error('帮助未反映已开放保存范围');
      help.querySelector('button').click();await waitFor(()=>!document.querySelector('.help-panel[open]'));
      stage='variants-offline';
      const viewer=()=>document.querySelector('.image-viewer');
      const opener=document.querySelector('.post-card .preview');opener.focus();opener.click();
      await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      const image=viewer().querySelector('img');const resource=image.src;
      if([...viewer().querySelector('.output-actions').querySelectorAll('button')].map(button=>button.dataset.action).join()!=='save-preferred,toggle-favorite' || !viewer().querySelector('[data-action="save-preview"]'))throw new Error('详情主要操作或明确保存版本丢失');
      const details=viewer().querySelector('[data-file-variants]');details.querySelector('summary').click();
      if(!viewer().querySelector('[data-action="open-post-link"]').disabled || !viewer().querySelector('[data-action="open-source-link"]').disabled)throw new Error('离线网页链接未禁用');
      if(!viewer().querySelector('[data-artist-tags]').textContent.includes('尚无已确认的画师标签') || [...viewer().querySelectorAll('.viewer-tags small')].some(node=>node.textContent!=='类型未确认'))throw new Error('离线标签类型被推断');
      stage='variants-offline-table';
      if(!details.open || details.querySelectorAll('tbody tr').length!==4)throw new Error('变体表未展开');
      const row=(kind)=>viewer().querySelector(`[data-variant-kind="${kind}"]`);
      if(!row('preview').textContent.includes('未知 × 未知') || !row('sample').textContent.includes('未知') || !row('original').textContent.includes('4000 × 2250'))throw new Error('离线未知元数据错误');
      if(viewer().querySelectorAll('img').length!==1 || image.src!==resource)throw new Error('展开变体加载了其他文件');
      viewer().style.width='390px';viewer().style.height='450px';await new Promise(requestAnimationFrame);
      stage='variants-offline-narrow';
      if(details.querySelector('.variant-table').clientWidth>390 || viewer().querySelector('.viewer-stage').clientHeight<120)throw new Error('窄窗口变体布局错误');
      viewer().style.width='';viewer().style.height='';
      viewer().querySelector('[data-action="zoom-in"]').click();await new Promise(requestAnimationFrame);
      stage='variants-offline-zoom';
      if(image.src!==resource)throw new Error('变体展开缩放改变预览资源');
      viewer().querySelector('.image-next').click();await waitFor(()=>row('original')?.textContent.includes('2983 × 4096') && viewer().querySelector('img') && isDecoded(viewer().querySelector('img')));
      stage='variants-offline-next';
      if(viewer().querySelector('[data-file-variants]').open || !row('original').textContent.includes('2983 × 4096'))throw new Error('切图没有重置变体信息');
      viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());
      stage='variants-offline-return';
      await waitFor(()=>document.activeElement===document.querySelector('.post-card .preview'));
    }
    if (requestedMode==='saved-reopen-webpage' || requestedMode==='variants-live') {
      const invoke=window.__TAURI_INTERNALS__.invoke;
      for(const preference of ['webpage','api','auto']) {
        stage='lookup-'+preference;
        const result=await invoke('reopen_saved_post',{key:{site:'yandere',postId:1270237},mode:'live',connection:preference});
        if(result.post.postId!==1270237 || result.connection!==(preference==='webpage'?'webpage':'api') || result.fallbackReason!==null)throw new Error('读取路径或身份错误');
        if(requestedMode==='variants-live') {
          if(!result.post.sourceUrl?.startsWith('https://'))throw new Error('真实来源链接未读取');
          if(result.post.tagTypes.tattoo!=='general')throw new Error('API／网页标签类型未读取');
          const rows=result.post.imageVariants;
          if(rows.length!==4 || rows[0].width!==300 || rows[0].height!==169 || rows[1].sizeBytes!==366779 || rows[2].sizeBytes!==2128553 || rows[3].sizeBytes!==9946406 || rows[3].format!=='png')throw new Error('真实变体元数据错误');
        }
        const resource=await invoke('acquire_preview',{token:result.post.previewToken,priority:'visible'});
        const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
        await image.decode();if(!image.naturalWidth)throw new Error('实时重开预览无法解码');
        image.remove();await invoke('release_preview',{resource});
        await invoke('add_local_favorite',{token:result.post.previewToken});
        await invoke('record_view',{token:result.post.previewToken});
        await invoke('cancel_saved_post');
      }
      if(requestedMode==='variants-live') {
        stage='tag-types-live-artist';
        const result=await invoke('reopen_saved_post',{key:{site:'yandere',postId:1262252},mode:'live',connection:'webpage'});
        if(result.post.uploader!=='moonian' || result.post.tagTypes.tatekawa_mako!=='artist' || result.post.tagTypes.palette_qualia!=='circle' || result.post.tagTypes.moonian)throw new Error('真实画师标签与投稿者未分离');
        await invoke('cancel_saved_post');
      }
      stage='lookup-webpage-unavailable';
      const before=JSON.stringify(await invoke('get_local_favorites',{query:{site:'yandere',rating:'all',limit:24}}));
      try { await invoke('reopen_saved_post',{key:{site:'yandere',postId:9007199254740991},mode:'live',connection:'webpage'});throw new Error('缺图被当成成功'); }
      catch(error) { if(error.code!=='post_unavailable')throw error; }
      if(before!==JSON.stringify(await invoke('get_local_favorites',{query:{site:'yandere',rating:'all',limit:24}})))throw new Error('失败修改收藏');
      const set=(name,value)=>{const element=document.querySelector(`[data-setting="${name}"]`);element.value=value;element.dispatchEvent(new Event('change',{bubbles:true}));};
      set('rating','safe');await waitFor(()=>!document.querySelector('[data-setting="rating"]').disabled && document.querySelector('.grid-viewport')?.dataset.total==='3');
      set('mode','live');await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection==='api');
      set('connection','webpage');await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection==='webpage');
      for(const kind of ['favorite','history']) {
        stage='lookup-webpage-'+kind+'-ui';
        document.querySelector(`[data-action="${kind==='favorite'?'local-favorites':'view-history'}"]`).click();
        const panel=()=>document.querySelector(`[aria-labelledby="${kind==='favorite'?'favorites-title':'view-history-title'}"]`);
        await waitFor(()=>panel()?.querySelector('ol')?.getAttribute('aria-busy')==='false');
        const button=()=>panel().querySelector(`[data-action="${kind==='favorite'?'reopen-favorite':'reopen-history-post'}"]`);
        button().focus();button().click();
        const viewer=()=>document.querySelector('.image-viewer');
        await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
        if(viewer().querySelector('[data-reopen-connection]')?.dataset.reopenConnection!=='webpage')throw new Error('管理页没有沿用网页路径');
        if(requestedMode==='variants-live') {
          if(viewer().querySelector('[data-action="open-post-link"]').disabled || viewer().querySelector('[data-action="open-source-link"]').disabled || !viewer().querySelector('[data-source-url]').textContent.startsWith('https://'))throw new Error('实时网页链接状态错误');
          const details=viewer().querySelector('[data-file-variants]');const source=viewer().querySelector('img').src;
          details.querySelector('summary').click();
          const expected={preview:['300 × 169','JPEG','未知'],sample:['1500 × 844','未知','366779'],jpeg:['4000 × 2250','JPEG','2128553'],original:['4000 × 2250','PNG','9946406']};
          for(const [kind,values] of Object.entries(expected)) {
            const row=details.querySelector(`[data-variant-kind="${kind}"]`);
            if(values.some(value=>!row.textContent.includes(value)))throw new Error('管理页变体展示错误');
          }
          if(viewer().querySelectorAll('img').length!==1 || viewer().querySelector('img').src!==source)throw new Error('展开变体重新加载图片');
        }
        viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());await waitFor(()=>document.activeElement===button());
        panel().querySelector(`[data-action="${kind==='favorite'?'close-favorites':'close-view-history'}"]`).click();await waitFor(()=>!panel());
      }
      stage='lookup-webpage-rating';set('rating','explicit');await waitFor(()=>!document.querySelector('[data-setting="rating"]').disabled && document.querySelector('.connection-status')?.dataset.connection==='webpage');
      try { await invoke('reopen_saved_post',{key:{site:'yandere',postId:1270237},mode:'live',connection:'webpage'});throw new Error('分级隐藏被当成成功'); }
      catch(error) { if(error.code!=='post_unavailable')throw error; }
      set('mode','offline');await waitFor(()=>document.querySelector('.connection-status')?.dataset.connection==='offline');
      set('rating','safe');await waitFor(()=>document.querySelector('.grid-viewport')?.dataset.total==='3' && [...document.querySelectorAll('.post-card img')].every(isDecoded));
    }
    if (requestedMode==='saved-reopen-live') {
      stage='saved-reopen-live';const invoke=window.__TAURI_INTERNALS__.invoke;
      const {post,connection}=await invoke('reopen_saved_post',{key:{site:'yandere',postId:1270237},mode:'live',connection:'api'});
      if(connection!=='api') throw new Error('API重开路径不符');
      if (post.site!=='yandere' || post.postId!==1270237) throw new Error('按ID读取返回错误身份');
      const resource=await invoke('acquire_preview',{token:post.previewToken,priority:'visible'});
      const image=new Image();image.src=firstPreview.slice(0,firstPreview.lastIndexOf('/')+1)+encodeURIComponent(resource);document.body.append(image);
      await image.decode();if(!image.naturalWidth) throw new Error('按ID实时预览无法解码');
      image.remove();await invoke('release_preview',{resource});await invoke('cancel_saved_post');
      if(document.querySelector('.post-card img').src!==firstPreview) throw new Error('重开替换原列表预览');
    }
    if (requestedMode==='saved-reopen' || requestedMode==='saved-reopen-restore') {
      stage=requestedMode;const invoke=window.__TAURI_INTERNALS__.invoke;
      const read=(site='yandere')=>invoke('get_local_favorites',{query:{site,rating:'all',tag:null,before:null,limit:48}});
      const panel=()=>document.querySelector('[aria-labelledby="favorites-title"]');
      const history=()=>document.querySelector('[aria-labelledby="view-history-title"]');
      const viewer=()=>document.querySelector('.image-viewer');
      if(requestedMode==='saved-reopen') {
        document.querySelector('.post-card .preview').click();await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
        await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
        viewer().querySelector('[data-action="toggle-favorite"]').click();await waitFor(()=>!viewer().querySelector('[data-action="toggle-favorite"]').disabled);
        viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());
        const post=(site,postId)=>({site,postId,width:100,height:100,uploader:'测试',contentRating:'safe',aggregateScore:0,tags:['reopen_test']});
        const json=JSON.stringify({format:'anime-wallpaper.local-favorites',version:1,items:[post('yandere',1),post('konachan',1)]});
        const expected=await invoke('preview_favorite_import',{json});await invoke('import_local_favorites',{json,expected});
      }
      const before=JSON.stringify([await read(),await read('konachan')]);
      document.querySelector('[data-action="local-favorites"]').click();await waitFor(()=>panel()?.querySelector('ol').getAttribute('aria-busy')==='false');
      const reopen=()=>panel().querySelector('[data-favorite-id="1270237"] [data-action="reopen-favorite"]');
      stage='saved-reopen-cancel';reopen().focus();reopen().click();await waitFor(()=>panel().querySelector('[data-action="cancel-reopen"]'));
      await waitFor(()=>document.activeElement===panel().querySelector('[data-action="cancel-reopen"]'));
      panel().querySelector('[data-action="cancel-reopen"]').click();await waitFor(()=>!panel().querySelector('[data-action="cancel-reopen"]'));
      await waitFor(()=>document.activeElement===reopen());
      await invoke('cancel_saved_post');
      stage='saved-reopen-favorite';reopen().focus();reopen().click();
      await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      const lease=decodeURIComponent(new URL(viewer().querySelector('img').src).pathname.slice(1));
      viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());
      await waitFor(()=>document.activeElement===reopen());
      if(document.querySelector('.post-card img').src!==firstPreview) throw new Error('收藏重开破坏原网格');
      await invoke('cancel_saved_post');if(await invoke('preview_lease_active',{resource:lease})) throw new Error('重开租约未释放');
      stage='saved-reopen-missing';panel().querySelector('[data-favorite-id="1"] [data-action="reopen-favorite"]').click();
      await waitFor(()=>panel().querySelector('[role="alert"]'));if(viewer()) throw new Error('无样本错误变成图片');
      panel().querySelector('[data-action="retry-reopen"]').click();await new Promise(requestAnimationFrame);await waitFor(()=>panel().querySelector('[role="alert"]'));
      if(JSON.stringify([await read(),await read('konachan')])!==before) throw new Error('重开失败删除／覆盖收藏');
      panel().querySelector('[data-action="cancel-reopen"]').click();await waitFor(()=>!panel().querySelector('[data-action="cancel-reopen"]'));
      const site=panel().querySelector('[data-setting="favorite-site"]');site.value='konachan';site.dispatchEvent(new Event('change',{bubbles:true}));
      await new Promise(requestAnimationFrame);await waitFor(()=>panel().querySelector('ol').getAttribute('aria-busy')==='false');
      panel().querySelector('[data-action="reopen-favorite"]').click();await waitFor(()=>panel().querySelector('[role="alert"]'));
      if(!panel().querySelector('[role="alert"]').textContent.includes('尚未验证')) throw new Error('Konachan未验证错误不明确');
      panel().querySelector('[data-action="close-favorites"]').click();await waitFor(()=>!panel());
      stage='saved-reopen-history';document.querySelector('[data-action="view-history"]').click();await waitFor(()=>history()?.querySelector('ol').getAttribute('aria-busy')==='false');
      const button=history().querySelector('[data-action="reopen-history-post"]');const historyPost=button.closest('li').dataset.viewPostId;button.focus();button.click();
      await waitFor(()=>history().querySelector('[data-action="cancel-reopen"]'));
      await waitFor(()=>document.activeElement===history().querySelector('[data-action="cancel-reopen"]'));
      history().querySelector('[data-action="cancel-reopen"]').focus();history().querySelector('[data-action="cancel-reopen"]').click();
      await waitFor(()=>document.activeElement===button&&!history().querySelector('[data-action="cancel-reopen"]'));
      await invoke('cancel_saved_post');button.click();
      await waitFor(()=>viewer()?.querySelector('img') && isDecoded(viewer().querySelector('img')));
      viewer().querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!viewer());
      await waitFor(()=>document.activeElement===history().querySelector(`[data-view-post-id="${historyPost}"] [data-action="reopen-history-post"]`));
      history().querySelector('[data-action="close-view-history"]').click();await waitFor(()=>!history());
      if(JSON.stringify([await read(),await read('konachan')])!==before) throw new Error('历史重开改变收藏');
    }
    if (requestedMode === 'grid-keyboard') {
      const viewport=document.querySelector('.grid-viewport');
      const button=(index)=>viewport.querySelector(`[data-grid-index="${index}"]`);
      const active=()=>Number(document.activeElement?.dataset.gridIndex ?? -1);
      const bounded=()=>viewport.querySelectorAll('.post-card').length <= (Math.ceil(viewport.clientHeight/Number(viewport.dataset.stride))+3)*Number(viewport.dataset.columns);
      const key=(value,options={})=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:value,bubbles:true,cancelable:true,...options}));
      const move=async(value,index,options={})=>{key(value,options);await waitFor(()=>active()===index && bounded());};
      const oneTabStop=()=>viewport.querySelectorAll('.preview[tabindex="0"]').length===1;
      stage='keyboard-start';button(0).focus();
      if (!oneTabStop()) throw new Error('图片网格没有唯一Tab入口');
      await move('ArrowRight',1);await move('ArrowLeft',0);
      const columns=Number(viewport.dataset.columns);
      await move('ArrowDown',columns);await move('ArrowUp',0);
      key('ArrowRight');key('ArrowRight');key('ArrowRight');await waitFor(()=>active()===3);
      stage='keyboard-unmounted-end';await move('End',999,{ctrlKey:true});
      if (button(0) || !button(999) || !oneTabStop()) throw new Error('首尾导航未虚拟化');
      await move('Home',Math.floor(999/columns)*columns);await move('End',999);
      const pageRows=Math.max(1,Math.floor(viewport.clientHeight/Number(viewport.dataset.stride)));
      const pageUp=Math.max(0,Math.floor(999/columns)-pageRows)*columns+999%columns;
      await move('PageUp',pageUp);await move('PageDown',999);
      stage='keyboard-resize-focus';viewport.style.width='330px';
      await waitFor(()=>Number(viewport.dataset.columns)!==columns && active()===999 && bounded());
      viewport.style.width='';await waitFor(()=>Number(viewport.dataset.columns)===columns && active()===999 && bounded());
      const unchanged=active();key('ArrowLeft',{ctrlKey:true});key('ArrowLeft',{shiftKey:true});
      await new Promise(requestAnimationFrame);if(active()!==unchanged) throw new Error('修饰键被网格抢占');
      stage='keyboard-focus-exit';
      key('Home',{ctrlKey:true});const outside=document.querySelector('[data-action="settings"]');outside.focus();
      await new Promise(requestAnimationFrame);if(document.activeElement!==outside) throw new Error('迟到导航抢回外部焦点');
      await waitFor(()=>button(0));button(0).focus();await move('End',999,{metaKey:true});
      stage='keyboard-viewer-return';const original=document.activeElement;const top=viewport.scrollTop;
      // 合成KeyboardEvent不会执行浏览器默认Enter点击，显式触发同一原生按钮。
      original.click();await waitFor(()=>document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img')));
      document.querySelector('[data-action="close-viewer"]').click();await waitFor(()=>!document.querySelector('.image-viewer'));
      if(document.activeElement!==original) { stage+='-focus-lost'; throw new Error('返回未保留图片焦点'); }
      if(viewport.scrollTop!==top) { stage+='-anchor-moved'; throw new Error('返回未保留滚动锚点'); }
      await move('Home',0,{ctrlKey:true});
      stage='keyboard-refresh-focus';
      // 同一轮事件切换分级并将焦点交回网格，检验替换数据时的焦点回退。
      const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
      await new Promise(requestAnimationFrame);
      await waitFor(()=>!rating.disabled && viewport.getAttribute('aria-busy')==='false' && button(0));
      button(0).focus();await move('End',999,{ctrlKey:true});
      rating.value='all';rating.dispatchEvent(new Event('change',{bubbles:true}));
      await new Promise(requestAnimationFrame);
      await waitFor(()=>!rating.disabled && viewport.getAttribute('aria-busy')==='false' && button(0) && active()===0);
      await waitFor(()=>[...viewport.querySelectorAll('img')].every(isDecoded));
      if (!oneTabStop() || !bounded()) throw new Error('刷新后焦点入口／挂载越界');
    }
    if (requestedMode.startsWith('favorites-import')) {
      stage=requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const read=(site='yandere',rating='all')=>invoke('get_local_favorites',{query:{site,rating,tag:null,before:null,limit:48}});
      const snapshot=async()=>JSON.stringify([await read(),await read('konachan'),await invoke('get_settings')]);
      const post=(site,postId,contentRating)=>({site,postId,contentRating,width:1920,height:1080,uploader:'导入测试投稿者',aggregateScore:10,tags:['import_fixture']});
      const json=JSON.stringify({format:'anime-wallpaper.local-favorites',version:1,items:[post('yandere',900002,'unknown'),post('yandere',900001,'safe'),post('konachan',900001,'safe')]});
      document.querySelector('[data-action="local-favorites"]').click();
      const panel=()=>document.querySelector('[aria-labelledby="favorites-title"]');
      await waitFor(()=>panel()?.querySelector('ol').getAttribute('aria-busy')==='false');
      const choose=async(content)=>{
        const input=panel().querySelector('[data-setting="favorite-import-file"]');
        const data=new DataTransfer();data.items.add(new File([content],'favorites.json',{type:'application/json'}));
        input.files=data.files;input.dispatchEvent(new Event('change',{bubbles:true}));
        await new Promise(requestAnimationFrame);await waitFor(()=>!input.disabled);
      };
      const review=()=>panel().querySelector('[data-status="favorite-import-review"]');
      if (requestedMode==='favorites-import') {
        if ((await read()).items.length || (await read('konachan')).items.length) throw new Error('需要空导入目录');
        await choose('{"format":"unsupported"}');
        if (!panel().querySelector('[role="alert"]') || review()) throw new Error('无效文件未拒绝');
        await choose(json);if (!review()?.textContent.includes('新增收藏：3')) throw new Error('导入数量不正确');
        if ((await read()).items.length) throw new Error('审阅阶段已写入');
        panel().querySelector('[data-action="cancel-favorite-import"]').click();await waitFor(()=>!review());
        if ((await read()).items.length) throw new Error('取消审阅修改数据');
        await choose(json);panel().querySelector('[data-action="confirm-favorite-import"]').click();
        await waitFor(()=>panel().querySelector('[data-status="favorite-import-result"]') && panel().querySelector('ol').getAttribute('aria-busy')==='false');
        if (!panel().querySelector('[data-status="favorite-import-result"]').textContent.includes('已新增收藏：3')) throw new Error('合并回执错误');
        const unchanged=await snapshot();await choose(json);if (!review()?.textContent.includes('新增收藏：0')) throw new Error('重复文件没有去重');
        panel().querySelector('[data-action="confirm-favorite-import"]').click();await waitFor(()=>!review() && panel().querySelector('ol').getAttribute('aria-busy')==='false');
        if (await snapshot()!==unchanged) throw new Error('重复合并修改元数据／顺序');
        await choose(json);await invoke('remove_local_favorite',{key:{site:'yandere',postId:900001}});
        panel().querySelector('[data-action="confirm-favorite-import"]').click();await waitFor(()=>panel().querySelector('[role="alert"]'));
        if (review() || (await read()).items.length!==1) throw new Error('过期审阅未拒绝');
        await choose(json);if (!review()?.textContent.includes('新增收藏：1')) throw new Error('重新审阅数量错误');
        panel().querySelector('[data-action="confirm-favorite-import"]').click();await waitFor(()=>!review() && panel().querySelector('ol').getAttribute('aria-busy')==='false');
      }
      if ((await read()).items.length!==2 || (await read('konachan')).items.length!==1 || (await read('yandere','safe')).items.length!==1) throw new Error('两站／unknown／重启隔离失败');
      panel().querySelector('[data-action="close-favorites"]').click();await waitFor(()=>!panel());
      const rating=document.querySelector('[data-setting="rating"]');rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
      await new Promise(requestAnimationFrame);await waitFor(()=>!rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false');
      document.querySelector('[data-action="local-favorites"]').click();await waitFor(()=>panel()?.querySelector('ol').getAttribute('aria-busy')==='false');
      if (panel().querySelectorAll('[data-favorite-id]').length!==1) throw new Error('全局分级未限制导入收藏');
      panel().querySelector('[data-action="close-favorites"]').click();await waitFor(()=>!panel());
      rating.value='all';rating.dispatchEvent(new Event('change',{bubbles:true}));await new Promise(requestAnimationFrame);
      await waitFor(()=>!rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false' && document.querySelectorAll('.post-card img').length===3 && [...document.querySelectorAll('.post-card img')].every(isDecoded));
    }
    if (requestedMode.startsWith('favorites-export')) {
      stage = requestedMode;
      const invoke=window.__TAURI_INTERNALS__.invoke;
      const read=(site='yandere')=>invoke('get_local_favorites',{query:{site,rating:'all',tag:null,before:null,limit:48}});
      if (requestedMode==='favorites-export') await invoke('seed_favorite_batch');
      if ((await read()).items.length!==30 || (await read('konachan')).items.length!==1) throw new Error('导出夹具未保存／恢复');
      const rating=document.querySelector('[data-setting="rating"]'); rating.value='safe';rating.dispatchEvent(new Event('change',{bubbles:true}));
      await new Promise(requestAnimationFrame);await waitFor(()=>!rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false');
      document.querySelector('[data-action="local-favorites"]').click();
      const panel=()=>document.querySelector('[aria-labelledby="favorites-title"]');
      await waitFor(()=>panel()?.querySelector('ol').getAttribute('aria-busy')==='false');
      if (document.querySelectorAll('[data-favorite-id]').length!==15) throw new Error('Safe管理范围不正确');
      const before=JSON.stringify([await read(),await read('konachan'),await invoke('get_settings')]);
      const button=panel().querySelector('[data-action="export-favorites"]');button.click();
      await waitFor(()=>!button.disabled && panel().querySelector('[data-setting="favorite-export-path"]')?.value);
      const first=panel().querySelector('[data-setting="favorite-export-path"]').value;
      const report=panel().querySelector('[data-status="favorite-export-result"]').textContent;
      if (!report.includes('31') || !first.endsWith('.json') || !first.includes('collection-exports')) throw new Error('导出回执范围／路径错误');
      button.click();
      await waitFor(()=>!button.disabled && panel().querySelector('[data-setting="favorite-export-path"]').value!==first);
      if (JSON.stringify([await read(),await read('konachan'),await invoke('get_settings')])!==before) throw new Error('导出修改了业务数据');
      panel().querySelector('[data-action="close-favorites"]').click();await waitFor(()=>!panel());
      const source=document.querySelector('.post-card img').src;
      document.querySelector('[data-action="settings"]').click();const clear=document.querySelector('[data-action="clear-previews"]');clear.click();
      await waitFor(()=>!clear.disabled && document.querySelector('.post-card img')?.src!==source && [...document.querySelectorAll('.post-card img')].every(isDecoded));
      document.querySelector('.settings-panel').close();
      if ((await read()).items.length!==30 || (await read('konachan')).items.length!==1) throw new Error('清缓存破坏导出源数据');
      rating.value='all';rating.dispatchEvent(new Event('change',{bubbles:true}));await new Promise(requestAnimationFrame);
      await waitFor(()=>!rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false' && document.querySelector('.grid-viewport').dataset.total==='3'
        && document.querySelectorAll('.post-card img').length===3 && [...document.querySelectorAll('.post-card img')].every(isDecoded));
    }
    if (requestedMode.startsWith('view-')) {
      stage = requestedMode;
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const read = (site = 'yandere', rating = 'all') => invoke('get_view_history', { query: { site, rating, before: null, limit: 48 } });
      const panel = () => document.querySelector('[aria-labelledby="view-history-title"]');
      const rows = () => [...document.querySelectorAll('[data-view-history-id]')];
      const action = (name) => panel().querySelector(`[data-action="${name}"]`);
      const ready = () => panel()?.querySelector('ol').getAttribute('aria-busy') === 'false';
      const open = async () => { document.querySelector('[data-action="view-history"]').click(); await waitFor(ready); };
      const close = async () => { action('close-view-history').click(); await waitFor(() => !panel()); };
      const clearCache = async () => {
        const before = JSON.stringify(await read());
        const source = document.querySelector('.post-card img').src;
        document.querySelector('[data-action="settings"]').click();
        const button = document.querySelector('[data-action="clear-previews"]'); button.click();
        await waitFor(() => !button.disabled && document.querySelector('.post-card img')?.src !== source && [...document.querySelectorAll('.post-card img')].every(isDecoded));
        document.querySelector('.settings-panel').close();
        if (JSON.stringify(await read()) !== before) throw new Error('清缓存改变了查看历史');
      };
      if (requestedMode === 'view-save') {
        if ((await read()).items.length) throw new Error('网格解码被误记录为查看');
        const firstId = Number(document.querySelector('.post-card').dataset.postId);
        document.querySelector('.post-card button.preview').click();
        await waitFor(() => document.querySelector('.image-viewer img') && isDecoded(document.querySelector('.image-viewer img')));
        await waitFor(() => document.querySelector('[data-action="toggle-favorite"]') && !document.querySelector('[data-action="toggle-favorite"]').disabled);
        const favorite = document.querySelector('[data-action="toggle-favorite"]'); favorite.click();
        await waitFor(() => !favorite.disabled && favorite.getAttribute('aria-pressed') === 'true');
        const viewer = document.querySelector('.image-viewer');
        viewer.querySelector('.image-next').click();
        await waitFor(() => viewer.querySelector('.viewer-bottom').textContent.includes('2 / 3') && isDecoded(viewer.querySelector('img')));
        const secondId = Number(viewer.querySelector('.viewer-bottom strong').textContent.match(/#(\d+)/)[1]);
        viewer.querySelector('.image-previous').click();
        await waitFor(() => viewer.querySelector('.viewer-bottom').textContent.includes('1 / 3') && isDecoded(viewer.querySelector('img')));
        // 数据线程按提交顺序处理；读取权威结果确认最后一次查看已提交。
        await new Promise(requestAnimationFrame);
        const records = await read();
        if (records.items.length !== 2 || records.items[0].post.postId !== firstId || records.items[1].post.postId !== secondId) throw new Error('查看历史去重／提升失败');
        viewer.querySelector('[data-action="zoom-in"]').click(); await new Promise(requestAnimationFrame);
        if (JSON.stringify(await read()) !== JSON.stringify(records)) throw new Error('缩放重复记录历史');
        viewer.querySelector('[data-action="close-viewer"]').click(); await waitFor(() => !document.querySelector('.image-viewer'));
        let rejected = false; try { await invoke('record_view', { token: 'invalid-token' }); } catch { rejected = true; }
        if (!rejected || JSON.stringify(await read()) !== JSON.stringify(records)) throw new Error('非法标识污染历史');
        await open(); if (rows().length !== 2) throw new Error('查看历史面板未显示记录'); await close(); await clearCache();
      } else if (requestedMode === 'view-restore') {
        if ((await read()).items.length !== 2) throw new Error('查看历史未跨进程恢复');
        await open(); if (rows().length !== 2) throw new Error('恢复后面板记录不一致');
        action('review-clear-view-history').click(); await new Promise(requestAnimationFrame);
        action('cancel-clear-view-history').click(); await new Promise(requestAnimationFrame);
        if ((await read()).items.length !== 2) throw new Error('取消清空改动了记录');
        const settings = JSON.stringify(await invoke('get_settings'));
        const favorites = JSON.stringify(await invoke('get_local_favorites', { query: { site:'yandere',rating:'all',tag:null,before:null,limit:24 } }));
        const queries = JSON.stringify(await invoke('get_search_history', { query:{before:null,limit:48} }));
        action('review-clear-view-history').click(); await new Promise(requestAnimationFrame);
        action('confirm-clear-view-history').click(); await waitFor(() => ready() && rows().length === 0);
        if ((await read()).items.length || JSON.stringify(await invoke('get_settings')) !== settings
          || JSON.stringify(await invoke('get_local_favorites', { query: { site:'yandere',rating:'all',tag:null,before:null,limit:24 } })) !== favorites
          || JSON.stringify(await invoke('get_search_history', { query:{before:null,limit:48} })) !== queries) throw new Error('清空查看历史未隔离业务记录');
        await close();
      } else {
        await invoke('seed_view_history'); await open();
        if (rows().length !== 20) throw new Error('历史第一页未限额');
        const first = rows().map((row) => row.dataset.viewHistoryId);
        action('next-view-history').click(); await new Promise(requestAnimationFrame);
        await waitFor(() => ready() && rows().length === 20 && rows()[0].dataset.viewHistoryId !== first[0]);
        const second = rows().map((row) => row.dataset.viewHistoryId);
        if (second.some((id) => first.includes(id))) throw new Error('查看历史分页重复');
        action('next-view-history').click(); await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length === 2);
        if (!action('next-view-history').disabled) throw new Error('历史末页可继续翻页');
        action('previous-view-history').click(); await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length === 20);
        if (JSON.stringify(rows().map((row) => row.dataset.viewHistoryId)) !== JSON.stringify(second)) throw new Error('返回前页顺序改变');
        await close();
        const rating = document.querySelector('[data-setting="rating"]'); rating.value='safe'; rating.dispatchEvent(new Event('change',{bubbles:true}));
        await new Promise(requestAnimationFrame); await waitFor(() => !rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
        await open(); if (rows().length !== 20 || (await read('yandere','safe')).items.length !== 21) throw new Error('Safe历史范围错误');
        if ((await read('yandere','safe')).items.some((entry) => entry.post.contentRating !== 'safe')) throw new Error('未知分级进入Safe');
        action('next-view-history').click(); await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length === 1);
        const site = panel().querySelector('[data-setting="view-history-site"]'); site.value='konachan'; site.dispatchEvent(new Event('change',{bubbles:true}));
        await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length === 1);
        if (!rows()[0].textContent.includes('konachan #42') || !action('previous-view-history').disabled) throw new Error('换站未重置分页');
        action('review-clear-view-history').click(); await new Promise(requestAnimationFrame); action('confirm-clear-view-history').click();
        await waitFor(() => ready() && rows().length === 0);
        if ((await read()).items.length || (await read('konachan')).items.length) throw new Error('全部清空漏掉另一站／隐藏项');
        await close(); rating.value='all'; rating.dispatchEvent(new Event('change',{bubbles:true}));
        await new Promise(requestAnimationFrame); await waitFor(() => !rating.disabled && document.querySelector('.grid-viewport').dataset.total === '3');
      }
    }
    if (requestedMode.startsWith('history-')) {
      stage = requestedMode;
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const input = document.querySelector('[data-setting="search"]');
      const viewport = document.querySelector('.grid-viewport');
      const history = () => invoke('get_search_history', { query: { before: null, limit: 48 } });
      const submit = async (value, count) => {
        input.value = value; input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === String(count));
      };
      const panel = () => document.querySelector('[aria-labelledby="history-title"]');
      const rows = () => [...document.querySelectorAll('[data-history-id]')];
      if (requestedMode === 'history-save') {
        await submit('tattoo', 2); await submit('tattoo -genshin_impact', 1); await submit('tattoo', 2);
        const records = await history();
        if (records.items.length !== 3 || records.items[0].spec.tags[0] !== 'tattoo' || records.items[0].spec.excludedTags.length !== 0) throw new Error('历史去重与最近排序失败');
        await submit('', 3);
      } else {
        if ((await history()).items.length !== 3) throw new Error('查询历史未跨进程恢复');
      }
      document.querySelector('[data-action="search-history"]').click();
      await waitFor(() => rows().length === 3);
      if (requestedMode === 'history-save') {
        const target = (await history()).items.find((item) => item.spec.excludedTags.includes('genshin_impact'));
        document.querySelector(`[data-history-id="${target.id}"] [data-action="apply-history"]`).click();
        await waitFor(() => !panel() && viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === '1');
        if (input.value !== 'tattoo -genshin_impact') throw new Error('历史查询未重新应用');
        await submit('', 3);
      } else {
        panel().querySelector('[data-action="review-clear-history"]').click();
        await new Promise(requestAnimationFrame);
        panel().querySelector('[data-action="cancel-clear-history"]').click();
        await new Promise(requestAnimationFrame);
        if ((await history()).items.length !== 3) throw new Error('取消清空修改了历史');
        const settings = JSON.stringify(await invoke('get_settings'));
        panel().querySelector('[data-action="review-clear-history"]').click();
        await new Promise(requestAnimationFrame);
        panel().querySelector('[data-action="confirm-clear-history"]').click();
        await waitFor(() => rows().length === 0 && !panel().querySelector('[data-action="refresh-history"]').disabled);
        if ((await history()).items.length || JSON.stringify(await invoke('get_settings')) !== settings) throw new Error('清空历史未隔离设置');
        panel().querySelector('[data-action="close-history"]').click();
      }
    }
    if (requestedMode === 'favorites-batch' || requestedMode === 'favorites-batch-restore') {
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const panel = () => document.querySelector('.favorites-panel');
      const rows = () => [...document.querySelectorAll('[data-favorite-id]')];
      const ready = () => panel()?.querySelector('.favorites-list').getAttribute('aria-busy') === 'false';
      const action = (name) => panel().querySelector(`[data-action="${name}"]`);
      const read = (site = 'yandere') => invoke('get_local_favorites', { query: { site, rating: 'all', tag: null, before: null, limit: 48 } });
      const open = async () => { document.querySelector('[data-action="local-favorites"]').click(); await waitFor(ready); };
      const close = async () => { action('close-favorites').click(); await waitFor(() => !panel()); };
      const selection = () => panel().querySelector('[data-status="favorite-selection"]').textContent;
      const filter = async (tag, count) => {
        const input = panel().querySelector('[data-setting="favorite-tag"]');
        input.value=tag; input.dispatchEvent(new Event('input',{bubbles:true}));
        input.form.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));
        await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length===count);
      };
      const confirm = async (remaining, removed) => {
        action('review-favorite-batch').click();
        await waitFor(() => action('confirm-favorite-batch'));
        action('confirm-favorite-batch').click();
        await new Promise(requestAnimationFrame);
        await waitFor(() => ready() && rows().length===remaining && panel().querySelector('[data-status="favorite-batch-result"]'));
        if (!panel().querySelector('[data-status="favorite-batch-result"]').textContent.endsWith(`：${removed}`) || !selection().endsWith('：0')) throw new Error('批量回执或选择重置错误');
      };
      if (requestedMode === 'favorites-batch') {
        stage = 'favorites-batch-seed';
        await invoke('seed_favorite_batch'); await open();
        if (rows().length !== 24 || action('favorites-next').disabled) throw new Error('第一页限额／下一页错误');
        const firstPage=rows().map((row)=>row.dataset.favoriteId).join();
        action('select-favorite-page').click();
        await waitFor(() => selection().endsWith('：24'));
        stage = 'favorites-batch-pagination';
        action('favorites-next').click(); await new Promise(requestAnimationFrame);
        await waitFor(() => ready() && rows().length===6);
        if (!selection().endsWith('：0') || !action('favorites-next').disabled || action('favorites-previous').disabled) throw new Error('翻页选择未清空或末页错误');
        action('favorites-previous').click(); await new Promise(requestAnimationFrame);
        await waitFor(() => ready() && rows().length===24);
        if (rows().map((row)=>row.dataset.favoriteId).join()!==firstPage) throw new Error('返回前页丢失顺序');
        action('favorites-next').click(); await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length===6);
        stage = 'favorites-batch-cancel';
        action('select-favorite-page').click(); await waitFor(() => selection().endsWith('：6'));
        action('review-favorite-batch').click(); await waitFor(() => action('confirm-favorite-batch'));
        const review=panel().querySelector('[data-status="favorite-batch-review"]').textContent;
        if (!review.includes('yandere') || !review.includes('6 张') || !review.includes('#1')) throw new Error('审阅对象不完整');
        action('cancel-favorite-batch').click(); await waitFor(() => !action('confirm-favorite-batch'));
        if ((await read()).items.length!==30) throw new Error('取消审阅仍删除数据');
        stage = 'favorites-batch-confirm-page';
        await confirm(24,6);
        if (rows().map((row)=>row.dataset.favoriteId).join()!==firstPage || (await read('konachan')).items.length!==1) throw new Error('批量取消影响其他页／站点');
        action('select-favorite-page').click(); await waitFor(() => selection().endsWith('：24'));
        await filter('first',4);
        if (!selection().endsWith('：0')) throw new Error('筛选未清空选择');
        rows()[0].querySelector('[data-action="select-favorite"]').click();
        rows()[1].querySelector('[data-action="select-favorite"]').click();
        await waitFor(() => selection().endsWith('：2'));
        await confirm(2,2);
        await filter('',22); await close();
        stage = 'favorites-batch-rating';
        const rating=document.querySelector('[data-setting="rating"]');
        rating.value='safe'; rating.dispatchEvent(new Event('change',{bubbles:true}));
        await new Promise(requestAnimationFrame); await waitFor(() => !rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false');
        await open();
        if (rows().length!==11) throw new Error('Safe未排除未知分级');
        action('select-favorite-page').click(); await waitFor(() => selection().endsWith('：11'));
        await confirm(0,11);
        const remaining=(await read()).items;
        if (remaining.length!==11 || remaining.some((item)=>item.contentRating!=='unknown') || (await read('konachan')).items.length!==1) throw new Error('批量取消影响分级隐藏／其他站点收藏');
        await close();
        rating.value='all'; rating.dispatchEvent(new Event('change',{bubbles:true}));
        await new Promise(requestAnimationFrame); await waitFor(() => !rating.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false');
      } else {
        stage = 'favorites-batch-reopen'; await open();
        if (rows().length!==11 || !action('review-favorite-batch').disabled || !selection().endsWith('：0')) throw new Error('重启恢复或选择状态错误');
        if ((await read()).items.some((item)=>item.contentRating!=='unknown') || (await read('konachan')).items.length!==1) throw new Error('批量取消后重启隔离错误');
        await close();
      }
      stage = 'favorites-batch-cache';
      const before=JSON.stringify(await read());
      document.querySelector('[data-action="settings"]').click();
      const clear=document.querySelector('[data-action="clear-previews"]');
      const token=document.querySelector('img').src;
      clear.click();
      await waitFor(() => !clear.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy')==='false' && document.querySelector('img')?.src!==token);
      document.querySelector('.settings-panel').close();
      if (JSON.stringify(await read())!==before) throw new Error('清缓存修改批量取消后的数据');
      await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length===3);
    }
    if (requestedMode === 'favorites-save' || requestedMode === 'favorites-restore') {
      stage = requestedMode;
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const cards = () => [...document.querySelectorAll('.post-card')];
      const favorite = () => document.querySelector('[data-action="toggle-favorite"]');
      const openViewer = async () => { stage = 'favorites-viewer'; cards()[0].querySelector('button.preview').click(); await waitFor(() => favorite() && !favorite().disabled); };
      const toggle = async (value) => { favorite().click(); await waitFor(() => !favorite().disabled && favorite().getAttribute('aria-pressed') === String(value)); };
      const closeViewer = async () => { document.querySelector('[data-action="close-viewer"]').click(); await waitFor(() => !favorite()); };
      const panel = () => document.querySelector('.favorites-panel');
      const rows = () => [...document.querySelectorAll('[data-favorite-id]')];
      const ready = () => panel()?.querySelector('.favorites-list').getAttribute('aria-busy') === 'false';
      const read = () => invoke('get_local_favorites', { query: { site: 'yandere', rating: 'all', tag: null, before: null, limit: 24 } });
      const openList = async () => { document.querySelector('[data-action="local-favorites"]').click(); await waitFor(ready); };
      const filter = async (tag, count) => {
        const field = panel().querySelector('[data-setting="favorite-tag"]');
        field.value = tag; field.dispatchEvent(new Event('input', { bubbles: true }));
        field.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => ready() && rows().length === count);
      };
      if (requestedMode === 'favorites-save') {
        await openViewer();
        if (favorite().getAttribute('aria-pressed') !== 'false') throw new Error('新库已有收藏');
        await toggle(true); await toggle(false); await toggle(true);
        stage = 'favorites-next-image';
        document.querySelector('.image-viewer').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }));
        await waitFor(() => !favorite().disabled && document.querySelector('.viewer-bottom').textContent.includes('2 / 3'));
        if (favorite().getAttribute('aria-pressed') !== 'false') throw new Error('切图串收藏状态');
        await toggle(true); await closeViewer(); await openList();
        stage = 'favorites-filter';
        if (rows().length !== 2) throw new Error('收藏未保存');
        await filter('tattoo', 1);
        if (rows()[0].dataset.favoriteId !== '1270237') throw new Error('标签过滤错误');
        await filter('a b', 0);
        await waitFor(() => panel().querySelector('[role="alert"]'));
        if ((await read()).items.length !== 2) throw new Error('非法过滤修改收藏');
        await filter('', 2);
        stage = 'favorites-sites';
        const site = panel().querySelector('[data-setting="favorite-site"]');
        site.value='konachan'; site.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length === 0);
        site.value='yandere'; site.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise(requestAnimationFrame); await waitFor(() => ready() && rows().length === 2);
        rows()[0].querySelector('[data-action="remove-favorite"]').click();
        stage = 'favorites-remove';
        await waitFor(() => ready() && rows().length === 1);
        if (rows()[0].dataset.favoriteId !== '1270237') throw new Error('移除错误收藏');
        panel().querySelector('[data-action="close-favorites"]').click();
        await waitFor(() => !panel());
        const before = JSON.stringify(await read());
        stage = 'favorites-cache-clear';
        document.querySelector('[data-action="settings"]').click();
        const clear = document.querySelector('[data-action="clear-previews"]');
        const token = document.querySelector('img').src;
        clear.click();
        await waitFor(() => !clear.disabled && document.querySelector('img')?.src !== token && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
        document.querySelector('.settings-panel').close();
        if (JSON.stringify(await read()) !== before) throw new Error('清缓存修改本地收藏');
        let rejected = false;
        try { await invoke('add_local_favorite', { token: 'unknown-image' }); }
        catch (cause) { rejected = cause.code === 'resource_denied'; }
        if (!rejected) throw new Error('任意图片标识未拒绝');
      } else {
        await openList();
        if (rows().length !== 1 || rows()[0].dataset.favoriteId !== '1270237'
          || !rows()[0].textContent.includes('tattoo') || !rows()[0].textContent.includes('4000 × 2250')) throw new Error('独立进程未恢复收藏元数据');
        panel().querySelector('[data-action="close-favorites"]').click(); await waitFor(() => !panel());
        await openViewer();
        if (favorite().getAttribute('aria-pressed') !== 'true') throw new Error('详情未恢复收藏状态');
        const viewer = document.querySelector('.image-viewer');
        stage = 'favorites-late-status';
        // Rust测试构建延迟第二张的状态回执500ms，生产构建没有该延迟。
        viewer.dispatchEvent(new KeyboardEvent('keydown', { key:'ArrowRight', bubbles:true,cancelable:true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => document.querySelector('.viewer-bottom').textContent.includes('2 / 3'));
        if (!favorite().disabled) throw new Error('读取未完成时可写收藏');
        viewer.dispatchEvent(new KeyboardEvent('keydown', { key:'ArrowLeft', bubbles:true,cancelable:true }));
        await waitFor(() => !favorite().disabled && document.querySelector('.viewer-bottom').textContent.includes('1 / 3'));
        await new Promise((resolve) => setTimeout(resolve, 700));
        if (favorite().getAttribute('aria-pressed') !== 'true') throw new Error('迟到回执污染当前图片');
        viewer.dispatchEvent(new KeyboardEvent('keydown', { key:'ArrowRight', bubbles:true,cancelable:true }));
        await waitFor(() => !favorite().disabled && document.querySelector('.viewer-bottom').textContent.includes('2 / 3'));
        if (favorite().getAttribute('aria-pressed') !== 'false') throw new Error('取消未恢复');
        viewer.dispatchEvent(new KeyboardEvent('keydown', { key:'ArrowLeft', bubbles:true,cancelable:true }));
        await waitFor(() => !favorite().disabled && document.querySelector('.viewer-bottom').textContent.includes('1 / 3'));
        await toggle(false); await closeViewer(); await openList();
        if (rows().length) throw new Error('详情取消未反映管理列表');
        panel().querySelector('[data-action="close-favorites"]').click(); await waitFor(() => !panel());
      }
      await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length === 3);
    }
    if (requestedMode.startsWith('home-')) {
      stage = requestedMode;
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const viewport = document.querySelector('.grid-viewport');
      const panel = document.querySelector('.saved-panel');
      const input = document.querySelector('[data-setting="search"]');
      const ready = () => !panel.querySelector('[data-action="reload-saved"]').disabled;
      const homeButton = () => panel.querySelector('[data-action="home-saved"]');
      const submit = async (value, count) => {
        input.value = value; input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === String(count));
      };
      await waitFor(ready);
      if (requestedMode === 'home-create') {
        await submit('tattoo -genshin_impact', 1);
        document.querySelector('[data-action="saved-searches"]').click();
        const name = panel.querySelector('[data-setting="saved-name"]');
        name.value = '启动首页'; name.dispatchEvent(new Event('input', { bubbles: true }));
        panel.querySelector('[data-action="create-saved"]').click();
        await waitFor(() => ready() && homeButton());
        homeButton().click();
        await waitFor(() => ready() && homeButton().getAttribute('aria-pressed') === 'true');
        panel.close();
        const rating = document.querySelector('[data-setting="rating"]');
        rating.value = 'safe'; rating.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => !rating.disabled && viewport.getAttribute('aria-busy') === 'false');
        await submit('', 3);
        const settings = await invoke('get_settings');
        if (settings.homeSearch.tags.join() !== 'tattoo' || settings.homeSearch.rating !== 'safe'
          || settings.lastSearch.tags.length || settings.lastSearch.excludedTags.length) throw new Error('首页未独立于最近查询');
      } else if (requestedMode === 'home-restore') {
        const settings = await invoke('get_settings');
        const saved = await invoke('get_saved_searches');
        if (input.value !== 'tattoo -genshin_impact' || settings.homeSearch.rating !== 'safe'
          || saved[0].spec.rating !== 'all' || !saved[0].isHome || !document.querySelector('[data-connection="offline"]')
          || !document.querySelector('footer').textContent.includes('第 1 页')) throw new Error('首页恢复或分级优先错误');
        document.querySelector('[data-action="saved-searches"]').click();
        homeButton().click();
        await waitFor(() => ready() && homeButton().getAttribute('aria-pressed') === 'false');
        if ((await invoke('get_settings')).homeSearch !== null || input.value !== 'tattoo -genshin_impact') throw new Error('取消首页改变当前查询');
        homeButton().click();
        await waitFor(() => ready() && homeButton().getAttribute('aria-pressed') === 'true');
        panel.querySelector('[data-action="delete-saved"]').click();
        await waitFor(() => ready() && !homeButton());
        if ((await invoke('get_settings')).homeSearch !== null) throw new Error('删除未取消首页');
        panel.close(); await submit('', 3);
      } else {
        if (input.value !== '' || (await invoke('get_settings')).homeSearch !== null
          || (await invoke('get_saved_searches')).length) throw new Error('删除后的独立启动未回退最近查询');
      }
      stage = 'home-cache-clear';
      const before = await invoke('get_settings');
      const definitions = await invoke('get_saved_searches');
      document.querySelector('[data-action="settings"]').click();
      const clear = document.querySelector('[data-action="clear-previews"]');
      const token = document.querySelector('img').src;
      clear.click();
      await waitFor(() => !clear.disabled && viewport.getAttribute('aria-busy') === 'false' && document.querySelector('img')?.src !== token);
      document.querySelector('.settings-panel').close();
      if (JSON.stringify(before) !== JSON.stringify(await invoke('get_settings'))
        || JSON.stringify(definitions) !== JSON.stringify(await invoke('get_saved_searches'))) throw new Error('清缓存改变首页或保存搜索');
      await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length === 3);
    }
    if (requestedMode === 'saved-create' || requestedMode === 'saved-restore') {
      const viewport = document.querySelector('.grid-viewport');
      const panel = document.querySelector('.saved-panel');
      const input = document.querySelector('[data-setting="search"]');
      const invoke = window.__TAURI_INTERNALS__.invoke;
      const read = () => invoke('get_saved_searches');
      const rows = () => [...panel.querySelectorAll('[data-saved-id]')];
      const ready = () => !panel.querySelector('[data-action="reload-saved"]').disabled;
      const submit = async (value, count) => {
        input.value = value; input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === String(count));
      };
      const open = () => document.querySelector('[data-action="saved-searches"]').click();
      const close = () => panel.querySelector('[data-action="close-saved"]').click();
      const create = async (name, count) => {
        const field = panel.querySelector('[data-setting="saved-name"]');
        field.value = name; field.dispatchEvent(new Event('input', { bubbles: true }));
        panel.querySelector('[data-action="create-saved"]').click();
        await waitFor(() => ready() && rows().length === count);
      };
      await waitFor(ready);
      if (requestedMode === 'saved-create') {
        stage = 'saved-create';
        if ((await read()).length) throw new Error('保存搜索测试需要新库');
        await submit('tattoo -genshin_impact', 1);
        open(); await create('纹身', 1); close();
        await submit('', 3);
        open(); await create('最新', 2);
        stage = 'saved-rename';
        const field = rows()[0].querySelector('input');
        field.value = '排除原神'; field.dispatchEvent(new Event('input', { bubbles: true }));
        rows()[0].querySelector('[data-action="rename-saved"]').click();
        await new Promise(requestAnimationFrame);
        await waitFor(() => ready() && rows()[0].querySelector('input').value === '排除原神');
        const first = (await read())[0];
        if (first.name !== '排除原神' || first.spec.tags.join() !== 'tattoo' || first.spec.excludedTags.join() !== 'genshin_impact') throw new Error('重命名改变了查询');
        stage = 'saved-duplicate';
        await create('临时', 3);
        const duplicate = rows()[2].querySelector('input');
        duplicate.value = '最新'; duplicate.dispatchEvent(new Event('input', { bubbles: true }));
        rows()[2].querySelector('[data-action="rename-saved"]').click();
        await waitFor(() => ready() && panel.querySelector('[role="alert"]'));
        if ((await read())[2].name !== '临时') throw new Error('同名失败改变了记录');
        rows()[2].querySelector('[data-action="delete-saved"]').click();
        await waitFor(() => ready() && rows().length === 2 && !panel.querySelector('[role="alert"]'));
        stage = 'saved-order';
        rows()[0].querySelector('[data-action="move-saved-down"]').click();
        await waitFor(() => ready() && rows()[0].querySelector('input').value === '最新');
        if (!rows()[0].querySelector('[data-action="move-saved-up"]').disabled
          || !rows()[1].querySelector('[data-action="move-saved-down"]').disabled) throw new Error('排序边界错误');
        close(); await submit('tattoo', 2); open();
        stage = 'saved-replace';
        rows()[0].querySelector('[data-action="replace-saved"]').click();
        await new Promise(requestAnimationFrame);
        await waitFor(ready);
        // IPC排队于UI写入之后，以权威记录核对结果。
        const updated = await read();
        if (updated[0].name !== '最新' || updated[0].spec.tags.join() !== 'tattoo'
          || updated[0].spec.excludedTags.length) throw new Error('更新查询不符');
        close();
        const selector = document.querySelector('[data-setting="rating"]');
        selector.value = 'safe'; selector.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => !selector.disabled && viewport.getAttribute('aria-busy') === 'false');
      } else {
        stage = 'saved-restore';
        const restored = await read();
        if (restored.map((item) => item.name).join() !== '最新,排除原神'
          || restored[0].spec.tags.join() !== 'tattoo' || restored[1].spec.excludedTags.join() !== 'genshin_impact') throw new Error('独立重启未恢复记录与顺序');
      }
      stage = 'saved-apply';
      const saved = await read();
      if (saved.map((item) => item.name).join() !== '最新,排除原神') throw new Error('保存搜索顺序错误');
      const links = [...document.querySelectorAll('.saved-shortcuts button')];
      if (links.map((button) => button.textContent).join() !== '最新,排除原神') throw new Error('固定入口顺序不符');
      links[0].click();
      await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === '2');
      links[1].click();
      await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === '1');
      const settings = await invoke('get_settings');
      if (settings.rating !== 'safe' || document.querySelector('[data-setting="rating"]').value !== 'safe'
        || input.value !== 'tattoo -genshin_impact' || !document.querySelector('footer').textContent.includes('第 1 页')) throw new Error('保存查询覆盖当前分级／未回第一页');
      if (saved[1].spec.rating !== 'all') throw new Error('应用篡改了保存分级');
      await submit('', 3);
      stage = 'saved-cache-clear';
      document.querySelector('[data-action="settings"]').click();
      const clear = document.querySelector('[data-action="clear-previews"]');
      const token = document.querySelector('img').src;
      clear.click();
      await waitFor(() => !clear.disabled && viewport.getAttribute('aria-busy') === 'false' && document.querySelector('img')?.src !== token);
      document.querySelector('.settings-panel').close();
      if (JSON.stringify(await read()) !== JSON.stringify(saved)) throw new Error('清缓存删除／改变保存搜索');
      await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length === 3);
    }
    if (requestedMode === 'query-save' || requestedMode === 'query-restore') {
      stage = requestedMode;
      const input = document.querySelector('[data-setting="search"]');
      const viewport = document.querySelector('.grid-viewport');
      if (requestedMode === 'query-save') {
        input.value = 'tattoo -genshin_impact';
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && viewport.dataset.total === '1');
        // 未提交草稿以及无效输入均不能覆盖最近成功查询。
        input.value = 'rating:explicit';
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await waitFor(() => document.querySelector('[role="alert"]'));
        const selector = document.querySelector('[data-setting="rating"]');
        selector.value = 'safe'; selector.dispatchEvent(new Event('change', { bubbles: true }));
        await waitFor(() => !selector.disabled && viewport.getAttribute('aria-busy') === 'false');
      } else {
        if (input.value !== 'tattoo -genshin_impact') throw new Error('未恢复标签查询');
        if (!document.querySelector('footer').textContent.includes('第 1 页')) throw new Error('恢复未回到第一页');
        if (!document.querySelector('[data-connection="offline"]')) throw new Error('恢复自动打开实时网络');
      }
      const settings = await window.__TAURI_INTERNALS__.invoke('get_settings');
      if (settings.rating !== 'safe' || settings.lastSearch?.rating !== 'safe'
        || settings.lastSearch?.page !== 1 || settings.lastSearch.tags.join() !== 'tattoo'
        || settings.lastSearch.excludedTags.join() !== 'genshin_impact') throw new Error('结构化查询保存／分级隔离错误');
      if (!document.querySelector('[data-post-id="1270237"]')) throw new Error('查询恢复结果不符');
      await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length === 1);
      // 保存场景有意保留非法草稿提示；清除提示供通用结束检查使用。
      if (requestedMode === 'query-save') {
        input.value = 'tattoo -genshin_impact'; input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && !document.querySelector('[role="alert"]'));
        await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length === 1);
      }
    }
    if (requestedMode === 'pagination') {
      // ANIMEWALLPAPER_MAIN_PAGE_FOCUS_V1：主列表失败／重复页／实际图片分别定位。
      // 显式测试构建由 Rust 重放分页夹具与首次失败；不请求源站／CDN。
      const viewport = document.querySelector('.grid-viewport');
      const previous = document.querySelector('[data-action="previous-page"]');
      const next = document.querySelector('[data-action="next-page"]');
      const ready = () => viewport.getAttribute('aria-busy') === 'false';
      const duplicates = () => document.querySelector('[data-status="duplicates"]');
      const selector = document.querySelector('[data-setting="mode"]');
      document.querySelector('[data-action="settings"]').click();
      stage = 'pagination-first';
      selector.value = 'live'; selector.dispatchEvent(new Event('change', { bubbles: true }));
      document.querySelector('.settings-panel').close();
      await waitFor(() => ready() && viewport.dataset.total === '2' && duplicates());
      if (next.disabled || !previous.disabled) throw new Error('第一页导航错误');
      stage = 'pagination-failure';
      next.focus(); next.click();
      await waitFor(() => ready() && document.querySelector('[role="alert"]'));
      if (!next.disabled || !document.querySelector('footer').textContent.includes('第 2 页')) throw new Error('失败后可跳过未完成页');
      await waitFor(() => document.activeElement === document.querySelector('[data-status="list-error"]'));
      stage = 'pagination-retry';
      document.querySelector('[data-action="refresh-list"]').focus();document.querySelector('[data-action="refresh-list"]').click();
      await waitFor(() => ready() && duplicates() && viewport.dataset.total === '0');
      if (document.querySelector('[role="alert"]') || next.disabled || !duplicates().textContent.includes('本页图片均已出现')) throw new Error('重复页无法继续或误报空结果');
      await waitFor(() => document.activeElement === duplicates());
      stage = 'pagination-next';
      next.focus();next.click();
      await waitFor(() => ready() && viewport.dataset.total === '1');
      if (!next.disabled || previous.disabled) throw new Error('末页导航错误');
      await waitFor(() => document.activeElement === document.querySelector('[data-grid-index="0"]'));
      stage = 'pagination-back';
      previous.focus();previous.click();
      await waitFor(() => ready() && viewport.dataset.total === '0' && !next.disabled);
      await waitFor(() => document.activeElement === duplicates());
      previous.focus();previous.click();
      await waitFor(() => ready() && viewport.dataset.total === '2' && previous.disabled);
      await waitFor(() => document.activeElement === document.querySelector('[data-grid-index="0"]'));
      stage = 'pagination-reset';
      document.querySelector('[data-action="settings"]').click();
      selector.value = 'offline'; selector.dispatchEvent(new Event('change', { bubbles: true }));
      document.querySelector('.settings-panel').close();
      await waitFor(() => ready() && viewport.dataset.total === '3' && !duplicates());
      await waitFor(() => [...document.querySelectorAll('.post-card img')].filter(isDecoded).length === 3);
    }
    if (requestedMode.startsWith('display-')) {
      stage = requestedMode;
      const viewport = document.querySelector('.grid-viewport');
      const preferences = () => window.__TAURI_INTERNALS__.invoke('get_settings');
      const select = async (name, value) => {
        const control = document.querySelector(`[data-setting="${name}"]`);
        await waitFor(() => !control.disabled);
        control.value = value;
        control.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => !control.disabled);
      };
      document.querySelector('[data-action="settings"]').click();
      if (requestedMode === 'display-save') {
        const before = await preferences();
        if (!before.display.showInfo || before.display.theme !== 'system' || before.display.density !== 'standard') throw new Error('新库显示默认值错误');
        await select('density', 'compact');
        await waitFor(() => viewport.dataset.stride === '220');
        document.querySelector('.settings-panel').close();
        viewport.scrollTop = 20 * 220 + 55;
        await waitFor(() => Number(viewport.dataset.start) > 0);
        const anchor = Math.floor(viewport.scrollTop / 220) * Number(viewport.dataset.columns) + 1;
        document.querySelector('[data-action="settings"]').click();
        await select('density', 'spacious');
        await waitFor(() => viewport.dataset.stride === '340' && document.querySelector(`[data-post-id="${anchor}"]`));
        const rowStart = Math.floor(viewport.scrollTop / 340) * Number(viewport.dataset.columns) + 1;
        if (anchor < rowStart || anchor >= rowStart + Number(viewport.dataset.columns) || Math.abs(viewport.scrollTop % 340 - 85) > 2) throw new Error('密度切换丢失锚点或行内比例');
        await select('theme', 'light');
        if (getComputedStyle(document.documentElement).colorScheme !== 'light') throw new Error('浅色未生效');
        await select('theme', 'system');
        if (getComputedStyle(document.documentElement).colorScheme !== (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')) throw new Error('系统主题未生效');
        await select('theme', 'dark');
        const toggle = document.querySelector('[data-setting="show-info"]');
        toggle.click();
        await waitFor(() => !document.querySelector('.post-card .info') && !toggle.disabled);
        const after = await preferences();
        if (after.rating !== before.rating) throw new Error('显示设置改变分级');
      }
      const saved = await preferences();
      if (saved.display.showInfo || saved.display.theme !== 'dark' || saved.display.density !== 'spacious'
        || viewport.dataset.stride !== '340' || document.querySelector('.post-card .info')
        || getComputedStyle(document.documentElement).colorScheme !== 'dark') throw new Error('显示设置未保存或未恢复');
      document.querySelector('.settings-panel').close();
      viewport.scrollTop = 0;
      await waitFor(() => document.querySelector('[data-post-id="1"]') && [...document.querySelectorAll('.post-card img')].every(isDecoded));
    }
    if (requestedMode === 'cache-clear') {
      stage = 'cache-clear';
      await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage });
      const before = await window.__TAURI_INTERNALS__.invoke('get_settings');
      const oldResource = decodeURIComponent(new URL(firstPreview).pathname.slice(1));
      document.querySelector('[data-action="settings"]').click();
      const button = document.querySelector('[data-action="clear-previews"]');
      if (button.disabled) throw new Error('清理入口不可用');
      button.click();
      await window.__TAURI_INTERNALS__.invoke('smoke_stage', { stage: 'cache-clear-clicked' });
      await waitFor(() => !button.disabled && document.querySelector('img')?.src !== firstPreview && document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
      const after = await window.__TAURI_INTERNALS__.invoke('get_settings');
      if (after.rating !== before.rating) throw new Error('清理改变了分级设置');
      if (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: oldResource })) throw new Error('清理后旧租约仍有效');
    }
    if (requestedMode === 'query') {
      stage = 'query-input';
      const base = { site: 'yandere', rating: 'safe', page: 1, limit: 24 };
      const before = document.querySelector('img').src;
      for (const [condition, code] of [
        [{ tags: ['rating:explicit'] }, 'invalid_input'],
        [{ width: { min: 200, max: 100 } }, 'invalid_input'],
        [{ tags: ['landscape', 'scenic', 'tattoo'] }, 'query_unverified'],
        [{ aspectRatio: { min: 1, max: 2 } }, 'query_unverified'],
      ]) {
        let rejected = false;
        try {
          await window.__TAURI_INTERNALS__.invoke('list_posts', {
            spec: { ...base, ...condition }, mode: 'live', generation: Date.now() * 1000 + 1000000,
          });
        } catch (error) { rejected = error?.code === code; }
        if (!rejected) throw new Error('查询校验错误');
      }
      if (document.querySelector('img').src !== before) throw new Error('无效查询改变了列表');
    }
    if (settingsTest) {
      stage = requestedMode;
      const selector = document.querySelector('[data-setting="rating"]');
      if (requestedMode === 'settings-save') {
        if (selector.value !== 'all') throw new Error('新库默认分级错误');
        selector.value = 'safe';
        selector.dispatchEvent(new Event('change', { bubbles: true }));
        await waitFor(() => !selector.disabled && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
      }
      const settings = await window.__TAURI_INTERNALS__.invoke('get_settings');
      if (settings.rating !== 'safe' || selector.value !== 'safe') throw new Error('分级未保存或未恢复');
      await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
    }
    if (mode === 'live') {
      stage = 'live-list';
      document.querySelector('[data-action="settings"]').click();
      const selector = (name) => document.querySelector(`[data-setting="${name}"]`);
      if (requestedMode === 'webpage' || requestedMode === 'search-webpage') {
        selector('connection').value = 'webpage';
        selector('connection').dispatchEvent(new Event('change', { bubbles: true }));
      }
      selector('rating').value = 'safe';
      selector('rating').dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => !selector('rating').disabled && document.querySelectorAll('.post-card').length === 3 && document.querySelector('.grid-viewport').getAttribute('aria-busy') === 'false');
      selector('mode').value = 'live';
      selector('mode').dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => document.querySelectorAll('.post-card').length > 3);
      stage = 'live-images';
      await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].slice(0, 3).every(isDecoded));
      document.querySelector('.settings-panel').close();
    }
    if (requestedMode.startsWith('search-')) {
      const viewport = document.querySelector('.grid-viewport');
      const input = document.querySelector('[data-setting="search"]');
      const submit = async (value, condition) => {
        input.value = value;
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await new Promise(requestAnimationFrame);
        await waitFor(() => viewport.getAttribute('aria-busy') === 'false' && condition());
      };
      stage = 'search-invalid';
      const token = document.querySelector('.post-card img').src;
      await submit('rating:explicit', () => document.querySelector('[role="alert"]'));
      if (document.querySelector('.post-card img').src !== token) throw new Error('无效输入替换了原列表');
      stage = 'search-filter';
      if (mode === 'offline') {
        await submit('tattoo -genshin_impact', () => viewport.dataset.total === '1' && document.querySelector('[data-post-id="1270237"]'));
        const card = document.querySelector('.post-card .preview');
        card.click();
        await waitFor(() => document.querySelector('.image-viewer[open]'));
        document.querySelector('.image-viewer [aria-label="检索标签：tattoo"]').click();
        await waitFor(() => !document.querySelector('.image-viewer') && viewport.dataset.total === '2' && viewport.getAttribute('aria-busy') === 'false');
      } else {
        await submit('landscape genshin_impact', () => Number(viewport.dataset.total) > 0 && document.querySelector('.post-card'));
        document.querySelector('.post-card .preview').click();
        await waitFor(() => document.querySelector('.image-viewer[open]'));
        if (!document.querySelector('.image-viewer [aria-label="检索标签：landscape"]') || !document.querySelector('.image-viewer [aria-label="检索标签：genshin_impact"]')) throw new Error('组合标签元数据不符');
        document.querySelector('[data-action="close-viewer"]').click();
        await submit('landscape -genshin_impact', () => Number(viewport.dataset.total) > 0 && document.querySelector('.post-card'));
        document.querySelector('.post-card .preview').click();
        await waitFor(() => document.querySelector('.image-viewer[open]'));
        if (document.querySelector('.image-viewer [aria-label="检索标签：genshin_impact"]')) throw new Error('排除标签仍出现');
        document.querySelector('[data-action="close-viewer"]').click();
      }
      stage = 'search-empty';
      await submit('animewallpaper_contract_nonexistent_20261011', () => viewport.dataset.total === '0' && !document.querySelector('.post-card'));
      if (document.querySelector('[role="alert"]')) throw new Error('有效空结果显示错误');
      stage = 'search-reset';
      await submit('', () => viewport.dataset.total === (mode === 'offline' ? '3' : '24'));
      await waitFor(() => document.querySelectorAll('.post-card img').length >= 3 && [...document.querySelectorAll('.post-card img')].slice(0, 3).every(isDecoded));
    }
    if (requestedMode === 'viewer') {
      const viewport = document.querySelector('.grid-viewport');
      const originalScroll = viewport.scrollTop;
      const card = document.querySelector('.post-card .preview');
      card.focus(); card.click();
      await waitFor(() => document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img'))
        && !document.querySelector('[data-action="zoom-in"]').disabled);
      const viewer = document.querySelector('.image-viewer');
      const surface = viewer.querySelector('.viewer-surface');
      const image = viewer.querySelector('img');
      const source = image.src;
      const resource = decodeURIComponent(new URL(source).pathname.slice(1));
      const key = (value, shiftKey = false) => viewer.dispatchEvent(new KeyboardEvent('keydown', { key: value, shiftKey, bubbles: true, cancelable: true }));
      const fit = async () => {
        viewer.querySelector('[data-action="fit-image"]').click();
        await waitFor(() => surface.dataset.zoom === '1' && surface.dataset.panX === '0' && surface.dataset.panY === '0');
      };
      stage = 'viewer-zoom';
      if (surface.dataset.zoom !== '1' || !viewer.querySelector('[data-action="zoom-out"]').disabled) throw new Error('初始适应窗口错误');
      for (let i = 0; i < 10; i++) {
        viewer.querySelector('[data-action="zoom-in"]').click();
        await new Promise(requestAnimationFrame);
      }
      if (surface.dataset.zoom !== '4' || !viewer.querySelector('[data-action="zoom-in"]').disabled) throw new Error('缩放限额错误');
      stage = 'viewer-wheel';
      const bounds = surface.getBoundingClientRect();
      const wheel = new WheelEvent('wheel', { deltaY: 100, deltaMode: 0, clientX: bounds.left + bounds.width / 2,
        clientY: bounds.top + bounds.height / 2, bubbles: true, cancelable: true });
      surface.dispatchEvent(wheel);
      await waitFor(() => Number(surface.dataset.zoom) < 4 && Number(surface.dataset.zoom) > 1);
      if (!wheel.defaultPrevented) throw new Error('滚轮未阻止页面滚动');
      key('ArrowRight', true);
      await waitFor(() => Number(surface.dataset.panX) < 0);
      if (!viewer.querySelector('.viewer-bottom').textContent.includes('1 / 3')) throw new Error('平移误触切图');
      await fit();
      key('+'); await waitFor(() => surface.dataset.zoom === '1.25');
      key('-'); await waitFor(() => surface.dataset.zoom === '1');
      key('+'); await waitFor(() => surface.dataset.zoom === '1.25');
      key('0'); await waitFor(() => surface.dataset.zoom === '1' && surface.dataset.panX === '0');
      stage = 'viewer-pointer';
      for (let i = 0; i < 10; i++) { key('+'); await new Promise(requestAnimationFrame); }
      // 合成指针没有浏览器原生活动ID；仅替身捕获API，真实监听器／几何／DOM仍运行。
      let captured = null;
      surface.setPointerCapture = (id) => { captured = id; };
      surface.hasPointerCapture = (id) => captured === id;
      surface.releasePointerCapture = () => { captured = null; };
      try {
        surface.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 9, isPrimary: true, button: 0, clientX: 100, clientY: 100 }));
        surface.dispatchEvent(new PointerEvent('pointermove', { pointerId: 9, isPrimary: true, clientX: 200, clientY: 160 }));
        await waitFor(() => Number(surface.dataset.panX) > 0 && surface.classList.contains('dragging'));
        if (captured !== 9) throw new Error('拖动未捕获指针');
        surface.dispatchEvent(new PointerEvent('pointercancel', { pointerId: 9 }));
        await waitFor(() => !surface.classList.contains('dragging'));
        if (captured !== null) throw new Error('取消后未释放捕获');
        const before = surface.dataset.panX;
        surface.dispatchEvent(new PointerEvent('pointermove', { pointerId: 9, clientX: 10000, clientY: 10000 }));
        await new Promise(requestAnimationFrame);
        if (surface.dataset.panX !== before) throw new Error('结束拖动后迟到事件改变视图');
      } finally {
        delete surface.setPointerCapture; delete surface.hasPointerCapture; delete surface.releasePointerCapture;
      }
      if (viewer.querySelector('img') !== image || image.src !== source) throw new Error('缩放／平移重新申请了预览');
      if (!await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource })) throw new Error('变换丢失租约');
      stage = 'viewer-resize';
      viewer.querySelector('.viewer-stage').style.width = '390px';
      await waitFor(() => surface.clientWidth === 390);
      await new Promise(requestAnimationFrame);
      const width = surface.clientWidth, height = surface.clientHeight;
      const ratio = Math.min(width / image.naturalWidth, height / image.naturalHeight);
      if (Math.abs(Number(surface.dataset.panX)) > Math.max(0, (image.naturalWidth * ratio * 4 - width) / 2) + 1
        || Math.abs(Number(surface.dataset.panY)) > Math.max(0, (image.naturalHeight * ratio * 4 - height) / 2) + 1) throw new Error('缩放后窗口变化越界');
      viewer.querySelector('.viewer-stage').style.width = '';
      stage = 'viewer-switch';
      key('ArrowRight');
      await waitFor(() => viewer.querySelector('img')?.src !== source && isDecoded(viewer.querySelector('img'))
        && surface.dataset.zoom === '1' && surface.dataset.panX === '0' && surface.dataset.panY === '0');
      if (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource })) throw new Error('切图后旧租约未释放');
      const nextResource = decodeURIComponent(new URL(viewer.querySelector('img').src).pathname.slice(1));
      stage = 'viewer-close';
      viewer.querySelector('[data-action="close-viewer"]').click();
      await waitFor(() => !document.querySelector('.image-viewer'));
      if (viewport.scrollTop !== originalScroll || document.activeElement !== card) throw new Error('查看返回丢失锚点／焦点');
      if (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: nextResource })) throw new Error('关闭后资源未释放');
      const detachedWheel = new WheelEvent('wheel', { deltaY: -100, cancelable: true });
      surface.dispatchEvent(detachedWheel);
      if (detachedWheel.defaultPrevented) throw new Error('关闭后滚轮监听器未清理');
      card.click();
      await waitFor(() => document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img')));
      if (document.querySelector('.viewer-surface').dataset.zoom !== '1') throw new Error('重新查看保留旧变换');
      document.querySelector('[data-action="close-viewer"]').click();
      await waitFor(() => !document.querySelector('.image-viewer'));
    }
    if (requestedMode === 'ui') {
      stage = 'ui-viewer';
      const viewport = document.querySelector('.grid-viewport');
      const initialScroll = viewport.scrollTop;
      const card = document.querySelector('.post-card .preview');
      card.focus(); card.click();
      await waitFor(() => document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img')));
      const viewer = document.querySelector('.image-viewer');
      const token = viewer.querySelector('img').src;
      viewer.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
      await waitFor(() => viewer.querySelector('img')?.src !== token && isDecoded(viewer.querySelector('img')));
      if (!viewer.querySelector('.viewer-bottom').textContent.includes('2 / 3')) throw new Error('前后图索引错误');
      const lease = decodeURIComponent(new URL(viewer.querySelector('img').src).pathname.slice(1));
      viewer.querySelector('[data-action="close-viewer"]').click();
      await waitFor(() => !document.querySelector('.image-viewer'));
      if (viewport.scrollTop !== initialScroll || document.activeElement !== card) throw new Error('返回未恢复锚点与焦点');
      if (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: lease })) throw new Error('查看资源未释放');
      stage = 'ui-settings';
      document.querySelector('[data-action="settings"]').click();
      const panel = document.querySelector('.settings-panel');
      if (!panel.open) throw new Error('设置未打开');
      const toggle = document.querySelector('[data-setting="show-info"]');
      toggle.click();
      await waitFor(() => !document.querySelector('.post-card .info'));
      await waitFor(() => !toggle.disabled);
      toggle.click();
      await waitFor(() => document.querySelector('.post-card .info'));
      panel.close();
      const bounds = document.querySelector('.post-card').getBoundingClientRect();
      const info = document.querySelector('.post-card .info').getBoundingClientRect();
      if (Math.abs(bounds.bottom - info.bottom) > 2) throw new Error('信息条未叠加在卡片底部');
      if ([...document.querySelectorAll('.home-entry button, button.home-entry')].some((button) => !button.disabled)) throw new Error('未验证入口可用');
    }
    if (requestedMode === 'grid') {
      const viewport = document.querySelector('.grid-viewport');
      const firstResource = decodeURIComponent(new URL(firstPreview).pathname.slice(1));
      if (!await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: firstResource })) {
        throw new Error('挂载预览未持有租约');
      }
      const bounded = () => {
        const columns = Number(viewport.dataset.columns);
        return document.querySelectorAll('.post-card').length <= (Math.ceil(viewport.clientHeight / 274) + 3) * columns;
      };
      stage = 'grid-priority';
      await checkPriorities();
      if (!document.querySelector('img[data-priority="visible"]') || !document.querySelector('img[data-priority="prefetch"]')) {
        throw new Error('网格未区分可见与预取');
      }
      viewport.scrollTop = 274 + 23;
      await waitFor(() => document.querySelector('[data-post-id="1"] img')?.dataset.priority === 'prefetch');
      if (document.querySelector('[data-post-id="1"] img').src !== firstPreview) throw new Error('优先级更新重建了资源');
      await checkPriorities();
      viewport.scrollTop = 0;
      await waitFor(() => document.querySelector('[data-post-id="1"] img')?.dataset.priority === 'visible');
      await checkPriorities();
      stage = 'grid-bottom';
      viewport.scrollTop = viewport.scrollHeight;
      await waitFor(() => document.querySelector('[data-post-id="1000"]') && !document.querySelector('[data-post-id="1"]') && bounded());
      stage = 'grid-released-preview';
      // WebKit 可能复用已解码图片，用测试专用 IPC 检查 Rust 租约注册表。
      const releaseDeadline = Date.now() + 3000;
      while (await window.__TAURI_INTERNALS__.invoke('preview_lease_active', { resource: firstResource })) {
        if (Date.now() >= releaseDeadline) throw new Error('离屏资源未撤销');
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
      stage = 'grid-remount-preview';
      viewport.scrollTop = 0;
      await waitFor(() => document.querySelector('[data-post-id="1"] img')?.src !== firstPreview
        && document.querySelector('[data-post-id="1"] img')?.naturalWidth > 0);
      stage = 'grid-resize';
      const originalColumns = Number(viewport.dataset.columns);
      viewport.scrollTop = 20 * 274 + 23;
      await waitFor(() => Number(viewport.dataset.start) > 0);
      const anchor = Math.floor(viewport.scrollTop / 274) * Number(viewport.dataset.columns) + 1;
      viewport.style.width = '390px';
      await waitFor(() => Number(viewport.dataset.columns) <= 2 && document.querySelector(`[data-post-id="${anchor}"]`) && bounded());
      viewport.style.width = '';
      await waitFor(() => Number(viewport.dataset.columns) === originalColumns && bounded());
      stage = 'grid-replace';
      const anchorScroll = viewport.scrollTop;
      const anchorCard = document.querySelector('.post-card .preview');
      anchorCard.focus(); anchorCard.click();
      await waitFor(() => document.querySelector('.image-viewer[open] img') && isDecoded(document.querySelector('.image-viewer img')));
      document.querySelector('[data-action="close-viewer"]').click();
      await waitFor(() => !document.querySelector('.image-viewer'));
      if (viewport.scrollTop !== anchorScroll || document.activeElement !== anchorCard) throw new Error('深处查看返回丢失锚点或焦点');
      const token = document.querySelector('img')?.src;
      document.querySelector('.toolbar button').click();
      await waitFor(() => viewport.dataset.total === '1000' && viewport.scrollTop === 0 && document.querySelector('[data-post-id="1"]') && document.querySelector('img')?.src !== token);
      await waitFor(() => document.querySelectorAll('img').length >= 3 && [...document.querySelectorAll('img')].every(isDecoded));
      stage = 'grid-decode-batches';
      if (maxPublishBatch === 0 || maxPublishBatch > 2) throw new Error('预览显示未分批');
      if (!bounded()) throw new Error('网格挂载量越界');
    }
    posts = document.querySelectorAll('.post-card').length;
    decoded = [...document.querySelectorAll('img')].filter(isDecoded).length;
    const connection = document.querySelector('.connection-status')?.getAttribute('data-connection');
    const queryPersistence = requestedMode === 'query-save' || requestedMode === 'query-restore';
    passed = !document.querySelector('[role="alert"]') && decoded >= (queryPersistence ? 1 : 3)
      && document.querySelector('.grid-viewport')?.dataset.total === (queryPersistence ? '1' : thousand ? '1000' : mode === 'live' ? '24' : '3')
      && connection === (requestedMode === 'webpage' || requestedMode === 'search-webpage' ? 'webpage' : mode === 'live' ? 'api' : 'offline');
    stage = 'complete';
  } catch (cause) {
    if(stage==='offline-images') {
      const images=[...document.querySelectorAll('.post-card img')];
      stage+=`-${document.visibilityState}-images${images.length}-loaded${images.filter(image=>image.complete&&image.naturalWidth>0).length}-failed${document.querySelectorAll('.post-card .failure').length}`;
    }
    // 只附加固定错误码，帮助区分网络与契约失败，不输出页面内容或远端响应。
    const codes=['network','contract','tag_contract','tag_unverified','score_contract','dimensions_contract','aspect_contract','order_contract','html_layout_changed','html_data_missing','response_too_large','resource_denied','access_restricted','invalid_image','unexpected_response'];
    if(codes.includes(cause?.code))stage+=`-${cause.code}`;
  }
  posts = document.querySelectorAll('.post-card').length;
  batches.disconnect();
  decoded = [...document.querySelectorAll('img')].filter(isDecoded).length;
  const alert = document.querySelector('[role="alert"]')?.textContent?.slice(0, 160) || '';
  const connection = document.querySelector('.connection-status')?.getAttribute('data-connection') || '';
  await window.__TAURI_INTERNALS__.invoke('finish_smoke', { report: { passed, mode, posts, decoded, stage, alert, connection } });
})();
