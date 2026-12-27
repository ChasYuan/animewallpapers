import './install-backend-capabilities.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';
import { effect_root, user_pre_effect, untrack } from 'svelte/internal/client';
import { Pagination, mergePageWindow, pageAtPosition, MAX_PAGE } from '../src/lib/pagination.ts';
import { DiscoveryCache, discoveryCacheKey } from '../src/lib/discovery-cache.ts';
import { restorePageWindows } from '../src/lib/navigation.ts';
import { rankedDiscovery } from '../src/lib/discovery.ts';
import { formatSearchSyntax, parseSearchSyntax } from '../src/lib/search-syntax.ts';
import { imageTagQuery } from '../src/lib/search.ts';

function discoveryNavigation() {
  const {state:s}=browsing(); let now=1000, next=0;
  const snapshots=new Map(), calls=[];
  Object.assign(s,{
    Date:{now:()=>now}, discoveryCache:new DiscoveryCache(()=>now),discoveryCacheKey,
    queryLimit:24, discovery:{kind:'latest'}, query:{tags:[],excludedTags:[]},
    backStack:[],forwardStack:[],navigationError:'',popularPeriod:'week',popularDate:'2026-11-06',
    gridRevision:0,querySaveError:'',
    selectedIndex:null,restorePageWindows,rankedDiscovery,
    saveRating:async()=>{},readUploader:async()=>{},
    revealListPending:async()=>{},revealListResult:async()=>{},
    restoreScoreRange:()=>{},restoreDimensions:()=>{},restoreAspect:()=>{},restoreDates:()=>{},
    applyBrowsingSpec:spec=>{s.site=spec.site;s.discovery=spec.discovery;if(spec.discovery.kind==='latest'){s.popularPeriod='day';s.popularDate='2026-01-01';}},
    grid:{position:()=>({scrollTop:s.scroll??75,activeIndex:0}),restorePosition:async position=>{s.restored=position;}},
    document:{activeElement:{}},
    invoke:async(command,args)=>{
      calls.push({command,args});
      if(command==='checkpoint_navigation'){
        const id=++next;snapshots.set(id,s.posts.map(p=>({...p})));return id;
      }
      if(command==='restore_navigation'){
        if(!snapshots.has(args.id))throw Error('expired');
        const result=snapshots.get(args.id).map(p=>({...p,previewToken:`${args.generation}-${p.postId}`}));
        if(!args.preserve)snapshots.delete(args.id);
        return result;
      }
      if(command==='list_posts')return {page:args.spec.page,mode:'live',connection:'api',fallbackReason:null,hasNext:true,
        posts:(args.spec.discovery.kind==='latest'?[1,2]:[3,4]).map(id=>post(id+(args.spec.page-1)*4))};
      if(command==='save_search')return null;
      throw Error('unexpected '+command);
    },
  });
  const spec={site:'yandere',rating:'all',page:1,limit:24,sort:'latest',direction:'desc',discovery:{kind:'latest'}};
  s.loadedView={spec,fetchedAt:now,cacheEpoch:0,mode:'live',connection:'auto',path:'api',fallback:null,
    windows:[{page:1,ids:[1,2]}],canNext:true,visiblePage:1,position:{scrollTop:0,activeIndex:0},selectedIndex:null};
  const api=bind(s,'../src/App.svelte',['checkpoint','currentSearch','load','openDiscovery','restoreDiscoveryView','adoptBrowsingState','refreshList']);
  return {s,calls,snapshots,...api,advance:value=>{now+=value;},settle:()=>new Promise(resolve=>setImmediate(resolve))};
}
test('随机入口复用发现查询，清除旧筛选并保留内容分级',async()=>{
  const h=discoveryNavigation();h.s.rating='safe';
  await h.openDiscovery('random');await h.settle();
  const request=h.calls.find(call=>call.command==='list_posts').args.spec;
  assert.equal(request.discovery.kind,'latest');assert.equal(request.sort,'random');
  assert.equal(request.rating,'safe');assert.deepEqual(request.tags,[]);
});

