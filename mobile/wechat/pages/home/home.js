const keys=['original','goods','businessAsk','truckAsk','business','truck','reply'];
const title={original:'客户原文',goods:'货物信息',businessAsk:'问商务',truckAsk:'问卡车',business:'商务回复',truck:'卡车回复',reply:'客户报价'};
const dayKey=()=>{const d=new Date(),part=n=>String(n).padStart(2,'0');return [d.getFullYear(),part(d.getMonth()+1),part(d.getDate())].join('-')};
const plain=text=>({text,html:text.split('\n').map(p=>'<p>'+p.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;')+'</p>').join('')});
Page({
 data:{url:'',code:'',connected:false,tab:'daily',day:dayKey(),companyNotes:[],homeNotes:[],earlier:[],companyDraft:'',homeDraft:'',jobs:[],workbook:null,firm:null,username:'',password:'',user:null,quotes:[],record:null,sections:[],error:'',busy:false},
 onLoad(){this.pass='';this.token=''},
 input(e){this.setData({[e.currentTarget.dataset.field]:e.detail.value})},
 request(command,args={}){return new Promise((resolve,reject)=>wx.request({url:this.host+'/mobile-api',method:'POST',header:{'Content-Type':'application/json','Authorization':'Bearer '+this.pass},data:{command,args},success:r=>r.statusCode===200?resolve(r.data.value):reject(Error((r.data&&r.data.error)||'测试服务未响应')),fail:r=>reject(Error(r.errMsg||'无法连接'))}))},
 quote(action,args={}){return this.request('quote_api',{action,args,token:this.token||null})},
 async run(fn){if(this.data.busy)return;this.setData({busy:true,error:''});try{await fn()}catch(e){this.setData({error:e.message||String(e)})}finally{this.setData({busy:false})}},
 connect(){this.run(async()=>{const host=this.data.url.trim().replace(/\/+$/,'').replace(/\/mobile$/,'');if(!/^https:\/\/[\w.-]+(?::\d+)?$/i.test(host))throw Error('请输入测试 HTTPS 域名');this.host=host;this.pass=this.data.code.trim();await this.request('jobs');this.setData({connected:true,code:''});await this.refresh()})},
 switchTab(e){this.closeNote();this.setData({tab:e.currentTarget.dataset.tab});this.reload()},
 selectDay(e){this.closeNote();this.setData({day:e.detail.value});this.reload()},
 today(){this.closeNote();this.setData({day:dayKey()});this.reload()},
 reload(){this.run(()=>this.refresh())},
 onShow(){if(this.data.connected)this.reload()},
 async refresh(){if(this.data.tab==='daily'){const board=await this.request('daily_board',{day:this.data.day});this.setData({companyNotes:board.notes.filter(n=>n.lane==='company'),homeNotes:board.notes.filter(n=>n.lane==='home'),earlier:board.earlier})}else if(this.data.tab==='work'){this.setData({jobs:await this.request('jobs')})}else if(this.token){this.setData({quotes:await this.quote('list')})}},
 add(e){const lane=e.currentTarget.dataset.lane,key=lane==='company'?'companyDraft':'homeDraft',text=this.data[key];if(text.trim())this.run(async()=>{await this.request('daily_change',{action:{kind:'add',day:this.data.day,lane,text}});this.setData({[key]:''});await this.refresh()})},
 noteAction(e){const {id,kind,value}=e.currentTarget.dataset;const action={id,kind,day:this.data.day,done:!value,pinned:!value};this.run(async()=>{await this.request('daily_change',{action});await this.refresh()})},
 openNote(e){const id=e.currentTarget.dataset.id;const note=[...this.data.companyNotes,...this.data.homeNotes].find(n=>n.id===id);if(note)this.setData({editId:id,editText:note.text})},
 closeNote(){this.setData({editId:null,editText:''})},
 saveNote(){this.run(async()=>{const text=this.data.editText.trim();if(!text)throw Error('请填写便签内容');await this.request('daily_change',{action:{kind:'edit',id:this.data.editId,text}});this.closeNote();await this.refresh()})},
 deleteNote(e){const id=e.currentTarget.dataset.id;wx.showModal({title:'删除便签',content:'这条便签会从所有测试端移除。',confirmText:'删除',success:r=>{if(r.confirm)this.run(async()=>{await this.request('daily_change',{action:{kind:'delete',id}});if(this.data.editId===id)this.closeNote();await this.refresh()})}})},
 selectJob(e){this.run(async()=>this.setData({workbook:await this.request('workbook',{id:e.currentTarget.dataset.id}),firm:null}))},
 pageJob(e){this.run(async()=>{const current=this.data.workbook;this.setData({workbook:await this.request('workbook',{id:current.job.id,offset:Math.max(0,current.offset+e.currentTarget.dataset.delta)}),firm:null})})},
 selectFirm(e){this.run(async()=>this.setData({firm:await this.request('company',{id:this.data.workbook.job.id,company:e.currentTarget.dataset.id})}))},
 login(){this.run(async()=>{const result=await this.quote('login',{username:this.data.username,password:this.data.password});this.token=result.token;this.setData({user:result.user,password:''});await this.refresh()})},
 logout(){this.run(async()=>{await this.quote('logout');this.token='';this.setData({user:null,quotes:[],record:null,sections:[]})})},
 show(record){this.setData({record,sections:keys.map(key=>({key,label:title[key],text:record.sections[key]?.text||''}))})},
 openQuote(e){this.run(async()=>this.show(await this.quote('get',{id:e.currentTarget.dataset.id})))},
 newQuote(){this.show({id:0,revision:0,title:'',owner:0,ownerName:'',customer:'',contact:'',route:'',cargo:'',source:'邮件',received:dayKey()+'T09:00',stage:'待整理',note:'',sections:{},rates:[],approved:false,updated:0})},
 section(e){this.setData({['sections['+e.currentTarget.dataset.index+'].text']:e.detail.value})},
 saveQuote(){this.run(async()=>{const record={...this.data.record,sections:{...this.data.record.sections}};if(!record.title.trim())throw Error('请填写询盘标题');for(const item of this.data.sections)if(!record.sections[item.key]||record.sections[item.key].text!==item.text)record.sections[item.key]=plain(item.text);this.show(await this.quote('save',{inquiry:record}));await this.refresh()})},
 review(){this.run(async()=>{const d=this.data.record;this.show(await this.quote('review',{id:d.id,revision:d.revision,decision:d.approved?'revoked':'approved',note:''}));await this.refresh()})}
});
