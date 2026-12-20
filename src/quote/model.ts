import {invoke} from '@tauri-apps/api/core';
import {mobile, mobileInvoke} from '../mobile/client';
export type User={id:number;username:string;isAdmin:boolean;isSupervisor:boolean;active:boolean};
export type Block={html:string;text:string};
export type Rate={supplier:string;origin:string;airline:string;destination:string;band:string;price:string;sellPrice:string;currency:string;unit:string;validUntil:string;note:string;confirmed:boolean;kind:string};
export type Inquiry={id:number;revision:number;owner:number;ownerName:string;title:string;customer:string;source:string;contact:string;received:string;route:string;cargo:string;stage:string;note:string;sections:Record<Section,Block>;rates:Rate[];approved:boolean;updated:number};
export const sections=[['original','客户询盘原文'],['goods','整理后的货物信息'],['businessAsk','问商务的文案'],['truckAsk','问卡车的文案'],['business','商务回复原文'],['truck','卡车回复原文'],['reply','客户报价回复']] as const;
export type Section=typeof sections[number][0];
export const native='__TAURI_INTERNALS__' in window;
export async function call<T=unknown>(action:string,args:Record<string,unknown>={},token?:string):Promise<T>{const payload={action,args,token:token??null};if(mobile)return mobileInvoke<T>('quote_api',payload);if(!native)throw new Error('请在 Windows 测试版中使用询盘功能。');return invoke<T>('quote_api',payload)}
export function blank():Inquiry{const t=new Date();const date=new Date(t.getTime()-t.getTimezoneOffset()*60000).toISOString().slice(0,16);return{id:0,revision:0,owner:0,ownerName:'',title:'',customer:'',source:'邮件',contact:'',received:date,route:'',cargo:'',stage:'待整理',note:'',sections:Object.fromEntries(sections.map(([k])=>[k,{html:'',text:''}])) as Inquiry['sections'],rates:[],approved:false,updated:0}}
export function clone<T>(x:T):T{return JSON.parse(JSON.stringify(x))}
export function emptyRate(kind='air'):Rate{return {supplier:'',origin:'',airline:'',destination:'',band:'',price:'',sellPrice:'',currency:'',unit:'',validUntil:'',note:'',confirmed:false,kind}}
// Restrict clipboard and stored rich text to structural markup. No external links,
// images, CSS, event handlers, or embedded active content reach the WebView DOM.
const allowed=new Set(['P','DIV','BR','STRONG','B','EM','I','U','S','UL','OL','LI','TABLE','THEAD','TBODY','TFOOT','TR','TD','TH','BLOCKQUOTE','PRE','H1','H2','H3','H4','SPAN']);
export function cleanHTML(html:string):string{const source=new DOMParser().parseFromString(html,'text/html');const out=document.createElement('div');const walk=(n:Node,parent:Node)=>{if(n.nodeType===Node.TEXT_NODE){parent.appendChild(document.createTextNode(n.textContent||''));return}if(!(n instanceof Element))return;if(['SCRIPT','STYLE','IFRAME','OBJECT','EMBED','IMG','SVG','MATH','LINK','META','FORM','INPUT','BUTTON'].includes(n.tagName))return;const tag=n.tagName;const el=allowed.has(tag)?document.createElement(['DIV','H1','H2','H3','H4','PRE'].includes(tag)?'p':tag.toLowerCase()):null; if(el&&['TD','TH'].includes(tag))for(const a of ['rowspan','colspan']){const v=Number(n.getAttribute(a));if(Number.isInteger(v)&&v>1&&v<=100)el.setAttribute(a,String(v))}const target=el??parent;for(const child of Array.from(n.childNodes))walk(child,target);if(el)parent.appendChild(el)};for(const child of Array.from(source.body.childNodes))walk(child,out);return out.innerHTML}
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
export type Styles={font:string;size:number;spacing:number;template:string};
export const defaultStyles:Styles={font:'"Segoe UI", "Microsoft YaHei", sans-serif',size:14,spacing:1.7,template:defaultTemplate};
export function fillTemplate(template:string,d:Inquiry):string{const approved=d.rates.filter(r=>r.confirmed);const options=approved.map((r,i)=>`Option ${i+1}:\n${r.kind==='truck'?'Trucking option':'Airline'}: ${r.kind==='truck'?'Truck':r.airline||'[航司待填]'}\nRoute: ${[r.origin,r.destination].filter(Boolean).join(' - ')}\nRate: ${r.sellPrice||'[对客价待填]'} ${r.currency||'[币种待填]'} / ${r.unit||'[单位待填]'}${r.band?' ('+r.band+')':''}${r.validUntil?'\nValid until: '+r.validUntil:''}`).join('\n\n');return template.replace(/\{\{(customer|goods|options|route)\}\}/g,(_,k:string)=>({customer:d.customer||'team',goods:d.sections.goods.text||d.cargo,options:options||'[请添加并确认报价方案]',route:d.route}[k]??''))}