test('热门与最新往返复用实际App快照，恢复位置和新token，保留热门周期且不重发列表',async()=>{
  const h=discoveryNavigation(),{s}=h;
  s.settingsRestored=true;
  await h.openDiscovery('popular');await h.settle();
  assert.deepEqual(s.posts.map(p=>p.postId),[3,4]);
  await h.openDiscovery('latest');await h.settle();
  assert.deepEqual(s.posts.map(p=>p.postId),[1,2]);assert.equal(s.restored.scrollTop,75);
  assert.equal(s.popularPeriod,'week');assert.equal(s.popularDate,'2026-11-06');
  assert.equal(h.calls.filter(c=>c.command==='save_search').at(-1).args.spec.discovery.kind,'latest');
  await h.openDiscovery('popular');await h.settle();
  assert.deepEqual(s.posts.map(p=>p.postId),[3,4]);
  assert.equal(h.calls.filter(c=>c.command==='list_posts').length,1);
  assert.ok(h.calls.filter(c=>c.command==='restore_navigation').every(c=>c.args.preserve===true));
  assert.ok(s.posts.every(p=>p.previewToken!=='token-'+p.postId));
  assert.equal(s.loadedView.fetchedAt,1000);
});
test('活动页重复点击不请求；缓存过期与手动刷新重新读列表，失效快照只回落一次',async()=>{
  const h=discoveryNavigation();
  await h.openDiscovery('latest');await h.settle();assert.equal(h.calls.length,0);
  await h.openDiscovery('popular');await h.settle();
  h.snapshots.clear();await h.openDiscovery('latest');await h.settle();
  assert.equal(h.calls.filter(c=>c.command==='list_posts').length,2);
  h.advance(5*60*1000);await h.openDiscovery('popular');await h.settle();
  assert.equal(h.calls.filter(c=>c.command==='list_posts').length,3);
  h.refreshList();await h.settle();
  assert.equal(h.calls.filter(c=>c.command==='list_posts').length,4);
  assert.equal(h.s.navigationBusy,false);assert.equal(h.s.error,'');
});
test('清理账号缓存后旧导航状态不再复用；翻页追加不延长最初列表缓存时间',async()=>{
  const h=discoveryNavigation();
  h.s.discoveryCache.clear();await h.openDiscovery('latest');await h.settle();
  assert.equal(h.calls.filter(c=>c.command==='list_posts').length,1);
  const original=h.s.loadedView.fetchedAt;h.advance(1000);
  h.s.page=2;await h.load(false,undefined,true);
  assert.equal(h.s.loadedView.fetchedAt,original);
  assert.equal(h.s.pageWindow.length,2);assert.equal(h.s.error,'');
});
test('缓存恢复等待期间改变分级时丢弃旧回执，按当前分级重新请求',async()=>{
  const h=discoveryNavigation();await h.openDiscovery('popular');await h.settle();
  const invoke=h.s.invoke,held=Promise.withResolvers();let entered;
  const started=new Promise(resolve=>{entered=resolve;});
  h.s.invoke=async(command,args)=>{
    if(command==='restore_navigation'){entered();await held.promise;}
    return invoke(command,args);
  };
  const switching=h.openDiscovery('latest');await started;
  h.s.rating='safe';held.resolve();await switching;await h.settle();
  assert.equal(h.s.rating,'safe');
  assert.equal(h.calls.filter(c=>c.command==='list_posts').at(-1).args.spec.rating,'safe');
  assert.equal(h.s.loadedView.spec.rating,'safe');
});
test('导航恢复期间不清空当前列表或并发清理图片缓存',async()=>{
  const h=discoveryNavigation();h.s.navigationBusy=true;
  const clear=bind(h.s,'../src/App.svelte',['clearPreviews']).clearPreviews;
  const original=h.s.posts;await clear();
  assert.equal(h.s.posts,original);assert.equal(h.calls.length,0);
});
test('网络读取未完成仍能切回已缓存页，旧请求迟到不覆盖当前列表',async()=>{
  const h=discoveryNavigation(),invoke=h.s.invoke;
  const held=Promise.withResolvers(),started=Promise.withResolvers();
  h.s.invoke=async(command,args)=>{
    if(command==='list_posts'){started.resolve();await held.promise;}
    return invoke(command,args);
  };
  await h.openDiscovery('popular');await started.promise;
  assert.equal(h.s.loading,true);
  await h.openDiscovery('popular');
  await h.openDiscovery('latest');await h.settle();
  assert.deepEqual(h.s.posts.map(p=>p.postId),[1,2]);assert.equal(h.s.loading,false);
  held.resolve();await h.settle();
  assert.deepEqual(h.s.posts.map(p=>p.postId),[1,2]);
  assert.equal(h.calls.filter(c=>c.command==='list_posts').length,1);
});

function savedTagsNavigation() {
  const {state:s}=browsing();
  const snapshots=new Map(),calls=[];
  Object.assign(s,{
    backStack:[],forwardStack:[],bookmarksOpen:false,bookmarkSite:'yandere',navigationError:'',gridRevision:0,
    bookmarkPanel:{parentElement:{scrollTop:0},focus(){s.focused=true;}},
    filterPanel:{hidePopover(){}},libraryPanel:{hidePopover(){}},
    loadedView:{spec:{site:'yandere'},windows:[{page:1,ids:[1,2]}],visiblePage:1,position:{scrollTop:0,activeIndex:0},selectedIndex:null},
    grid:{position:()=>({scrollTop:450,activeIndex:1,containerScrollTop:25}),restorePosition:async p=>{s.restoredPosition=p;}},
    restorePageWindows,applyBrowsingSpec:spec=>{s.site=spec.site;},saveRating:async()=>{},readUploader:async()=>{},
    text:{navigationCheckpointFailed:'checkpoint failed'},
    invoke:async(command,args)=>{
      calls.push(command);
      if(command==='checkpoint_navigation'){const id=snapshots.size+1;snapshots.set(id,s.posts.map(p=>({...p})));return id;}
      if(command==='restore_navigation')return snapshots.get(args.id).map(p=>({...p,previewToken:'restored-'+p.postId}));
      throw new Error('unexpected command '+command);
    },
  });
  const api=bind(s,'../src/App.svelte',['checkpoint','openBookmarks','navigateHistory','adoptBrowsingState']);
  return {s,calls,...api};
}

test('打开收藏标签只保存浏览快照，返回恢复列表位置，前进恢复标签页',async()=>{
  const h=savedTagsNavigation(),{s}=h;
  await h.openBookmarks();
  assert.equal(s.bookmarksOpen,true);assert.equal(s.backStack.length,1);
  assert.deepEqual(h.calls,['checkpoint_navigation']);
  s.bookmarkPanel.parentElement.scrollTop=120;
  await h.navigateHistory('back');
  assert.equal(s.bookmarksOpen,false);assert.deepEqual(s.posts.map(p=>p.postId),[1,2]);
  assert.deepEqual(s.restoredPosition,{scrollTop:450,activeIndex:1,containerScrollTop:25});
  assert.equal(s.forwardStack[0].surface,'bookmarks');
  await h.navigateHistory('forward');
  assert.equal(s.bookmarksOpen,true);assert.equal(s.bookmarkPanel.parentElement.scrollTop,120);
  assert.equal(s.navigationBusy,false);
});

