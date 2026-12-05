export const normalize = x => String(x || '').normalize('NFKC').toLowerCase().trim().replace(/\s+/g, ' ');
const simple = x => normalize(x).replace(/[^\p{L}\p{N}]/gu, '');
const legalSuffix = /[\s,.()-]+(?:s[.\s]*a[.\s]*e\.?|s[.\s]*(?:a[.\s]*)?r[.\s]*l\.?|l[.\s]*l[.\s]*c\.?|ltd\.?|limited|inc\.?|corp\.?|gmbh|plc|pvt\.?|pty\.?)\s*\)?\.?$/iu;
function withoutSuffix(name) {
  let current=normalize(name), next;
  do { next=current.replace(legalSuffix,'').replace(/[\s(,.-]+$/u,''); if(next===current)return next; current=next; } while(current);
  return current;
}
const host = v => { try { return new URL(/^[a-z]+:\/\//i.test(v) ? v : `https://${v}`).hostname.replace(/^www\./,'').toLowerCase(); } catch { return ''; } };
const nameVariants=v=>[...new Set(String(v||'').split(/[|｜]/).map(s=>s.trim()).filter(Boolean))].slice(0,3);
const exactName=(name,label)=>{
  if(/[|｜]/.test(name))return nameVariants(name).some(v=>exactName(v,label));
  const key=simple(name), base=simple(withoutSuffix(name));
  return !!key&&(simple(label)===key || (base.length>=6&&simple(withoutSuffix(label))===base));
};
const nameWords=v=>normalize(v).replace(/[^\p{L}\p{N}]+/gu,' ').trim();
function relatedName(name,label){
  if(/[|｜]/.test(name))return nameVariants(name).some(v=>relatedName(v,label));
  if(exactName(name,label))return true;
  const a=nameWords(withoutSuffix(name)),b=nameWords(withoutSuffix(label));
  return a.length>=6&&b.length>=6&&(a.startsWith(b+' ')||b.startsWith(a+' '));
}
const generic=new Set('air and cargo co company customs freight forwarding for global group international logistics services shipping transport transportation the world'.split(' '));
const tokens=v=>nameWords(withoutSuffix(v)).split(' ').filter(Boolean);
const distinctive=v=>tokens(v).filter(w=>w.length>=3&&!generic.has(w));
function closeWord(a,b){
  if(a===b)return true;
  if(Math.min(a.length,b.length)<5||Math.abs(a.length-b.length)>1)return false;
  if(a.length>b.length)[a,b]=[b,a];
  let i=0,j=0,diff=0;
  while(i<a.length&&j<b.length){
    if(a[i]===b[j]){i++;j++;continue;}
    if(++diff>1)return false;
    if(a.length===b.length)i++;
    j++;
  }
  return diff+b.length-j<=1;
}
export function fuzzyName(name,label){
  if(/[|｜]/.test(name))return nameVariants(name).some(v=>fuzzyName(v,label));
  if(relatedName(name,label))return true;
  const a=tokens(name), b=tokens(label), main=distinctive(name), other=distinctive(label);
  if(!main.length||!other.length)return false;
  return main.filter(x=>other.some(y=>closeWord(x,y))).length>=Math.ceil(main.length/2)
    &&a.filter(x=>b.some(y=>closeWord(x,y))).length>=Math.min(a.length,2);
}
export function fuzzyTerms(name,already=[]){
  const words=(nameVariants(name)[0]||'').replace(/\([^)]*\)/g,' ').replace(legalSuffix,'').match(/[\p{L}\p{N}]+/gu)||[];
  const unique=words.filter(w=>w.length>=3&&!generic.has(normalize(w)));
  const base=words.join(' '), key=unique[0];
  return [...new Set([base,words.length>=3?words.slice(0,2).join(' '):'',unique.length>=2?unique.slice(0,2).join(' '):'',key?.length>=4?key:''])]
    .filter(term=>term&&!already.some(v=>normalize(v)===normalize(term))).slice(0,2);
}
// WCA displays both "City - Company (City, Head Office)" and "City - Company (Head Office)".
const wcaOfficeLabel = /^(.+?)\s+\((?:([^()]+?),\s*)?(?:head|branch|regional|representative)\s+office\)\s*(?:,\s*[^()]+)?$/iu;
const citySeparator = /\s+[-–—]\s+/u;
export function wcaCompanyName(label){
  const raw = String(label || '').trim();
  const office = raw.match(wcaOfficeLabel);
  if (!office) return raw;
  const [, name, city] = office;
  const [prefix, ...rest] = name.split(citySeparator);
  return city && rest.length && simple(prefix) === simple(city) ? rest.join(' - ') : name;
}
const companyName=(name,source)=>source==='WCA'?wcaCompanyName(name):name;
function labels(candidate, source){
  const names = [candidate.name, ...(candidate.aliases || [])];
  if (source !== 'WCA') return names;
  return names.flatMap(label => {
    const name = wcaCompanyName(label);
    const office = String(label || '').trim().match(wcaOfficeLabel);
    if (!office || office[2]) return [name];
    // The list does not confirm the city in this format. Test both readings;
    // the detail must still confirm the company name or corroborating evidence.
    const separator = name.match(citySeparator);
    return separator ? [name, name.slice(separator.index + separator[0].length)] : [name];
  });
}
export const relatedCandidate=(name,candidate,source)=>labels(candidate,source).some(label=>relatedName(name,label));
export const fuzzyCandidate=(name,candidate,source)=>labels(candidate,source).some(label=>fuzzyName(name,label));
// Contact evidence stays inside the extension and is not copied into the profile.
function emailValues(values){
  return values.flatMap(v=>normalize(v).match(/[\w.!#$%&'*+/=?^\x60{|}~-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)+/g)||[]);
}
function phoneValues(values){
  return values.flatMap(v=>String(v||'').normalize('NFKC').split(/[\n;,\/|，；、]+/u).flatMap(part=>{
    const raw=part.replace(/(?:\bext\.?|\bx|分机)\s*\d+\s*$/i,'').trim();
    if(!/^(?:tel:)?\s*\+?[\d .()\-–]+$/i.test(raw))return [];
    const international=/^(?:tel:)?\s*(?:\+|00)/i.test(raw);
    const bare=raw.replace(/\D/g,'');
    const digits=/^(?:tel:)?\s*00/i.test(raw)?bare.slice(2):bare;
    return digits.length>=7&&digits.length<=15?[{digits,international}]:[];
  }));
}
export function hasContacts(contacts){
  return !!(emailValues(contacts?.emails||[]).length||phoneValues(contacts?.phones||[]).length);
}
export function matchingContact(left,right){
  const emails=new Set(emailValues(left?.emails||[]));
  if(emailValues(right?.emails||[]).some(v=>emails.has(v)))return '邮箱';
  const linked=(a,b)=>{
    if(a.digits===b.digits)return true;
    if(!a.international||b.international)return false;
    const local=b.digits.replace(/^0/,''), prefix=a.digits.slice(0,a.digits.length-local.length);
    return local.length>=9&&/^[1-9]\d{0,2}$/.test(prefix)&&a.digits===prefix+local;
  };
  const phone=phoneValues(right?.phones||[]);
  return phoneValues(left?.phones||[]).some(a=>phone.some(b=>linked(a,b)||linked(b,a)))?'电话':'';
}
export function verifyContactProfile(task,candidate,page,expectedId='',fuzzy=false){
  const matches=fuzzy?fuzzyName:relatedName;
  const candidateLabels=labels(candidate,task.source);
  if(!page?.actualName||!candidateLabels.some(label=>matches(task.name,label)))return '';
  const actual=companyName(page.actualName,task.source);
  const translated=task.source==='JC'&&!page.risk&&/\p{Script=Han}/u.test(actual)!==/\p{Script=Han}/u.test(candidate.name);
  if(!translated&&(!matches(task.name,actual)||!candidateLabels.some(label=>matches(label,actual))))return '';
  const detailId = numericId(page.memberId);
  if (expectedId && detailId !== expectedId) return '';
  const contact = matchingContact(task.contacts, page.contacts);
  if (contact || (!fuzzy && task.source !== 'WCA')) return contact;
  if (detailId && lookupIds(task).includes(detailId)) return '会员号';
  const sites=(task.websites||[]).map(host).filter(Boolean);
  return (page.websites||[]).map(host).some(site=>site&&sites.includes(site))?'官网':'';
}
const numericId=v=>normalize(v).replace(/\.0+$/,'');
function memberIds(task) {
  return (task.memberIds || [])
    .flatMap(value => String(value ?? '').split(/[|｜]/u))
    .map(numericId)
    .filter(Boolean);
}
export const lookupIds = task => [...new Set(memberIds(task).filter(id => /^\d{4,12}$/.test(id)))].slice(0, 3);
export const jcMemberIds=lookupIds;
export function verifyProfile(task,candidate,page,expectedId=''){
  if(!page?.profile)return false;
  const actual=page.actualName||'';
  if(task.source==='WCA'){
    const name=wcaCompanyName(actual), candidateLabels=labels(candidate,'WCA');
    if(!name||!candidateLabels.some(label=>relatedName(label,name)))return false;
    if(expectedId)return !!verifyContactProfile(task,candidate,page,expectedId,true);
    return candidateLabels.some(label=>exactName(task.name,label))&&exactName(task.name,name)
      || !!verifyContactProfile(task,candidate,page);
  }
  if(page.risk&&(!actual||!relatedName(task.name,actual)||!relatedCandidate(task.name,candidate)))return false;
  const differentLanguage=task.source==='JC'&&/\p{Script=Han}/u.test(actual)!==/\p{Script=Han}/u.test(candidate.name);
  if(actual&&!differentLanguage&&!relatedName(candidate.name,actual))return false;

  const ids=jcMemberIds(task), id=numericId(page.memberId);
  if(page.nonMember){
    if(id&&ids.length&&!ids.includes(id))return false;
    // Membership is separate from identity. For a public non-member page require
    // a matching name on the detail itself or a corroborating member ID.
    return (!!actual&&!differentLanguage&&exactName(task.name,actual)&&relatedCandidate(task.name,candidate))
      || (!!id&&ids.includes(id)&&(!expectedId||id===expectedId)&&relatedCandidate(task.name,candidate));
  }
  if(expectedId)return id===expectedId&&relatedCandidate(task.name,candidate)&&(differentLanguage||!actual||relatedName(task.name,actual));
  if(id&&ids.length&&!ids.includes(id))return false;
  return labels(candidate).some(label=>exactName(task.name,label)) || (!!id&&ids.includes(id)&&relatedCandidate(task.name,candidate)&&(differentLanguage||!actual||relatedName(task.name,actual)));
}
export function choose(task, candidates) {
  const values = [...new Map(candidates.map(x=>[x.url,x])).values()];
  const ids = new Set(memberIds(task));
  const sites = new Set((task.websites||[]).map(host).filter(Boolean));
  const named=values.filter(x=>labels(x,task.source).some(label=>exactName(task.name,label)));
  const similar=values.filter(x=>relatedCandidate(task.name,x,task.source));
  const numbered=similar.filter(v=>ids.has(numericId(v.memberId)));
  if(numbered.length===1)return {match:numbered[0]};
  if(numbered.length>1)return {review:true};
  const tagged=similar.filter(v=>v.website&&sites.has(host(v.website)));
  if(tagged.length===1)return {match:tagged[0]};
  if(tagged.length>1||named.length>1)return {review:true};
  if(named.length===1)return {match:named[0]};
  return similar.length ? {review:true} : {};
}
export function searchTerms(name){
  const variants=nameVariants(name);
  if(variants.length>1)return [...new Set([...variants,...variants.flatMap(searchTerms)])].slice(0,4);
  const original=(variants[0]||'').replace(/\s+/g,' ');
  const clean=original.replace(legalSuffix,'').replace(/[\s(,.-]+$/u,'');
  const words=clean.match(/[\p{L}\p{N}]+/gu)||[];
  const shorter=clean!==original?clean:words.length>=4?words.slice(0,3).join(' '):'';
  return [original,...(shorter.length>=6&&normalize(shorter)!==normalize(original)?[shorter]:[])];
}
export const WCA_SITES = ['wcaworld.com', 'elitegln.com', 'globalaffinityalliance.com'];
export function searchUrl(source,term,key='compname') {
  if(source==='JC')return 'https://www.jctrans.com/en/company/'+(term?`?${key}=${encodeURIComponent(term)}`:'');
  return 'https://www.wcaworld.com/Directory';
}
// JCtrans CompanySearch: use the directory's mounted form so it issues its own lookup.
// Chrome serializes this function; all browser dependencies must be inside it.
export async function submitJc(term,key){
  const visible=n=>!!n?.getClientRects().length;
  const text=n=>(n?.innerText||n?.getAttribute('aria-label')||'').trim();
  const match=key==='memberid'?/(?:member(?:ship)?\s*(?:id|no\.?|number)|会员\s*(?:ID|编号))/iu:/(?:company\s*name|company name|公司[名名称]+)/iu;
  const directory=document.querySelector('.membership-list-wrap')||document.querySelector('.membership-list-content')?.parentElement||document;
  const box=[...directory.querySelectorAll('.company-search')].find(n=>visible(n.querySelector('.company-search-right-search'))&&n.querySelector('.company-search-left-content'))
    || [...document.querySelectorAll('.company-search')].find(n=>visible(n.querySelector('.company-search-right-search'))&&n.querySelector('.company-search-left-content'));
  if(!box)return false;
  const input=[...box.querySelectorAll('.company-search-left-content input')].find(n=>visible(n)&&match.test(n.placeholder||n.getAttribute('aria-label')||''));
  const search=box.querySelector('.company-search-right-search');
  if(input&&!input.disabled&&!input.readOnly&&visible(search)){
    input.value=term;
    input.dispatchEvent(new Event('input',{bubbles:true}));
    input.dispatchEvent(new Event('change',{bubbles:true}));
    await Promise.resolve();
    if(!visible(search))return false;
    search.click();
    return true;
  }
  const combo=box.querySelector('.company-search-left-select [role=combobox]');
  if(!visible(combo))return false;
  const popup=document.getElementById(combo.getAttribute('aria-controls')||'');
  const options=[...(popup?.querySelectorAll('[role=option], .el-select-dropdown__item')||[]),...document.querySelectorAll('.company-search-type [role=option], .company-search-type .el-select-dropdown__item')];
  const option=options.find(n=>visible(n)&&n.getAttribute('aria-disabled')!=='true'&&match.test(text(n)));
  if(option)option.click();
  else if(combo.getAttribute('aria-expanded')!=='true')(combo.closest('.el-select__wrapper')||combo).click();
  return false;
}
// Executed by Chrome on the directory page. Submit the visible form in the user's session.
export function submitWca(name,diagnose=false,key='compname'){
  const fail=(reason,formUrl)=>diagnose?{diagnostic:reason,formUrl}:false;
  // Wait for the page's DOM setup, but do not wait for images or other assets.
  const navigation = performance.getEntriesByType('navigation')[0];
  if (document.readyState === 'loading' || (document.readyState === 'interactive' && navigation?.domContentLoadedEventEnd === 0)) {
    return fail('WCA 搜索页面仍在初始化');
  }
  const visible = node => !!node?.getClientRects().length;
  const form=document.querySelector('#directory-search')||document.querySelector('form:has(select[name="searchby"]):has(input[name="keyword"])');
  if(!form)return fail('未找到 WCA 搜索表单');
  const by=form.querySelector('#searchby')||form.querySelector('select[name="searchby"]');
  const input=()=>form.querySelector('#keyword')||form.querySelector('input[name="keyword"]');
  if(!visible(by)||by.disabled)return fail('WCA 搜索方式选择器未就绪');
  const method=key==='memberid'?'ID':'CompanyName';
  if(by.value!==method){
    by.value=method;
    by.dispatchEvent(new Event('change',{bubbles:true}));
  }
  if(by.value!==method)return fail('WCA 未提供所需的搜索选项');
  const keyword=input(),submit=form.querySelector('#btn_search')||form.querySelector('button[type="submit"], input[type="submit"]');
  if(!visible(keyword)||keyword.disabled||keyword.readOnly)return fail('WCA 搜索输入框未就绪');
  if(!visible(submit)||submit.disabled)return fail('WCA 搜索按钮未就绪');
  keyword.value=name;
  keyword.dispatchEvent(new Event('input',{bubbles:true}));
  keyword.dispatchEvent(new Event('change',{bubbles:true}));
  // Capture exactly what the site's GET form would send. Do not choose filters.
  let formUrl;
  try{
    const verb=submit.getAttribute('formmethod')||form.method;
    if(verb.toLowerCase()==='get'){
      const u=new URL(submit.getAttribute('formaction')||form.action,location.href);
      u.search=new URLSearchParams(new FormData(form,submit)).toString();
      formUrl=u.href;
    }
  }catch{}
  try{submit.click();}catch{return fail('未能点击 WCA 搜索按钮',formUrl);}
  return diagnose?{submitted:true,formUrl}:true;
}
// These functions are injected into a page; they cannot use variables from this module.
export function pageGate(source,allowRisk=false){
  const path=location.pathname, title=document.title||'';
  const visible=n=>!!n?.getClientRects().length;
  const text=n=>n?.innerText?.trim()||'';
  if(/\/(?:login|sign[-_]?in)(?:[/?#]|$)/i.test(path)||[...document.querySelectorAll('input[type=password]:not([hidden])')].some(visible))return {status:'pause',note:'请在当前 Chrome 用户登录后继续。'};
  const notices=[...document.querySelectorAll('dialog[open],[role=alertdialog],.el-overlay,.modal.show,.el-message--error')].filter(visible).map(text);
  const body=text(document.body);
  if(source==='WCA'&&/\b(?:access (?:has been|is) restricted due to exceeding the limit|too many requests|rate limit(?:ed| exceeded)?)\b/i.test([title,body,...notices].join(' ').replace(/\s+/g,' '))){
    return {status:'pause',note:'WCA 提示访问次数已达上限。等限制解除后，在同一 Chrome 用户中确认能搜索并打开公司详情，再继续处理。'};
  }
  const message=[title,body.slice(0,240),...notices].join('\n');
  if(/captcha|just a moment|verify (?:that )?you are human|access denied|too many requests|rate limit(?:ed| exceeded)?|service unavailable|bad gateway|gateway time.?out|proxy error|安全验证|请求过于频繁|服务暂不可用/i.test(message))return {status:'pause',note:'站点要求验证或限制访问，请在 Chrome 中处理后继续。'};
  if(notices.some(v=>/请先登录|登录后查看|(?:please |must )?(?:log|sign) in to (?:view|search|continue)|权限不足|无权访问|not (?:authorized|permitted) to (?:view|search)|upgrade (?:your )?membership to (?:view|search)/i.test(v)))return {status:'pause',note:'站点要求登录或当前账号没有查询权限，请在 Chrome 中确认。'};
  if(!allowRisk&&source==='JC'&&/\/(?:risk(?:protection|[-_]protection)?|risks?|freight-?risk|blacklist|company-?risk|membership-?tools(?:-?list)?)(?:\/|$)/i.test(path))return {status:'restricted',note:'JCtrans 将本次查询转到公司风险提示页；这家公司需单独核对。'};
  return '';
}
export function listPage(source,wcaSites=WCA_SITES) {
  const text=n=>n?.innerText?.trim()||n?.textContent?.trim()||'';
  const visible=n=>!!n?.getClientRects().length;
  const wca=source==='WCA';
  const roots=wca?[...document.querySelectorAll('#auto_result, #autoresult')]:[...document.querySelectorAll('.membership-list-content-center-data, .membership-list-content-center-list')];
  if(!wca&&!roots.length){const fallback=document.querySelector('.membership-list-content-center-data')||document.querySelector('.membership-list-content')||document.querySelector('main:has(.mem-card)');if(fallback)roots.push(fallback);}
  const loading=wca?visible(document.querySelector('#spinner')):roots.some(r=>visible(r.querySelector('.el-skeleton.is-animated, .el-loading-mask')))||(!roots.some(visible)&&visible(document.querySelector('main .el-skeleton.is-animated')));
  const result=new Map();
  let external=0;
  for(const root of roots){
    if(!visible(root))continue;
    for(const a of root.querySelectorAll('a[href]')){
      if(!visible(a))continue;
      let u;
      try {u=new URL(a.href);}catch{continue;}
      if(wca&&u.protocol==='https:'&&/^\/directory\/members\/\d+\/?$/i.test(u.pathname)&&!wcaSites.some(s=>u.hostname===s||u.hostname.endsWith('.'+s)))external++;
      if(u.protocol!=='https:' || !(wca?wcaSites.some(s=>u.hostname===s||u.hostname.endsWith('.'+s))&&/^\/directory\/members\/\d+\/?$/i.test(u.pathname):/(^|\.)jctrans\.com$/i.test(u.hostname)&&/^\/(?:[a-z-]+\/)?company\/[a-z0-9]{4,}(?:\/|$)/i.test(u.pathname)))continue;
      const region=a.closest(wca?'.directory_search_entry, .entry, .directory_entry, .member-row, .member-card, article, tr, .company':'article.mem-card, .mem-card, article, [class*="company-card"], tr')||a.parentElement;
      const label=region?.querySelector(wca?'.directoyname, .company_name, .company-name, .companyName, .member-name, h2, h3, h4':'.mem-card__name, .membership-list-font-bold, [class*="companyName"], [class*="company-name"], h2, h3, h4');
      const ownLabel=wca?label?.querySelector?.('a[href*="/directory/members/" i]'):null;
      if(ownLabel&&a!==ownLabel)continue;
      const name=[ownLabel?text(ownLabel):text(label),text(a),a.title,a.querySelector('img[alt]')?.alt].map(s=>(s||'').split('\n')[0].replace(/^\[ID:\s*\d+\]\s*/i,'').trim()).find(s=>s.length>1&&s.length<260&&!/^(?:(?:view|more|visit)\b|details?$|profile$|详情|联系)/i.test(s));
      if(!name)continue;
      const id=wca?u.pathname.match(/\/members\/(\d+)/i)[1]:text(region).match(/(?:\bmember(?:ship)?\s*(?:id|no\.?|number)|会员\s*(?:ID|编号))\s*[:：#]?\s*(\d+)\b/i)?.[1]||'';
      const website=[...(region?.querySelectorAll('a[href]')||[])].find(el=>{
        const caption=text(el);
        return (/^https?:\/\/|^www\./i.test(caption)||/^(?:company )?web ?site$|^官网$/i.test(caption))&&/^https?:/.test(el.href)&&!/(?:jctrans|wcaworld|elitegln|globalaffinityalliance|linkedin|facebook)\./i.test(el.href);
      })?.href||'';
      // The last segment is the stable company identifier, unlike a country/name label.
      const uid=wca?'':u.pathname.match(/\/company\/([a-z0-9]{4,})(?:\/|$)/i)?.[1]||'';
      if(!wca)u.search='';
      u.hash='';u.pathname=u.pathname.replace(/\/+$/,'');
      const key=wca?`${u.origin}/${id}`:u.href;
      if(!result.has(key))result.set(key,{url:wca?a.href:u.href+'/',name,memberId:id,website,uid});
    }
  }
  if(wca&&!result.size&&!external&&roots.some(root=>[...root.querySelectorAll('a[href*="/Account/Login" i]')].some(a=>visible(a)&&/sign in|log in|登录/i.test(text(a)))))return {blocked:'WCA 名录要求登录，请在当前 Chrome 用户登录后继续。'};
  const empty=!loading&&!result.size&&!external&&roots.some(root=>visible(root)&&(wca?/\b(?:members|companies|records|results) not found\b|\bno (?:matching )?(?:members|companies|records|results)(?: (?:were )?found)?\b|\b0 results\b|没有找到|暂无结果/i.test(text(root)):visible(root.querySelector('.membership-list-content-center-no-data'))||visible(root.querySelector('img[alt="company_list_no_data_bg"]'))||/未搜索到|未找到相关公司|no matching compan|no (?:results|companies|members) found|暂无(?:公司|搜索结果)/i.test(text(root))));
  const more=[...document.querySelectorAll('.loadmore:not([style*="display: none"]), .el-pagination .btn-next:not([disabled]), .pagination li.active + li:not(.disabled) a, a[rel=next]')].some(visible);
  return {result:[...result.values()],empty,external,more,loading,hasList:roots.some(visible),url:location.href};
}
export function profilePage(source,candidate){
  const t=(n)=>n?.innerText?.trim()||n?.textContent?.trim()||'';
  const visible=n=>!!n && (typeof n.getClientRects!=='function'||n.getClientRects().length>0);
  const clean=(v)=>v.replace(/[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}/g,'').trim();
  const main=source==='JC'?(document.querySelector('.shopLayout')||document.querySelector('.shopHome')||document.querySelector('main')||document.body):document.querySelector('#profilepage, #member_profile, .member_profile, main, .body-content')||document.body;
  if(!main)return {empty:true};
  const byHeading=(r)=>{
    for(const n of main.querySelectorAll('h1,h2,h3,h4,h5,strong,legend,[role=heading],.panel-heading,.profile_headline')){
      if(!r.test(t(n)))continue;
      let base=n;
      for(let i=0;i<3&&base;i++,base=base.parentElement){
        const s=base.nextElementSibling;
        if(!s|| s.matches('footer,nav,header,script,style,h1,h2,h3,h4,h5')||s.querySelector('h2,h3,h4')&&t(s).length>4200)continue;
        const v=clean(t(s));if(v.length>=3&&v.length<=8500)return v.slice(0,4200);
      }
    }
    return '';
  };
  // The old JC collector validates compUid against the requested detail. Read the
  // same public company fields when the rendered page provides a server payload.
  const uid=source==='JC'?location.pathname.match(/\/company\/([a-z0-9]{4,})(?:\/|$)/i)?.[1]||'':'';
  let company;
  if(uid){
    const payload=document.querySelector('script#__NUXT_DATA__[type="application/json"]')?.textContent;
    if(payload&&payload.length<=2_000_000){
      try{
        const data=JSON.parse(payload), root=data[1], tag=data[root?.pinia];
        const unwrapped=Array.isArray(tag)&&typeof tag[0]==='string'?data[tag[1]]:tag;
        if(unwrapped&&typeof unwrapped==='object'&&!Array.isArray(unwrapped)){
          for(const ref of Object.values(unwrapped)){
            const block=data[ref], row=block&&data[block.shopInfo];
            if(typeof row==='object'&&row&&data[row.compUid]===uid){company={row,data};break;}
          }
        }
      }catch{}
    }
  }
  const field=key=>{const value=company?.data[company.row[key]];return typeof value==='string'?value.trim():typeof value==='number'?String(value):'';};
  const plain=value=>{
    if(!value)return '';
    if(!/[<&]/.test(value))return clean(value);
    const doc=new DOMParser().parseFromString(value,'text/html');
    doc.querySelectorAll('script,style,iframe,object').forEach(n=>n.remove());
    return clean(doc.body.textContent||'');
  };
  if(candidate.uid&&uid&&candidate.uid!==uid)return {empty:true,url:location.href};
  const risk=source==='JC'&&(['1','2'].includes(field('violationStatus'))||/\/(?:risk(?:protection|[-_]protection)?|risks?|freight-?risk|blacklist|company-?risk|membership-?tools(?:-?list)?)(?:\/|$)/i.test(location.pathname)||/\b(?:company risk warning|risk (?:alert|notice|warning)|listed on (?:the )?blacklist)\b|(?:公司|企业)风险提示|风险企业/iu.test(t(main).slice(0,1200)));
  const riskNote='JCtrans 有风险提示；已核对公司身份并读取页面上的公司资料。';
  const nonMember=source==='JC'&&/\b(?:it is not a jctrans member|not (?:a |an )?(?:current )?jctrans member|non[- ]member of jctrans)\b|非\s*JCtrans\s*会员/i.test(t(main));
  const wcaProfile=source==='WCA'?[...main.querySelectorAll('.profile_headline')].find(e=>/^profile\s*[:：]?$/i.test(t(e))):null;
  const wcaHeading = source === 'WCA' ? main.querySelector('.company_name .company') : null;
  const wcaName = source === 'WCA' ? t(wcaHeading) || t(main.querySelector('.member-name, .member_name, h1.company_name, h2.company_name, [itemprop="name"]')) : '';
  const actual=(source==='WCA'?wcaName:t(main.querySelector('.companyProfile h2, .companyProfile h1'))) || (uid&&(field('nameEn')||field('nameCn')||t(document.querySelector('#seo_compname')))) || ((nonMember||risk)?t(main.querySelector('.company-name, .companyName, [itemprop="name"]'))||(nonMember&&!risk?t(main.querySelector('h1')):''):'') || '';
  const memberId=source==='WCA'?location.pathname.match(/\/members\/(\d+)/i)?.[1]||'':(field('memberCode')||t(main).match(/(?:\bmember(?:ship)?\s*(?:id|no\.?|number)|会员\s*(?:ID|编号))\s*[:：#]?\s*(\d+)\b/i)?.[1]||'');
  const publicFacts=v=>clean(v).split('\n').map(s=>s.trim()).filter(s=>s&&!/^(?:it is |this company is )?not (?:a )?jctrans member[.!。]?$/i.test(s)&&!/^非\s*JCtrans\s*会员[.!。]?$/i.test(s)).join('\n');
  let description=clean(t(main.querySelector('#company-description'))).slice(0,4200)||clean(t(wcaProfile?.nextElementSibling)).slice(0,4200)||byHeading(/^(?:公司简介|company (?:profile|introduction|overview)|profile|about (?:us|the company))\s*[:：]?$/i)||clean(t(main.querySelector('.companyProfile [class*="content"],#companyProfile,.company-profile-text,#profileDescription,.member-description'))).slice(0,4200)||plain(field('profile')||field('profileTranslation')||field('description')).slice(0,4200);
  let services=clean([...main.querySelectorAll('.normal-boxShadowService')].map(t).join('\n')).slice(0,2500)||byHeading(/^(?:服务范围|service (?:scope|range|capabilities)|scope of services|services|business scope|service coverage)\s*[:：]?$/i);
  let country=field('countryNameEn')||field('countryNameCn');for(const n of main.querySelectorAll('dt,th,[class*="country"],.location')){const v=t(n);if(/^(country|location|国家|所在国家|所在地)\s*[:：]?$/i.test(v)){country=t(n.nextElementSibling);if(country)break;}}
  if(!country)country=t(main.querySelector('[data-country], .member-country, .company-country')).slice(0,100);
  if(source==='WCA'){
    if(!country){
      const heading=wcaHeading;
      const place=heading?.nextSibling?.nodeType===3?heading.nextSibling.textContent.trim():'';
      if(place.startsWith(','))country=place.slice(1).trim().slice(0,120);
    }
    if(/^(?:please (?:visit|see|peruse|refer to)(?: us at)? (?:our |the )?(?:company )?web ?site|n\/?a|no profile available)[.!。]?$/i.test(description))description='';
  }
  if(nonMember||risk){
    description=publicFacts(description)||publicFacts(t(main.querySelector('[itemprop="description"], .company-introduction, .company-summary'))).slice(0,4200);
    if(risk){
      // A warning or disclaimer is not company business information.
      const facts=v=>v.split('\n').filter(s=>!/risk (?:notice|alert|warning|protection)|blacklist|exercise caution|transactions? at your own risk|(?:风险提示|风险警示|黑名单|谨慎交易)/iu.test(s)).join('\n').trim();
      description=facts(description);services=facts(services);
    }
  }
  const emails=new Set(),phones=new Set();
  const add=(set,value)=>{const v=String(value||'').trim();if(v&&v.length<=320&&set.size<60)set.add(v);};
  for(const a of main.querySelectorAll('a[href^="mailto:" i],a[href^="tel:" i],a[href^="https://wa.me/" i]')){
    if(!visible(a)||a.closest?.('footer,nav,header,.site-footer,.site-header,.alert,.el-overlay,[role=alert]'))continue;
    const href=a.getAttribute('href')||'';
    try{
      if(/^mailto:/i.test(href))add(emails,decodeURIComponent(href.slice(7).split('?')[0]));
      else if(/^tel:/i.test(href))add(phones,decodeURIComponent(href.slice(4)));
      else if(/\/\d{7,15}(?:\?|$)/.test(href))add(phones,'+'+new URL(href).pathname.slice(1));
    }catch{}
  }
  const text=String(main.innerText||'').slice(0,50000);
  for(const m of text.matchAll(/(?:^|\n)\s*(?:e[ -]?mail(?: address)?|邮箱|电子邮件)\s*[:：]?\s*([^\n]{3,240})/gi))if(m[1].includes('@'))add(emails,m[1]);
  for(const m of text.matchAll(/(?:^|\n)\s*(?:tel(?:ephone)?\.?|phone(?: number)?|mobile(?: phone)?|whats\s*app|电话|联系电话|手机)\s*[:：]?\s*(\+?[\d(][^\n]{5,170})/gi))add(phones,m[1]);
  const websites=[];
  for(const a of main.querySelectorAll('a[href^="http" i]')){
    if(!visible(a)||a.closest?.('footer,nav,header,.site-footer,.site-header,.alert'))continue;
    const context=t(a.parentElement), label=t(a);
    if(!/^(?:website|web site|公司网站|网站|官网)\s*[:：]?/iu.test(context)&&!/^https?:\/\/|^www\./i.test(label))continue;
    try{const u=new URL(a.href);if(/^https?:$/.test(u.protocol)&&!/(?:^|\.)(?:wcaworld\.com|elitegln\.com|globalaffinityalliance\.com|jctrans\.com|facebook\.com|linkedin\.com)$/i.test(u.hostname))websites.push(u.origin);}catch{}
  }
  const data={actualName:actual,memberId,nonMember,risk,websites,contacts:{emails:[...emails],phones:[...phones]},url:location.href};
  if(risk&&(!actual||(!description&&!services)))return {...data,empty:true};
  if(nonMember&&!description&&!services)return {...data,empty:true};
  if(!description&&!services&&!country)return {...data,empty:true};
  return {...data,profile:{source,url:location.href,name:actual||candidate.name,country,description,services,...(risk?{notice:riskNote}:{})}};
}
