// 只编排普通worker读取，不实现HTTP／数据库／正文解析；临时数据由诊断入口管理。
function queryCases() {
  const date={year:2026,month:10,day:1};
  return [
    ...['day','week','month','year'].map(period=>[`ranked_${period}`,{
      sort:'score',discovery:{kind:'rankedPeriod',period,date}}]),
    ['combined_ranges',{tags:['landscape'],excludedTags:['comic'],
      width:{min:800,max:4000},height:{min:600,max:4000},
      aspectRatio:{min:0.5,max:2},aggregateScore:{min:1,max:1000},
      dateRange:{min:date,max:{year:2026,month:10,day:31}}}],
    ['latest_ascending',{sort:'latest',direction:'asc'}],
    ['random',{sort:'random'}],
  ];
}
async function probe(worker,{uploaderApi=false,tagApi=false,queries=false}={}) {
  const report={passed:false,steps:[],identityVerified:false};
  const spec={site:'konachan',rating:'safe',page:1,limit:2};
  const check=value=>{if(!value)throw {code:'contract'};};
  async function step(name,command,args,validate) {
    const started=Date.now();
    try { const result=(await worker.request(command,args)).result;validate(result);
      report.steps.push({name,kind:'ready',elapsedMs:Date.now()-started});return result;
    } catch(error) {
      const kinds=new Set(['contract','contract_changed','network','challenge','access_restricted','unexpected_response','rate_limited',
        'load_timeout','response_too_large','tag_contract','order_contract','query_unverified','api_unavailable','post_unavailable',
        'api_contract_pending','uploader_unavailable','invalid_input','busy','cancelled',
        'date_contract','aspect_contract','dimensions_contract','score_contract','ranking_contract','popular_contract']);
      const tagReasons={'精确标签查询未返回记录':'empty_exact_result','精确标签查询返回了其他名称':'nonmatching_exact_result'};
      const reason=error?.code==='tag_contract' && Object.hasOwn(tagReasons,error?.message ?? '') ? tagReasons[error.message] : undefined;
      report.steps.push({name,kind:kinds.has(error?.code)?error.code:'probe_failed',...(reason?{reason}:{}),elapsedMs:Date.now()-started});throw error;
    }
  }
  const page=value=>{check(value?.connection==='api'&&value.fallbackReason===null&&Array.isArray(value.posts)&&value.posts.length>0&&value.posts.length<=2);
    check(value.posts.every(post=>post.site==='konachan'&&post.contentRating==='safe'&&Number.isSafeInteger(post.postId)&&post.postId>0));};
  let reopened;
  try {
    const first=await step('safe_page_1','list_posts',{spec,mode:'live',connection:'api',generation:1},page);
    const second=await step('safe_page_2','list_posts',{spec:{...spec,page:2},mode:'live',connection:'api',generation:2},value=>{
      page(value);check(!value.posts.some(post=>first.posts.some(previous=>previous.postId===post.postId)));});
    report.pages=[first.posts.length,second.posts.length];
    const suggestions=await step('tag_prefix','suggest_tags',{query:{site:'konachan',prefix:'ta',mode:'live',connection:'api',generation:1}},value=>{
      check(value?.connection==='api'&&value.fallbackReason===null&&Array.isArray(value.items)&&value.items.length>0&&value.items.length<=8);
      check(value.items.every(item=>typeof item.name==='string'&&item.name.startsWith('ta')));
    });
    report.suggestions=suggestions.items.length;
    reopened=await step('detail_by_id','reopen_saved_post',{key:{site:'konachan',postId:first.posts[0].postId},mode:'live',connection:'api',generation:1},value=>{
      check(value?.connection==='api'&&value.fallbackReason===null&&value.post?.site==='konachan'&&value.post.postId===first.posts[0].postId);
    });
    if(tagApi)await step('exact_tag','probe_session_tag',{site:'konachan',name:suggestions.items[0].name},value=>{
      check(value?.site==='konachan'&&value.matched===true&&value.identityVerified===false
        && Number.isInteger(value.tagType)&&value.tagType>=0&&value.tagType<=0xffffffff
        && value.tagType===suggestions.items[0].tagType);
    });
    if(uploaderApi)await step('public_uploader','probe_session_uploader',{site:'konachan',name:first.posts[0].uploader},value=>{
      check(value?.site==='konachan'&&value.matched===true&&value.identityVerified===false);
    });
    if(queries) {
      report.queryCoverage={completed:0,empty:[]};
      for(const [name,patch] of queryCases()) {
        const result=await step(name,'list_posts',{spec:{...spec,...patch},mode:'live',connection:'api',
          generation:3+report.queryCoverage.completed},value=>{
          check(value?.connection==='api'&&value.fallbackReason===null&&Array.isArray(value.posts)&&value.posts.length<=spec.limit);
          check(value.posts.every(post=>post.site==='konachan'&&post.contentRating==='safe'&&Number.isSafeInteger(post.postId)&&post.postId>0));
          check(new Set(value.posts.map(post=>post.postId)).size===value.posts.length);
          if(name==='random')check(value.hasNext===false);
        });
        report.queryCoverage.completed++;
        if(result.posts.length===0)report.queryCoverage.empty.push(name);
      }
    }
    report.passed=true;
  } catch { /* 首个失败即停止，不回退网页或请求其他样本。 */ }
  finally {if(reopened?.post?.previewToken)await worker.request('release_saved_post',{token:reopened.post.previewToken}).catch(()=>{});}
  return report;
}
module.exports={probe,queryCases};