test('收藏标签页发起搜索后，后退回标签页，前进恢复搜索结果',async()=>{
  const h=savedTagsNavigation(),{s}=h;
  await h.openBookmarks();s.bookmarkPanel.parentElement.scrollTop=70;
  Object.assign(s,{site:'konachan',query:{tags:['test_tag'],excludedTags:[]},sort:'latest',selectedIndex:null});
  const api=bind(s,'../src/App.svelte',['load','checkpoint']);
  const originalInvoke=s.invoke;
  s.invoke=async(command,args)=>command==='list_posts'
    ? {page:1,mode:'live',connection:'api',fallbackReason:null,hasNext:false,posts:[{...post(9),site:'konachan'}]}
    : originalInvoke(command,args);
  await api.load(true);
  assert.equal(s.bookmarksOpen,false);assert.equal(s.backStack.at(-1).surface,'bookmarks');
  await h.navigateHistory('back');assert.equal(s.bookmarksOpen,true);
  assert.equal(s.bookmarkPanel.parentElement.scrollTop,70);
  await h.navigateHistory('forward');assert.equal(s.bookmarksOpen,false);
  assert.equal(s.site,'konachan');assert.equal(s.posts[0].postId,9);
});

test('快照或恢复失败保留当前页面和导航栈，可显式重试',async()=>{
  const h=savedTagsNavigation(),{s}=h,originalInvoke=s.invoke;
  s.invoke=async()=>{throw new Error('failed');};
  await h.openBookmarks();assert.equal(s.bookmarksOpen,false);assert.equal(s.backStack.length,0);
  assert.equal(s.navigationError,'checkpoint failed');assert.equal(s.navigationBusy,false);
  s.invoke=originalInvoke;await h.openBookmarks();
  s.invoke=async()=>{throw new Error('failed');};
  await h.navigateHistory('back');
  assert.equal(s.bookmarksOpen,true);assert.equal(s.backStack.length,1);assert.equal(s.forwardStack.length,0);
  s.invoke=originalInvoke;await h.navigateHistory('back');assert.equal(s.bookmarksOpen,false);
});

test('空列表也可进入收藏页，重复进入不添加历史或发起图片请求',async()=>{
  const h=savedTagsNavigation(),{s}=h;s.posts=[];s.loadedView=null;
  await h.openBookmarks();await h.openBookmarks();
  assert.equal(s.bookmarksOpen,true);assert.equal(s.backStack.length,0);assert.deepEqual(h.calls,[]);
  const api=bind(s,'../src/App.svelte',['loadNext','loadPrevious']);
  s.load=()=>{throw new Error('hidden grid request');};s.pageWindow=[{page:2,posts:[post(1)]}];
  await api.loadNext();await api.loadPrevious();
});

test('旧组合书签切到另一站后，返回收藏页恢复之前选择的站点',async()=>{
  const h=savedTagsNavigation(),{s}=h;
  s.site='konachan';await h.openBookmarks();
  // applySearch先改site再启动load；收藏页快照不能读取已经改变的目标站点。
  s.site='yandere';
  const entry=await h.checkpoint();
  assert.equal(entry.site,'konachan');
  s.bookmarksOpen=false;s.backStack.push(entry);
  await h.navigateHistory('back');
  assert.equal(s.bookmarksOpen,true);assert.equal(s.site,'konachan');
});

test('空搜索结果可经收藏页往返，恢复非空列表不会残留空结果计数',async()=>{
  const h=savedTagsNavigation(),{s}=h;
  s.selectedIndex=null;
  const api=bind(s,'../src/App.svelte',['load','checkpoint']);
  const originalInvoke=s.invoke;
  s.invoke=async(command,args)=>command==='list_posts'
    ? {page:1,mode:'live',connection:'api',fallbackReason:null,hasNext:false,posts:[]}
    : originalInvoke(command,args);
  await api.load(true);assert.equal(s.received,0);
  await h.openBookmarks();
  await h.navigateHistory('back');assert.equal(s.bookmarksOpen,false);assert.equal(s.posts.length,0);
  await h.navigateHistory('back');assert.equal(s.posts.length,2);assert.equal(s.received,2);
  assert.equal(s.duplicates,0);
});

test('收藏页切站清理旧投稿者和隐藏筛选，不发起列表请求',()=>{
  const h=savedTagsNavigation(),{s}=h;
  Object.assign(s,{bookmarksOpen:true,site:'konachan',uploader:'old_user',uploaderProfile:{},connection:'webpage',
    query:{tags:['old_tag'],excludedTags:[]},searchDraft:'old_tag',searchError:'old error',
    siteCapability:()=>({api:true,webpage:false}),restoreDiscovery(){s.discovery={kind:'latest'};},
    restoreScoreRange(v){s.scoreRange=v;},restoreDimensions(v){s.widthRange=v.width??null;},
    restoreAspect(v){s.aspectRange=v;},restoreDates(v){s.dateRange=v;},
    load(){throw new Error('unexpected list request');},
  });
  s.widthRange={min:4000};
  bind(s,'../src/App.svelte',['siteChanged']).siteChanged();
  assert.equal(s.uploader,null);assert.equal(s.widthRange,null);assert.deepEqual(s.query.tags,[]);
  assert.equal(s.searchDraft,null);
  assert.equal(s.connection,'auto');assert.equal(s.bookmarksOpen,true);assert.equal(s.bookmarkSite,'konachan');
});

test('异步验证完成时若已进入收藏页，只恢复账号，不跳回图片列表',async()=>{
  const h=savedTagsNavigation(),{s}=h;let finish;
  Object.assign(s,{site:'konachan',bookmarksOpen:false,accountReadOpen:false,verificationRefreshing:false,
    nextIdentityCheck:()=>1,accountSession:{saved:()=>new Promise(resolve=>{finish=resolve;})},
    load(){throw new Error('unexpected list request');},
  });
  const request=bind(s,'../src/App.svelte',['resumeVerifiedSite']).resumeVerifiedSite();
  s.bookmarksOpen=true;finish(false);await request;
  assert.equal(s.bookmarksOpen,true);assert.equal(s.verificationRefreshing,false);
});

