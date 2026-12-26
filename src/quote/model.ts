import {invoke} from '@tauri-apps/api/core';
import {mobile, mobileInvoke, offlineQuote} from '../mobile/client';
import {localQuote} from '../mobile/localQuote';
export type User={id:number;username:string;isAdmin:boolean;isSupervisor:boolean;active:boolean};
export type Block={html:string;text:string};
export type Rate={supplier:string;origin:string;airline:string;destination:string;band:string;price:string;sellPrice:string;currency:string;unit:string;validUntil:string;note:string;confirmed:boolean;kind:string};
export type Inquiry={id:number;revision:number;owner:number;ownerName:string;title:string;customer:string;source:string;contact:string;received:string;route:string;cargo:string;stage:string;note:string;sections:Record<Section,Block>;rates:Rate[];approved:boolean;updated:number};
export const sections=[['original','客户询盘原文'],['goods','货物信息'],['businessAsk','问商务的文案'],['truckAsk','问卡车的文案'],['business','商务回复'],['truck','卡车回复'],['reply','客户报价回复']] as const;
export type Section=typeof sections[number][0];
export type Ask='businessAsk'|'truckAsk';
export type Panel='details'|Section;
type PanelTimestamp=Panel|'airRates';
export type ReplySide='mine'|'customer';
export type Reply={id:string;block:Block;template:string;savedAt?:number;side?:ReplySide};
export type Draft=Inquiry&{number?:string;editSequence?:number;draftPending?:boolean;autoTitle?:boolean;stageManual?:boolean;workflow?:{order?:Partial<Record<PanelTimestamp,number>>;rounds?:Partial<Record<Ask,Block[]>>;preRates?:Rate[];replyTemplate?:string;replySavedAt?:number;replySide?:ReplySide;replies?:Reply[]}};
export const workflowPanels:readonly (readonly [Panel,string])[]=[['details','询盘明细'],sections[0],sections[1],sections[2],['business','商务回复'],sections[3],sections[5],['reply','回复内容']];
export const summaryPanelNames:Record<Panel,string>={details:'明细',original:'原文',goods:'货物',businessAsk:'问商务',business:'商务回复',truckAsk:'问卡车',truck:'卡车回复',reply:'客户回复'};
export function panelUpdated(d:Draft,p:Panel){return Math.max(d.workflow?.order?.[p]??0,p==='business'?d.workflow?.order?.airRates??0:0)}
export const hasBlock=(b?:Block)=>!!b&&(!!b.text.trim()||b.html.includes('<img '));
export const firstReply='first';
export function replyRows(d:Draft):Reply[]{
  const flow=d.workflow;
  const first=hasBlock(d.sections.reply)||flow?.replyTemplate||flow?.replySavedAt;
  return [...(first||flow?.replySide?[{id:firstReply,block:d.sections.reply,template:flow?.replyTemplate??'',savedAt:flow?.replySavedAt??flow?.order?.reply,side:flow?.replySide}]:[]),...(flow?.replies??[])];
}
export const rateHasContent=(r:Rate)=>Object.entries(r).some(([key,v])=>key!=='kind'&&typeof v==='string'&&!!v.trim());
export function panelHasContent(d:Draft,p:Panel){
  if(p==='details')return !!(d.customer||d.route||d.cargo||d.contact||d.title&&!d.autoTitle);
  if(p==='business')return hasBlock(d.sections.business)||d.rates.some(r=>r.kind!=='truck'&&rateHasContent(r));
  if(p==='reply')return replyRows(d).some(row=>hasBlock(row.block));
  return hasBlock(d.sections[p])||((p==='businessAsk'||p==='truckAsk')&&(d.workflow?.rounds?.[p]??[]).some(hasBlock));
}
export function progress(d:Draft){return workflowPanels.filter(([p])=>panelHasContent(d,p)).length/workflowPanels.length*100}
export function inferredStage(d:Draft){
  if(panelHasContent(d,'reply'))return '待回复';
  if(panelHasContent(d,'truck'))return '待报价';
  if(panelHasContent(d,'business'))return '待卡车回复';
  if(panelHasContent(d,'goods')||panelHasContent(d,'businessAsk')||panelHasContent(d,'truckAsk'))return '待商务回复';
  return '待整理';
}
export const native='__TAURI_INTERNALS__' in window;
export async function call<T=unknown>(action:string,args:Record<string,unknown>={},token?:string):Promise<T>{const payload={action,args,token:token??null};if(offlineQuote)return localQuote(action,args) as T;if(mobile)return mobileInvoke<T>('quote_api',payload);if(!native)throw new Error('请在 Windows 测试版中使用询盘功能。');return invoke<T>('quote_api',payload)}
export function blank():Inquiry{const t=new Date();const date=new Date(t.getTime()-t.getTimezoneOffset()*60000).toISOString().slice(0,16);return{id:0,revision:0,owner:0,ownerName:'',title:'',customer:'',source:'邮件',contact:'',received:date,route:'',cargo:'',stage:'待整理',note:'',sections:Object.fromEntries(sections.map(([k])=>[k,{html:'',text:''}])) as Inquiry['sections'],rates:[],approved:false,updated:0}}
export function clone<T>(x:T):T{return JSON.parse(JSON.stringify(x))}
export function emptyRate(kind='air'):Rate{return {supplier:'',origin:'',airline:'',destination:'',band:'',price:'',sellPrice:'',currency:'',unit:'',validUntil:'',note:'',confirmed:false,kind}}
const allowed=new Set('P DIV BR STRONG B EM I U S STRIKE SUB SUP UL OL LI TABLE THEAD TBODY TFOOT TR TD TH BLOCKQUOTE PRE H1 H2 H3 H4 H5 H6 SPAN FONT HR IMG A'.split(' '));
const color=/^(?:#[0-9a-f]{3,8}|rgba?\([\d,.% ]+\)|[a-z]{1,20})$/i;
const safeStyles:Record<string,RegExp>={'font-family':/^[\p{L}\d ,.'"_-]{1,130}$/u,'font-size':/^(?:[6-9]|[1-9]\d|1\d\d)(?:\.\d+)?(?:px|pt)$|^(?:x-small|small|medium|large|x-large|xx-large|xxx-large)$/,'font-style':/^(normal|italic|oblique)$/,'font-weight':/^(normal|bold|[1-9]00)$/,'text-decoration':/^(none|(?:(?:underline|line-through)\s*)+)$/,'text-align':/^(start|end|left|center|right|justify)$/,'color':color,'background-color':color,'line-height':/^(?:1(?:\.\d+)?|2(?:\.\d+)?|3)$/};
export function isInlineImage(v:string){return v.length<=5_700_000&&/^data:image\/(png|jpeg|webp|gif);base64,[A-Za-z0-9+/=]+$/.test(v)}
export function cleanHTML(html:string):string{
  const source=document.createElement('template');source.innerHTML=html;
  const out=document.createElement('div');
  function walk(n:Node,parent:Node){
    if(n.nodeType===Node.TEXT_NODE){parent.appendChild(document.createTextNode(n.textContent||''));return}
    if(!(n instanceof HTMLElement)||['SCRIPT','STYLE','IFRAME','OBJECT','EMBED','LINK','META','FORM','INPUT','BUTTON'].includes(n.tagName))return;
    const tag=n.tagName;
    const el=allowed.has(tag)?document.createElement(tag==='DIV'&&n.querySelector('div,p,table,ul,ol')?'div':tag==='DIV'?'p':tag.toLowerCase()):null;
    if(el&&tag==='A'){
      const href=n.getAttribute('href')||'';
      if(/^(https?:\/\/|mailto:)/i.test(href))el.setAttribute('href',href);
    }
    if(el&&tag==='IMG'){
      const src=n.getAttribute('src')||'';if(!isInlineImage(src))return;
      el.setAttribute('src',src);el.setAttribute('alt',(n.getAttribute('alt')||'').slice(0,200));
    }
    if(el&&['TD','TH','OL'].includes(tag))for(const a of (tag==='OL'?['start']:['rowspan','colspan'])){
      const v=Number(n.getAttribute(a));if(Number.isInteger(v)&&v>0&&v<=10000)el.setAttribute(a,String(v));
    }
    if(el){
      for(const [key,pattern] of Object.entries(safeStyles)){
        const value=n.style.getPropertyValue(key)||(key==='text-decoration'?n.style.textDecorationLine:'');if(pattern.test(value))el.style.setProperty(key,value);
      }
      const align=n.getAttribute('align')||'';if(safeStyles['text-align'].test(align))el.style.textAlign=align;
      if(tag==='FONT')for(const [attr,style] of [['color','color'],['face','font-family']] as const){const val=n.getAttribute(attr)||'';if(safeStyles[style].test(val))el.setAttribute(attr,val)}
      if(tag==='FONT'&&/^[1-7]$/.test(n.getAttribute('size')||''))el.setAttribute('size',n.getAttribute('size')!);
    }
    for(const child of n.childNodes)walk(child,el??parent);if(el)parent.appendChild(el);
  }
  for(const n of source.content.childNodes)walk(n,out);
  return out.innerHTML;
}
export function withoutEmptyParagraphs(value:string){
  const doc=document.createElement('template');doc.innerHTML=cleanHTML(value);
  for(const el of Array.from(doc.content.querySelectorAll('p,li,h1,h2,h3,h4,h5,h6,blockquote')).reverse())if(!el.textContent?.replace(/[\s\u00a0\u200b]/g,'')&&!el.querySelector('img, table, hr'))el.remove();
  for(const br of doc.content.querySelectorAll('br'))if(!br.previousSibling||br.previousSibling.nodeName==='BR'||!br.nextSibling)br.remove();
  for(const list of doc.content.querySelectorAll('ul,ol'))if(!list.querySelector('li'))list.remove();
  return doc.innerHTML;
}
export function stripFormatting(value:string){
  const doc=document.createElement('template');doc.innerHTML=cleanHTML(value);
  for(const el of doc.content.querySelectorAll('*'))el.removeAttribute('style');
  for(const el of doc.content.querySelectorAll('b,strong,i,em,u,s,strike,font,span,sub,sup'))el.replaceWith(...el.childNodes);
  for(const el of doc.content.querySelectorAll('h1,h2,h3,h4,h5,h6,blockquote,pre')){const p=document.createElement('p');p.append(...el.childNodes);el.replaceWith(p)}
  return doc.innerHTML;
}
export function mailHTML(value:string,font:string,size=10.5){
  const doc=document.createElement('template');doc.innerHTML=cleanHTML(value);
  for(const el of doc.content.querySelectorAll<HTMLElement>('*')){
    el.style.removeProperty('background-color');el.style.removeProperty('line-height');
    el.style.removeProperty('font-family');el.style.removeProperty('font-size');
    el.removeAttribute('size');el.removeAttribute('face');
    if(el.matches('p,div,li,td,th,h1,h2,h3,h4,h5,h6,blockquote,pre'))el.style.margin='0';
    if(!el.matches('br,img,hr'))el.style.fontSize=`${size}pt`;
  }
  const wrap=document.createElement('div');wrap.style.fontFamily=font;wrap.style.fontSize=`${size}pt`;wrap.style.lineHeight='1.2';wrap.append(doc.content);return wrap.outerHTML;
}
export function plainHTML(text:string):string{return text.split('\n').map(l=>`<p>${l.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;')||'<br>'}</p>`).join('')}
export function blockFromHTML(html:string):Block{const safe=cleanHTML(html);const el=document.createElement('div');el.innerHTML=safe;const text=(node:Node):string=>node.nodeType===Node.TEXT_NODE?node.textContent||'':node instanceof Element?Array.from(node.childNodes).map(text).join('')+(['P','BR','LI','TR','BLOCKQUOTE'].includes(node.tagName)?'\n':['TD','TH'].includes(node.tagName)?'\t':''):'';return{html:safe,text:text(el).trim()}}
export function fromText(text:string):Block{return{html:plainHTML(text),text}}
const cities=/北京|上海|郑州|广州|深圳|青岛|昆明|杭州|宁波|乌鲁木齐|南昌|昆山|首都|浦东|\b(?:PEK|PVG|CGO|CAN|SZX|TAO|KMG)\b/i;
export function candidates(text:string,kind='air'):Rate[]{
  return text.split(/\r?\n/).flatMap(line=>{
    const r=emptyRate(kind);r.note=line.trim();if(!r.note)return [];
    const tokens=r.note.split(/[\s|｜]+/),first=tokens[0]||'';
    if(!cities.test(first)&&!/^[@＠]/.test(first)&&!/^[\d+]/.test(first))r.supplier=tokens.shift()||'';
    const rest=tokens.join(' ');
    if(kind==='truck'){
      const locations=[...rest.matchAll(new RegExp(cities.source,'ig'))].map(m=>m[0]);
      if(locations.length>1&&/[→\-至到]/.test(rest))r.origin=locations[0];
      r.destination=locations.slice(r.origin?1:0).join(' / ');
      const price=rest.match(/(\d+(?:\.\d+)?)\s*(元|CNY|RMB|USD|美元)/i);
      if(!price)return [];
      r.price=price[1];r.currency=/USD|美元/i.test(price[2])?'USD':'CNY';
      return[r];
    }
    r.origin=rest.match(cities)?.[0]||'';
    r.airline=(rest.match(/(?<![A-Z0-9])[A-Z0-9]{2}(?:\s*\/\s*[A-Z0-9]{2})*(?![A-Z0-9])/g)?.find(s=>/[A-Z]/.test(s))||'').replace(/\s/g,'');
    r.destination=rest.match(/\b[A-Z]{3}\b/g)?.filter(x=>x!==r.origin&&!['CNY','USD','RMB','EUR','HKD'].includes(x)).at(-1)||'';
    const band=rest.match(/(?:\+\s*\d+|as\s*\d+|\b[MN]\b)/i);
    r.band=band?.[0].replace(/\s/g,'').toUpperCase()||'';
    const tail=band?rest.slice(band.index!+band[0].length):rest;
    r.price=tail.match(/\d+(?:\.\d+)?/)?.[0]||'';
    if(!r.price||(!r.destination&&!r.airline))return [];
    r.currency=tail.match(/\b(?:CNY|RMB|USD|EUR|HKD)\b/i)?.[0].toUpperCase().replace('RMB','CNY')||'';
    r.unit=tail.match(/\/\s*(?:KG|票|车)/i)?.[0].replace(/[\s/]/g,'').toUpperCase()||'';
    return[r];
  });
}
export const defaultTemplate='Dear {{customer}},\n\nCargo details: {{goods}}\n\n{{options}}\n\nPlease let us know if you need any further information.';
export type Styles={font:string;size:number;spacing:number;template:string;templateHtml?:string};
export const defaultStyles:Styles={font:'"Segoe UI", "Microsoft YaHei", sans-serif',size:14,spacing:1.4,template:defaultTemplate};
export function fillTemplate(template:string,d:Inquiry):string{const approved=d.rates.filter(r=>r.confirmed);const options=approved.map((r,i)=>`Option ${i+1}:\n${r.kind==='truck'?'Trucking option':'Airline'}: ${r.kind==='truck'?'Truck':r.airline||'[航司待填]'}\nRoute: ${[r.origin,r.destination].filter(Boolean).join(' - ')}\nRate: ${r.sellPrice||'[对客价待填]'} ${r.currency||'[币种待填]'} / ${r.unit||'[单位待填]'}${r.band?' ('+r.band+')':''}${r.validUntil?'\nValid until: '+r.validUntil:''}`).join('\n\n');const customer=d.customer.trim()||'team';const fields:Record<string,string>={name:customer,customer,goods:d.sections.goods.text||d.cargo,options:options||'[请添加并确认报价方案]',route:d.route};return template.replace(/\{\{\s*(name|customer|goods|options|route)\s*\}\}|\{\s*(name|customer|goods|options|route)\s*\}/gi,(_,a,b)=>fields[(a||b).toLowerCase()])}
export function fillRichTemplate(block:Block,d:Inquiry):Block {
  const doc=document.createElement('template');doc.innerHTML=cleanHTML(block.html||plainHTML(block.text));
  const walker=document.createTreeWalker(doc.content,NodeFilter.SHOW_TEXT);
  const nodes:Text[]=[];while(walker.nextNode())nodes.push(walker.currentNode as Text);
  for(const node of nodes){const filled=fillTemplate(node.data,d);if(filled===node.data)continue;
    const parts=filled.split('\n');node.replaceWith(...parts.flatMap((line,i)=>i?[document.createElement('br'),document.createTextNode(line)]:[document.createTextNode(line)]));}
  return blockFromHTML(doc.innerHTML);
}