test('收藏页清理图片缓存后保持页面，不触发隐藏列表重载',async()=>{
  const h=savedTagsNavigation(),{s}=h;
  Object.assign(s,{bookmarksOpen:true,isDesktop:()=>true,cacheError:'',readCacheStatus:async()=>{},
    invoke:async command=>{assert.equal(command,'clear_preview_cache');},
    load(){throw new Error('unexpected list request');},
  });
  await bind(s,'../src/App.svelte',['clearPreviews']).clearPreviews();
  assert.equal(s.bookmarksOpen,true);assert.equal(s.clearingPreviews,false);
  assert.equal(s.loadedView,null);
});

test('收藏页搜索失败不会把之前的成功查询误当成新页面快照',async()=>{
  const h=savedTagsNavigation(),{s}=h;
  await h.openBookmarks();
  const originalInvoke=s.invoke;
  s.invoke=async(command,args)=>{
    if(command==='list_posts')throw new Error('network failed');
    return originalInvoke(command,args);
  };
  const api=bind(s,'../src/App.svelte',['load','checkpoint']);
  await api.load(true);
  assert.equal(s.error,'network failed');assert.equal(s.loadedView,null);
  assert.equal(await h.checkpoint(),null);
  await h.navigateHistory('back');assert.equal(s.bookmarksOpen,true);
  assert.equal(s.forwardStack.length,0);
});

// 执行组件中的实际函数，避免为分页和快捷键另写一套实现。
function functions(file, names) {
  const source = readFileSync(new URL(file, import.meta.url), 'utf8').split('<script lang="ts">')[1].split('</script>')[0];
  const ast = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  return ast.statements.filter(node => ts.isFunctionDeclaration(node) && names.includes(node.name?.text))
    .map(node => ts.transpileModule(node.getText(ast).replace(/^export\s+/,''), {compilerOptions:{target:ts.ScriptTarget.ESNext}}).outputText).join('\n');
}
function bind(state, file, names) {
  return new Function('state', `with (state) { ${functions(file, names)}; return {${names.join(',')}}; }`)(state);
}
const post = id => ({site:'yandere',postId:id,previewToken:`token-${id}`,tagTypes:{}});

test('详情首次初始化时预渲染索引同步可执行，不读取尚未声明的待切图状态',()=>{
  const source=readFileSync(new URL('../src/lib/ImageViewer.svelte',import.meta.url),'utf8').split('<script lang="ts">')[1].split('</script>')[0];
  const ast=ts.createSourceFile('ImageViewer.ts',source,ts.ScriptTarget.Latest,true,ts.ScriptKind.TS);
  const nodes=ast.statements.filter(node=>
    ts.isVariableStatement(node) && node.declarationList.declarations.some(item=>['index','selected','pendingIndex'].includes(item.name.getText(ast)))
    || ts.isExpressionStatement(node) && node.getText(ast).startsWith('$effect.pre(') && node.getText(ast).includes('remapIndex')
    || ts.isFunctionDeclaration(node) && node.name?.text==='remapIndex');
  assert.equal(nodes.length,5);
  const body=nodes.map(node=>node.getText(ast)).join('\n');
  const javascript=ts.transpileModule(body,{compilerOptions:{target:ts.ScriptTarget.ESNext}}).outputText;
  const initialize=new Function('$state','$effect','untrack','posts','initialIndex',`return () => {${javascript}}`)(
    value=>value,{pre:user_pre_effect},untrack,[post(1),post(2)],1);
  // 使用已安装Svelte的真实预渲染调度，不能把pre-effect延后到全部声明之后。
  const destroy=effect_root(initialize);
  destroy();
});

function browsing(pages = [{page:1, posts:[post(1),post(2)]}]) {
  const state = {
    discoveryCache:new DiscoveryCache(), pageWindow:pages, posts:pages.flatMap(item=>item.posts), page:pages.at(-1).page,
    selectedIndex:pages.flatMap(item=>item.posts).length-1, visiblePage:1,
    navigationBusy:false, bookmarksOpen:false, clearingPreviews:false, disposed:false, loading:false, settingsReady:true,
    generation:1, resourceGeneration:1, gridRevision:0, loadedView:null, pagination:new Pagination(),
    viewerRevision:0, viewerPageRequest:null, viewerPrefetchAttempts:new Set(),
    forwardAvailable:true, canNext:true, appendFailed:false, prependFailed:false,
    error:'', pendingList:0, listStopped:false, received:0, duplicates:0,
    connection:'auto', activeConnection:'api', fallbackReason:null, site:'yandere', mode:'live',
    legacyPopular:false, uploader:null, rating:'all', queryLimit:2, dateRange:null, sort:'latest', direction:'desc',
    discovery:{kind:'search'}, scoreRange:null, widthRange:null, heightRange:null, aspectRange:null, query:{tags:[],excludedTags:[]},
    settingsRestored:false, isDesktop:()=>true, copyDiscovery:value=>value, rememberTagTypes:()=>{},
    mergePageWindow, pageAtPosition, MAX_PAGE, text:{paginationContract:'contract'},
    tick:async()=>{}, viewerOrigin:null, grid:{
      scrollToPost:async value=>{state.scrolled=value;},
      restorePostFocus:async value=>{state.focusedPost=value;},
    },
  };
  const api = bind(state, '../src/App.svelte', ['currentSearch','load','viewerPostIndex','loadViewerPage','prefetchViewerPages','viewerBoundary','syncViewerIndex','gridPosition']);
  state.currentSearch = api.currentSearch;
  return {state, ...api};
}
function response(state, ids, hasNext = true) {
  return {page:state.page, mode:'live', connection:'api', fallbackReason:null, posts:ids.map(post), hasNext};
}

test('详情标签和手动搜索都用同一查询回显，保留生效的分级、筛选和排序', async()=>{
  const view=browsing(), s=view.state;
  let pending;
  const requests=[];
  Object.assign(s,{
    rating:'safe',widthRange:{min:1920},sort:'score',direction:'asc',discovery:{kind:'latest'},
    scoreMin:'',scoreMax:'',widthMin:'1920',widthMax:'',heightMin:'',heightMax:'',dateMin:'',dateMax:'',aspectMin:'',aspectMax:'',
    formatDate:()=>'',
    searchDraft:'未提交的标签',searchError:'',popular:false,imageTagQuery,parseSearchSyntax,
    document:{activeElement:null},HTMLFormElement:class {},siteCapability:()=>({query:{maxTags:2}}),
    restoreDiscovery(value={kind:'latest'}){s.discovery=value;},
    restoreScoreRange(value){s.scoreRange=value;s.scoreMin=value?.min==null?'':String(value.min);s.scoreMax=value?.max==null?'':String(value.max);},
    restoreDimensions(value){s.widthRange=value.width??null;s.heightRange=value.height??null;s.widthMin=s.widthRange?.min==null?'':String(s.widthRange.min);s.widthMax=s.widthRange?.max==null?'':String(s.widthRange.max);s.heightMin=s.heightRange?.min==null?'':String(s.heightRange.min);s.heightMax=s.heightRange?.max==null?'':String(s.heightRange.max);},
    restoreAspect(value){s.aspectRange=value;s.aspectMin=value?.min==null?'':String(value.min);s.aspectMax=value?.max==null?'':String(value.max);},
    restoreDates(value){s.dateRange=value;s.dateMin='';s.dateMax='';},
    readUploader(){},revealListPending(){},revealListResult(){},checkpoint:async()=>null,
    load(...args){pending=view.load(...args);},
    invoke:async(command,args)=>{assert.equal(command,'list_posts');requests.push(args.spec);return response(s,[1]);},
  });
  Object.defineProperty(s,'appliedSearchInput',{get:()=>formatSearchSyntax(view.currentSearch())});
  Object.defineProperty(s,'searchInput',{get:()=>s.searchDraft??s.appliedSearchInput});
  const actions=bind(s,'../src/App.svelte',['applyImageTag','search']);
  actions.applyImageTag('yandere','sky');
  await pending;
  assert.equal(s.searchInput,'sky width:>=1920 rating:safe limit:2 order:score_asc');
  assert.equal(s.searchInput,formatSearchSyntax(requests[0]));

  s.searchDraft='sea width:>=2560 rating:safe';
  actions.search();
  await pending;
  assert.equal(s.searchInput,'sea width:>=2560 rating:safe');
  assert.equal(s.searchInput,formatSearchSyntax(requests[1]));
});

test('详情末图加载下一页，保留同资源代次与许可，关闭后才定位图库', async()=>{
  const view=browsing(), s=view.state;
  s.invoke=async(command,args)=>{
    assert.equal(command,'list_posts'); assert.equal(args.spec.page,2);
    assert.equal(args.generation,1); assert.deepEqual(args.retainTokens,['token-1','token-2']);
    return response(s,[3,4]);
  };
  const next=await view.viewerBoundary(1);
  assert.equal(next.postId,3); assert.equal(s.selectedIndex,1);
  await view.syncViewerIndex(s.posts.indexOf(next));
  assert.equal(s.posts[s.selectedIndex].postId,3); assert.equal(s.visiblePage,2); assert.equal(s.scrolled,undefined);
  view.gridPosition(0,4); assert.equal(s.visiblePage,2);
  assert.equal(s.loadedView.selectedIndex,2); assert.equal(s.loadedView.visiblePage,2);
  await bind(s,'../src/App.svelte',['finishGridViewer']).finishGridViewer();
  assert.equal(s.selectedIndex,null);
  assert.equal(s.scrolled,next);
  assert.equal(s.focusedPost,next);
});

test('五页窗口向前淘汰及向后补页时按图片身份定位，索引不指向其他图',async()=>{
  const view=browsing(Array.from({length:5},(_,i)=>({page:i+1,posts:[post(i*2+1),post(i*2+2)]}))),s=view.state;
  s.invoke=async()=>response(s,[11,12]);
  let next=await view.viewerBoundary(1);
  assert.equal(s.pageWindow.length,5); assert.equal(s.pageWindow[0].page,2);
  assert.equal(s.posts[s.selectedIndex].postId,10); assert.equal(next.postId,11);
  s.selectedIndex=0; s.invoke=async()=>response(s,[1,2]);
  next=await view.viewerBoundary(-1);
  assert.equal(s.pageWindow.length,5); assert.equal(s.posts[s.selectedIndex].postId,3);
  assert.equal(next.postId,2);
});

test('翻页失败保留详情与旧数据，重试相同页；重复页和末页不会误选图',async()=>{
  const view=browsing(),s=view.state,requested=[];
  s.invoke=async()=>{requested.push(s.page);throw new Error('offline');};
  await assert.rejects(view.viewerBoundary(1),/offline/);
  assert.equal(s.selectedIndex,1); assert.equal(s.posts[1].postId,2);
  s.invoke=async()=>{requested.push(s.page);return response(s,[3,4]);};
  assert.equal((await view.viewerBoundary(1)).postId,3); assert.deepEqual(requested,[2,2]);
  s.selectedIndex=3; s.invoke=async()=>response(s,[3,4]);
  assert.equal(await view.viewerBoundary(1),null); assert.equal(s.posts[s.selectedIndex].postId,4);
  s.invoke=async()=>response(s,[],false);
  assert.equal(await view.viewerBoundary(1),null); assert.equal(s.forwardAvailable,false);
  s.invoke=()=>assert.fail('已到末页不能请求'); assert.equal(await view.viewerBoundary(1),null);
});

test('连续重复页不挤掉当前图片，最大页失败仍可重试原页',async()=>{
  const view=browsing(),s=view.state;
  s.invoke=async()=>response(s,[1,2]);
  for(let i=0;i<7;i++) {
    assert.equal(await view.viewerBoundary(1),null);
    assert.equal(s.posts[s.selectedIndex].postId,2);
    assert.ok(s.pageWindow.length<=5);
  }
  const last=browsing([{page:999,posts:[post(1),post(2)]}]),l=last.state;
  l.invoke=async()=>{throw new Error('offline');};
  await assert.rejects(last.viewerBoundary(1),/offline/);
  l.invoke=async()=>response(l,[3],false);
  assert.equal((await last.viewerBoundary(1)).postId,3);assert.equal(l.page,1000);
});

test('浏览页末即预加载，保留当前图；切入已缓存下一页不重复请求',async()=>{
  const view=browsing(),s=view.state;let calls=0;
  s.invoke=async()=>{calls++;return response(s,[3,4,5]);};
  await view.prefetchViewerPages(s.posts[1]);
  assert.equal(calls,1);assert.equal(s.posts[s.selectedIndex].postId,2);
  assert.equal((await view.viewerBoundary(1)).postId,3);assert.equal(calls,1);
  await view.prefetchViewerPages(s.posts[1]);assert.equal(calls,1);
});

test('浏览页首即补上一页，重复通知及已有缓存不重复加载',async()=>{
  const view=browsing([{page:2,posts:[post(3),post(4)]}]),s=view.state;let calls=0;
  s.selectedIndex=0;s.forwardAvailable=false;s.invoke=async()=>{calls++;return response(s,[1,2]);};
  await view.prefetchViewerPages(s.posts[0]);
  assert.equal(calls,1);assert.equal(s.posts[s.selectedIndex].postId,3);
  await view.prefetchViewerPages(s.posts[s.selectedIndex]);assert.equal(calls,1);
  assert.equal((await view.viewerBoundary(-1)).postId,2);assert.equal(calls,1);
});

test('预加载与切页共享在途请求，期间向回切图不会被迟到结果拉回',async()=>{
  const view=browsing(),s=view.state;let resolve,calls=0;
  s.invoke=()=>{calls++;return new Promise(done=>{resolve=done;});};
  const prefetch=view.prefetchViewerPages(s.posts[1]);
  const boundary=view.viewerBoundary(1);
  assert.equal(calls,1);resolve(response(s,[3,4,5]));await prefetch;
  assert.equal((await boundary).postId,3);assert.equal(calls,1);
  s.selectedIndex=4;
  const second=view.prefetchViewerPages(s.posts[3]);
  s.selectedIndex=0;resolve(response(s,[6,7,8]));await second;
  assert.equal(s.posts[s.selectedIndex].postId,1);
});

test('预加载失败不自动重试，明确切页可重试；连空页不自动追页',async()=>{
  const view=browsing(),s=view.state;let calls=0;
  s.invoke=async()=>{calls++;throw new Error('offline');};
  await view.prefetchViewerPages(s.posts[1]);await view.prefetchViewerPages(s.posts[1]);
  assert.equal(calls,1);assert.equal(s.posts[s.selectedIndex].postId,2);
  s.invoke=async()=>{calls++;return response(s,[1,2]);};
  assert.equal(await view.viewerBoundary(1),null);assert.equal(calls,2);
  await view.prefetchViewerPages(s.posts[1]);assert.equal(calls,2);
});

test('五页窗口预加载期间回看淘汰边界，不移除当前图',async()=>{
  const view=browsing(Array.from({length:5},(_,i)=>({page:i+1,posts:[post(i*2+1),post(i*2+2)]}))),s=view.state;
  let resolve;s.invoke=()=>new Promise(done=>{resolve=done;});
  const prefetch=view.prefetchViewerPages(s.posts[9]);
  s.selectedIndex=0;resolve(response(s,[11,12]));await prefetch;
  assert.equal(s.posts[s.selectedIndex].postId,1);assert.equal(s.pageWindow.length,5);
  assert.equal(s.pageWindow[0].page,1);assert.equal(s.page,5);
});

function viewer() {
  const state={index:1,posts:[post(1),post(2)],selected:post(2),pendingIndex:null,pendingWrites:0,favoriteBusy:false,scoreSubmitting:false,maxZoom:4,lastNavigationAt:-Infinity,
    closeRequested:false,boundaryDirection:0,boundaryRevision:0,onindexchange:undefined,boundaryError:'',previewClosed:false,hasNextPage:true,hasPreviousPage:false,
    reset:()=>{},imageSize:{},text:{viewerNoNewImages:'empty'},
    dialog:{open:true},document:{querySelectorAll:()=>[],querySelector:()=>null},Element:class {},HTMLElement:class {},
    accountScore:{rate:async target=>{state.rating=target;state.rates=(state.rates??0)+1;}},
  };
  Object.defineProperty(state,'boundaryBusy',{get:()=>state.boundaryDirection!==0});
  return {state,...bind(state,'../src/lib/ImageViewer.svelte',['remapIndex','showIndex','navigateIndex','move','navigate'])};
}
function key(value,extra={}) {return {key:value,target:null,preventDefault(){this.prevented=true;},...extra};}

test('全局历史快捷键在浮层、输入法或已处理事件中让行，返回列表后可正常前后导航', () => {
  const calls = [];
  let openSurface = null;
  const document = {
    querySelector: selectors => selectors.split(',').some(selector => selector.trim() === openSurface) ? {} : null,
  };
  const { navigationKey } = bind({ document, navigateHistory: direction => calls.push(direction) }, '../src/App.svelte', ['navigationKey']);
  for (const surface of ['dialog[open]', ':popover-open']) {
    openSurface = surface;
    const event = key('ArrowLeft', { altKey: true });
    navigationKey(event);
    assert.equal(event.prevented, undefined);
  }
  openSurface = null;
  for (const flags of [{ isComposing: true }, { keyCode: 229 }, { defaultPrevented: true }]) {
    navigationKey(key('ArrowLeft', { altKey: true, ...flags }));
  }
  assert.deepEqual(calls, []);
  for (const arrow of ['ArrowLeft', 'ArrowRight']) {
    const event = key(arrow, { altKey: true });
    navigationKey(event);
    assert.equal(event.prevented, true);
  }
  assert.deepEqual(calls, ['back', 'forward']);
});

test('关闭详情允许从原生恢复的旧触发卡片移到当前图，但不抢其他主动焦点',async()=>{
  const current=post(2),origin={},other={},body={};let focused=false;
  const target={getBoundingClientRect:()=>({top:10,bottom:20}),focus(){focused=true;}};
  const viewport={querySelector:()=>target,getBoundingClientRect:()=>({top:0,bottom:100})};
  const state={disposed:false,viewport,posts:[post(1),current],activeIndex:0,document:{body,activeElement:origin},focusIndex:()=>assert.fail('当前图已可见')};
  const api=bind(state,'../src/lib/VirtualGrid.svelte',['restorePostFocus']);
  await api.restorePostFocus(current,origin);assert.equal(focused,true);assert.equal(state.activeIndex,1);
  focused=false;state.document.activeElement=other;
  await api.restorePostFocus(current,origin);assert.equal(focused,false);
});

test('翻页期间连按只请求一次，关闭详情后迟到结果不切图',async()=>{
  const view=viewer(),s=view.state;
  let resolve,calls=0;s.onboundary=()=>{calls++;return new Promise(done=>{resolve=done;});};
  view.move(1);view.move(1);assert.equal(calls,1);assert.equal(s.boundaryBusy,true);
  s.previewClosed=true;resolve(post(1));await Promise.resolve();await Promise.resolve();
  assert.equal(s.index,1);assert.equal(s.boundaryBusy,false);
});

test('方向键及A/D切图，S与向下键共用三星动作；组合键不触发评分或下载',async()=>{
  const view=viewer(),s=view.state;
  view.navigate(key('a'));assert.equal(s.index,0);
  view.navigate(key('D'));assert.equal(s.index,1);
  view.navigate(key('ArrowLeft'));assert.equal(s.index,0);
  view.navigate(key('ArrowRight'));assert.equal(s.index,1);
  view.navigate(key('s'));assert.equal(s.rating,3);assert.equal(s.rates,1);
  for(const extra of [{repeat:true},{ctrlKey:true},{metaKey:true},{altKey:true},{shiftKey:true},{isComposing:true},{defaultPrevented:true}])view.navigate(key('s',extra));
  assert.equal(s.rates,1);assert.equal(s.saved,undefined);
  view.navigate(key('ArrowDown'));assert.equal(s.rating,3);assert.equal(s.rates,2);
  for(const extra of [{repeat:true},{ctrlKey:true},{metaKey:true},{altKey:true},{isComposing:true},{keyCode:229},{defaultPrevented:true}])view.navigate(key('ArrowDown',extra));
  assert.equal(s.rates,2);
  for(const value of ['s','ArrowDown']) {
    s.closeRequested=true;view.navigate(key(value));assert.equal(s.rates,2);
    s.closeRequested=false;s.boundaryDirection=1;view.navigate(key(value));assert.equal(s.rates,2);
  }
  s.stopDrag=()=>{};s.view={};s.fitted={};s.viewport={};
  s.panBy=(_,delta)=>{s.pan=delta;return {};};
  view.navigate(key('ArrowDown',{shiftKey:true}));assert.deepEqual(s.pan,{x:0,y:-40});assert.equal(s.rates,2);
});

test('输入区域和其他弹窗不触发切图或评分，待写入时保留延后跨页意图',()=>{
  const view=viewer(),s=view.state;
  for(const nested of [false,true]){
    const target=new s.Element();target.closest=selector=>selector==='dialog'?(nested?{}:s.dialog):{};
    view.navigate(key('a',{target}));view.navigate(key('s',{target}));view.navigate(key('ArrowDown',{target}));
    assert.equal(s.index,1);assert.equal(s.rates,undefined);
  }
  s.pendingWrites=1;s.favoriteBusy=true;view.move(1);assert.equal(s.pendingIndex,2);assert.equal(s.index,1);
  view.remapIndex(3);assert.equal(s.pendingIndex,4);assert.equal(s.index,3);
});

test('慢历史写入不阻塞翻图，慢收藏写入最多保留一步目标',()=>{
  const view=viewer(),s=view.state;
  s.posts.push(post(3),post(4),post(5));
  s.pendingWrites=1;
  view.move(1);assert.equal(s.index,2);
  s.favoriteBusy=true;
  for(let i=0;i<20;i++)view.move(1);
  assert.equal(s.index,2);assert.equal(s.pendingIndex,3);
  view.move(-1);assert.equal(s.pendingIndex,1);
});

test('恢复后丢弃过期按键，长按限速而新按键即时响应',()=>{
  const view=viewer(),s=view.state;
  view.navigate(key('a',{timeStamp:performance.now()-1000}));assert.equal(s.index,1);
  view.navigate(key('a',{timeStamp:performance.now()}));assert.equal(s.index,0);
  view.navigate(key('d',{repeat:true,timeStamp:performance.now()}));assert.equal(s.index,0);
  view.navigate(key('d',{timeStamp:performance.now()}));assert.equal(s.index,1);
  s.lastNavigationAt=performance.now()-200;
  view.navigate(key('a',{repeat:true,timeStamp:performance.now()}));assert.equal(s.index,0);
});

test('页尾还有一张时后台补足三张，补页期间保持页码、当前图和主网格位置', async () => {
  const view = browsing(), s = view.state, targets = [];
  s.selectedIndex = 0;
  s.invoke = async (_, {spec}) => {
    targets.push(spec.page);
    return response(s, [spec.page + 1], spec.page < 3);
  };
  await view.prefetchViewerPages(s.posts[0]);
  assert.deepEqual(targets, [2, 3]);
  assert.deepEqual(s.posts.map(item => item.postId), [1, 2, 3, 4]);
  assert.equal(s.selectedIndex, 0);
  assert.equal(s.visiblePage, 1);
  assert.equal(s.scrolled, undefined);
});

test('相反方向等待在途补页后请求自己的目标，前向结果不替代后向请求', async () => {
  const view = browsing([{page: 3, posts: [post(5), post(6)]}]), s = view.state;
  const held = Promise.withResolvers(), targets = [];
  s.invoke = async (_, {spec}) => {
    targets.push(spec.page);
    if (spec.page === 4) {
      await held.promise;
      return response(s, [7, 8, 9]);
    }
    return response(s, [3, 4]);
  };
  const prefetch = view.prefetchViewerPages(s.posts[1]);
  s.selectedIndex = 0;
  const previous = view.viewerBoundary(-1);
  assert.deepEqual(targets, [4]);
  held.resolve();
  await prefetch;
  assert.equal((await previous).postId, 4);
  assert.deepEqual(targets, [4, 2]);
});

test('详情关闭或查询换代后，迟到预取不提交列表', async () => {
  for (const replaceQuery of [false, true]) {
    const view = browsing(), s = view.state, held = Promise.withResolvers();
    s.invoke = async () => { await held.promise; return response(s, [3, 4, 5]); };
    const pending = view.prefetchViewerPages(s.posts[1]);
    if (replaceQuery) { ++s.generation; ++s.resourceGeneration; }
    else { ++s.viewerRevision; s.selectedIndex = null; }
    held.resolve();
    await pending;
    assert.deepEqual(s.posts.map(item => item.postId), [1, 2]);
    assert.equal(s.visiblePage, 1);
  }
});

test('边界请求期间反向切图，迟到的前向结果不会拉回当前图', async () => {
  const view = viewer(), s = view.state, held = Promise.withResolvers();
  s.onboundary = () => held.promise;
  view.move(1);
  assert.equal(s.boundaryDirection, 1);
  view.move(-1);
  assert.equal(s.index, 0);
  s.posts.push(post(3));
  held.resolve(post(3));
  await held.promise;
  assert.equal(s.index, 0);
  assert.equal(s.boundaryDirection, 0);
});

test('关闭并立即重开时，同一目标不复用已关闭详情的请求', async () => {
  const view = browsing(), s = view.state, held = Promise.withResolvers();
  let calls = 0;
  s.invoke = async () => {
    if (++calls === 1) {
      await held.promise;
      return response(s, [7, 8, 9]);
    }
    return response(s, [3, 4, 5]);
  };
  const closed = view.prefetchViewerPages(s.posts[1]);
  ++s.viewerRevision;
  s.viewerPrefetchAttempts.clear();
  const reopened = view.viewerBoundary(1);
  held.resolve();
  await closed;
  assert.equal((await reopened).postId, 3);
  assert.equal(calls, 2);
  assert.equal(s.selectedIndex, 1);
});

test('F 键在详情中切换本地收藏，重复按键、组合键、输入法及忙碌态安全忽略', () => {
  const view = viewer(), s = view.state;
  s.favorites = 0;
  s.toggleFavorite = () => { s.favorites += 1; };
  view.navigate(key('f'));
  assert.equal(s.favorites, 1);
  view.navigate(key('F'));
  assert.equal(s.favorites, 2);
  for (const extra of [{ repeat: true }, { ctrlKey: true }, { metaKey: true }, { altKey: true }, { shiftKey: true }, { isComposing: true }, { keyCode: 229 }, { defaultPrevented: true }]) {
    view.navigate(key('f', extra));
  }
  assert.equal(s.favorites, 2);
  s.closeRequested = true;
  view.navigate(key('f'));
  assert.equal(s.favorites, 2);
  s.closeRequested = false;
  s.boundaryDirection = 1;
  view.navigate(key('f'));
  assert.equal(s.favorites, 2);
});

test('/ 与 Ctrl+K 快捷键聚焦并全选搜索框，输入控件内 / 让行而浮层打开时全部让行', () => {
  const focused = [];
  let openSurface = null;
  class FakeElement {
    constructor(editable = false) { this.editable = editable; this.isContentEditable = false; }
    closest() { return this.editable ? this : null; }
  }
  const document = {
    querySelector: selectors => selectors.split(',').some(selector => selector.trim() === openSurface) ? {} : null,
  };
  const { navigationKey } = bind({
    document,
    Element: FakeElement,
    navigateHistory: () => {},
    tagSearch: { focusInput: select => focused.push(select) },
  }, '../src/App.svelte', ['navigationKey']);

  const plainSlash = key('/', { target: new FakeElement(false) });
  navigationKey(plainSlash);
  assert.equal(plainSlash.prevented, true);
  assert.deepEqual(focused, [true]);

  // 输入框内按 / 不拦截，但 Ctrl+K / Meta+K 仍聚焦搜索框。
  const inputSlash = key('/', { target: new FakeElement(true) });
  navigationKey(inputSlash);
  assert.equal(inputSlash.prevented, undefined);
  assert.deepEqual(focused, [true]);

  const ctrlK = key('k', { ctrlKey: true, target: new FakeElement(true) });
  navigationKey(ctrlK);
  assert.equal(ctrlK.prevented, true);
  assert.deepEqual(focused, [true, true]);

  const metaK = key('K', { metaKey: true, target: new FakeElement(false) });
  navigationKey(metaK);
  assert.equal(metaK.prevented, true);
  assert.deepEqual(focused, [true, true, true]);

  // 模态弹窗或 popover 打开时全部让行。
  openSurface = 'dialog[open]';
  const blockedSlash = key('/', { target: new FakeElement(false) });
  const blockedCtrlK = key('k', { ctrlKey: true, target: new FakeElement(false) });
  navigationKey(blockedSlash);
  navigationKey(blockedCtrlK);
  assert.equal(blockedSlash.prevented, undefined);
  assert.equal(blockedCtrlK.prevented, undefined);
  assert.deepEqual(focused, [true, true, true]);
});
