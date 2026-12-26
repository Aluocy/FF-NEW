<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { ArrowDownToLine, Database, FileUp, FolderOpen, Mail, Search, Settings2, X } from 'lucide-vue-next';
import { useLocale } from './i18n';

const {t}=useLocale();
type Profile={host:string;port:number;database:string;user:string;rootCertificate:string|null};
type Selection={mode:'managed'}|{mode:'existing';profile:Profile};
type Status={database:string;version:string;writable:boolean;legacy:boolean};
type Summary={id:string;subject:string;sender:string;date_text:string;attachments:string};
type Detail=Summary&{recipients:string;cc:string;body:string;file_name:string;received_ip:string;originating_ip:string;message_id:string};
type Report={total:number;processed:number;added:number;duplicate:number;failed:number;issues:{file:string;reason:string}[]};

const status=ref<Status|null>(null), selection=ref<Selection>({mode:'managed'});
const settings=ref(false), mode=ref<'managed'|'existing'>('managed');
const form=ref<Profile>({host:'127.0.0.1',port:5432,database:'email_db',user:'',rootCertificate:null});
const password=ref(''), confirmCreate=ref(false), pendingBackup=ref('');
const rows=ref<Summary[]>([]), total=ref(0), offset=ref(0), keyword=ref(''), applied=ref('');
const selected=ref<Detail|null>(null), report=ref<Report|null>(null);
const busy=ref(''), error=ref(''), notice=ref('');
const importing=computed(()=>busy.value==='importing');
const endpoint=computed(()=>selection.value.mode==='managed'?t('平台内置 PostgreSQL'):selection.value.profile.host+':'+selection.value.profile.port);
const api=<T,>(action:string,args:Record<string,unknown>={})=>invoke<T>('mail_archive',{request:{action,...args}});

async function run(label:string,work:()=>Promise<void>){
  if(busy.value)return;
  busy.value=label;error.value='';notice.value='';
  try{await work();}catch(e){error.value=String(e);}
  finally{busy.value='';}
}
async function load(start=0){
  const data=await api<{rows:Summary[];total:number}>('list',{keyword:applied.value,offset:start});
  rows.value=data.rows;total.value=data.total;offset.value=start;
}
function showSettings(){
  settings.value=!settings.value;confirmCreate.value=false;password.value='';
  if(settings.value){mode.value=selection.value.mode;if(selection.value.mode==='existing')form.value={...selection.value.profile};}
}
async function boot(){
  await run('starting',async()=>{
    try{selection.value=await api<Selection>('settings');}catch{ /* reported during connection */ }
    try{status.value=await api<Status>('open');await load();}
    catch(e){if(!settings.value)showSettings();throw e;}
  });
}
function params(){
  return {profile:{...form.value,host:form.value.host.trim(),database:form.value.database.trim(),user:form.value.user.trim(),port:Number(form.value.port)},password:password.value};
}
async function connect(){
  await run('starting',async()=>{
    status.value=mode.value==='managed'?await api<Status>('useManaged'):await api<Status>('useExisting',params());
    selection.value=await api<Selection>('settings');
    password.value='';settings.value=false;confirmCreate.value=false;pendingBackup.value='';applied.value='';keyword.value='';selected.value=null;report.value=null;
    await load();
  });
}
async function probe(){await run('testing',async()=>{const result=await api<{version:string}>('probe',params());notice.value=t('连接成功')+' · PostgreSQL '+result.version;});}
async function createDatabase(){await run('creating',async()=>{await api('createDatabase',params());confirmCreate.value=false;notice.value=t('空数据库已创建。请点击「连接并保存」。');});}
async function chooseCa(){await run('dialog',async()=>{const p=await open({filters:[{name:'CA',extensions:['pem','crt','cer']}]});if(typeof p==='string')form.value.rootCertificate=p;});}
async function importAction(action:string,args:Record<string,unknown>={}){
  return run('importing',async()=>{
    report.value=null;selected.value=null;
    let polling=true;
    const timer=setInterval(()=>{void api<Report>('progress').then(next=>{if(polling&&next.total)report.value=next;}).catch(()=>{});},1000);
    try{report.value=await api<Report>(action,args);}
    catch(e){const progress=await api<Report>('progress').catch(()=>null);if(progress?.total)report.value=progress;throw e;}
    finally{polling=false;clearInterval(timer);}
    if(!report.value.total){notice.value=t('没有找到需要导入的邮件。');}
    applied.value='';keyword.value='';await load();
  });
}
async function chooseEml(directory:boolean){
  let paths:string[]=[];
  await run('dialog',async()=>{
    const files=await open(directory?{directory:true}:{multiple:true,filters:[{name:'EML',extensions:['eml']}]});
    paths=Array.isArray(files)?files:files?[files]:[];
  });
  if(paths.length)await importAction('import',{paths});
}
async function chooseBackup(){await run('dialog',async()=>{const path=await open({filters:[{name:'PostgreSQL',extensions:['backup','dump','pgdump']}]});if(typeof path==='string')pendingBackup.value=path;});}
async function mergeBackup(){const path=pendingBackup.value;pendingBackup.value='';if(path)await importAction('restore',{path});}
async function writeBackup(){await run('backup',async()=>{
  const path=await save({defaultPath:'email-archive.backup',filters:[{name:'PostgreSQL',extensions:['backup']}]});
  if(path){await api('backup',{path});notice.value=t('备份已保存：')+path;}
});}
async function search(){await run('search',async()=>{applied.value=keyword.value;selected.value=null;await load();});}
async function select(id:string){await run('reading',async()=>{selected.value=await api<Detail>('detail',{id});});}
onMounted(boot);
</script>

<template>
 <section class="mail-cleanup" aria-labelledby="mail-cleanup-title">
  <header class="settings-title">
   <p class="eyebrow"><span></span> {{ t('邮件归档') }}</p>
   <h1 id="mail-cleanup-title">{{ t('清理邮箱') }}</h1>
   <p>{{ t('导入 Foxmail 或其他客户端导出的 EML，整理邮件、跳过重复并搜索归档。') }}</p>
  </header>

  <div class="mail-panel mail-connection">
   <div><Database :size="19"/><span><b>{{ status ? endpoint+' · '+status.database : t('PostgreSQL 邮件库') }}</b><small v-if="status">PostgreSQL {{ status.version }}{{ status.writable ? '' : ' · '+t('只读') }}</small><small v-else role="status">{{ busy==='starting'?t('正在准备数据库…'):t('尚未连接') }}</small></span></div>
   <button class="btn subdued" type="button" :disabled="!!busy" @click="showSettings"><Settings2 :size="16"/>{{ t(settings?'收起设置':'数据库设置') }}</button>
  </div>

  <section v-if="settings" class="mail-panel mail-settings" :aria-label="t('数据库设置')">
   <div class="mail-modes">
    <label><input v-model="mode" type="radio" value="managed" :disabled="!!busy"/> {{ t('使用平台内置 PostgreSQL') }}</label>
    <label><input v-model="mode" type="radio" value="existing" :disabled="!!busy"/> {{ t('连接已有 PostgreSQL') }}</label>
   </div>
   <p v-if="mode==='managed'">{{ t('平台自动在本机启动独立的数据库。首次使用会创建空库；切换连接不会搬动已有邮件。') }}</p>
   <form v-else class="mail-fields" @submit.prevent="probe">
    <label class="field">{{t('主机')}}<input v-model="form.host" :disabled="!!busy" placeholder="127.0.0.1" required/></label>
    <label class="field">{{t('端口')}}<input v-model.number="form.port" :disabled="!!busy" type="number" min="1" max="65535" required/></label>
    <label class="field">{{t('数据库名')}}<input v-model="form.database" :disabled="!!busy" required/></label>
    <label class="field">{{t('数据库账号')}}<input v-model="form.user" :disabled="!!busy" autocomplete="off" required/></label>
    <label class="field">{{t('数据库密码')}}<input v-model="password" :disabled="!!busy" type="password" autocomplete="off" :placeholder="t('留空使用该连接已保存的密码')"/></label>
    <div class="field">{{ t('远程 CA 证书（可选）') }}<div class="mail-actions"><button type="button" class="btn subdued" :disabled="!!busy" @click="chooseCa">{{ t('选择证书') }}</button><button v-if="form.rootCertificate" type="button" class="text-btn" :disabled="!!busy" @click="form.rootCertificate=null">{{ t('移除') }}</button></div><small v-if="form.rootCertificate" class="mail-path">{{ form.rootCertificate }}</small><small class="quote-muted">{{t('CA 证书用于验证远程 PostgreSQL 服务器的身份。使用内置数据库时无需填写；连接公司服务器时，请向管理员索取受信任的 CA 证书，并使用证书匹配的服务器域名。它不是数据库密码或私钥。')}}</small></div>
    <button type="submit" hidden></button>
   </form>
   <div class="mail-actions">
    <button v-if="mode==='existing'" class="btn subdued" type="button" :disabled="!!busy" @click="probe">{{t('测试连接')}}</button>
    <button class="btn primary" type="button" :disabled="!!busy" @click="connect">{{t(mode==='managed'?'使用内置数据库':'连接并保存')}}</button>
    <button v-if="mode==='existing'" class="text-btn" type="button" :disabled="!!busy" @click="confirmCreate=!confirmCreate">{{t('数据库还不存在？')}}</button>
   </div>
   <div v-if="confirmCreate&&mode==='existing'" class="notice">
    <p>{{ t('在指定的 PostgreSQL 实例创建一个空数据库：') }} <b>{{form.database}}</b>。{{ t('账号需有建库权限。同名库已存在时会停止。') }}</p>
    <button type="button" class="btn subdued" :disabled="!!busy" @click="createDatabase">{{t('创建空数据库')}}</button>
   </div>
  </section>

  <p v-if="error" class="inline-error mail-feedback" role="alert">{{ error }}</p>
  <p v-if="notice" class="notice mail-feedback" role="status">{{ notice }}</p>

   <div class="mail-panel mail-tools">
    <div class="mail-actions">
     <button class="btn primary" type="button" :disabled="!!busy||!status?.writable" @click="chooseEml(false)"><FileUp :size="17"/>{{t('导入 EML 文件')}}</button>
     <button class="btn subdued" type="button" :disabled="!!busy||!status?.writable" @click="chooseEml(true)"><FolderOpen :size="17"/>{{t('导入文件夹')}}</button>
    </div>
    <details>
     <summary>{{t('备份与迁移')}}</summary>
     <div class="mail-actions mail-transfer">
      <button class="btn subdued" type="button" :disabled="!!busy||!status" @click="writeBackup"><ArrowDownToLine :size="16"/>{{t('导出邮件备份')}}</button>
      <button class="btn subdued" type="button" :disabled="!!busy||!status?.writable" @click="chooseBackup">{{t('从 PostgreSQL 备份导入')}}</button>
      <button v-if="status?.legacy" class="btn subdued" type="button" :disabled="!!busy||!status.writable" @click="importAction('importLegacy')">{{t('导入当前数据库的旧邮件表')}}</button>
     </div>
    </details>
   </div>
  <template v-if="status">
   <div v-if="pendingBackup" class="mail-panel" role="group" :aria-label="t('确认导入备份')">
    <b>{{t('从备份合并邮件到当前归档？')}}</b>
    <p class="mail-path">{{pendingBackup}}</p>
    <p>{{t('请选择自己从旧电脑导出或由本平台生成的备份。导入会跳过重复，保留已有邮件。')}}</p>
    <div class="mail-actions"><button class="btn primary" type="button" :disabled="!!busy" @click="mergeBackup">{{t('确认导入备份')}}</button><button class="btn subdued" type="button" @click="pendingBackup=''">{{t('取消')}}</button></div>
   </div>

   <section v-if="importing||report" class="mail-panel mail-report" aria-live="polite">
    <b>{{ importing?t('正在导入邮件…'):error?t('已保存的导入结果'):t('导入结果') }}</b>
    <template v-if="report">
     <span>{{t('已处理')}} {{report.processed}} / {{report.total}} · {{t('新增')}} {{report.added}} · {{t('重复')}} {{report.duplicate}} · {{t('失败')}} {{report.failed}}</span>
     <progress v-if="importing&&report.total" :value="report.processed" :max="report.total" :aria-label="t('邮件导入进度')"/>
     <details v-if="report.issues.length"><summary>{{t('查看失败文件（最多 50 条）')}}</summary><ul><li v-for="(issue,i) in report.issues" :key="i">{{issue.file}}：{{issue.reason}}</li></ul></details>
    </template>
   </section>

   <div class="mail-panel mail-results">
    <form class="mail-search" @submit.prevent="search">
     <label class="field">{{t('搜索归档邮件')}}<input v-model="keyword" :disabled="!!busy" :placeholder="t('主题、来往地址、正文或附件名')" maxlength="250"/></label>
     <button class="btn subdued" type="submit" :disabled="!!busy"><Search :size="16"/>{{t('搜索')}}</button>
    </form>
    <div v-if="!rows.length" class="mail-empty"><Mail :size="25"/><p>{{applied?t('没有匹配的邮件。'):t('还没有归档邮件。选择 EML 文件或文件夹开始。')}}</p></div>
    <div v-else class="mail-table-wrap"><table class="mail-table"><thead><tr><th>{{t('主题')}}</th><th>{{t('发件人')}}</th><th>{{t('邮件时间')}}</th></tr></thead>
     <tbody><tr v-for="row in rows" :key="row.id" :class="{selected:selected?.id===row.id}"><td><button class="text-btn" type="button" :disabled="!!busy" @click="select(row.id)">{{row.subject||t('无主题')}}</button></td><td>{{row.sender||'–'}}</td><td>{{row.date_text||'–'}}</td></tr></tbody>
    </table></div>
    <div v-if="total" class="mail-pages"><span>{{offset+1}}–{{Math.min(offset+25,total)}} / {{total}}</span><button type="button" class="text-btn" :disabled="!!busy||offset===0" @click="run('search',()=>load(offset-25))">{{t('上一页')}}</button><button type="button" class="text-btn" :disabled="!!busy||offset+25>=total" @click="run('search',()=>load(offset+25))">{{t('下一页')}}</button></div>
   </div>

   <article v-if="selected" class="mail-panel mail-detail" aria-labelledby="archived-mail-title">
    <div class="mail-heading"><h2 id="archived-mail-title" dir="auto">{{selected.subject||t('无主题')}}</h2><button class="icon-btn" type="button" :aria-label="t('关闭')" @click="selected=null"><X :size="17"/></button></div>
    <dl><dt>{{t('发件人')}}</dt><dd>{{selected.sender||'–'}}</dd><dt>{{t('收件人')}}</dt><dd>{{selected.recipients||'–'}}</dd><dt v-if="selected.cc">{{t('抄送')}}</dt><dd v-if="selected.cc">{{selected.cc}}</dd><dt>{{t('邮件时间')}}</dt><dd>{{selected.date_text||'–'}}</dd><dt v-if="selected.attachments">{{t('附件名')}}</dt><dd v-if="selected.attachments">{{selected.attachments}}</dd><dt v-if="selected.file_name">{{t('来源文件')}}</dt><dd v-if="selected.file_name">{{selected.file_name}}</dd></dl>
    <p class="mail-body" dir="auto">{{selected.body||t('没有可显示的正文。')}}</p>
    <details v-if="selected.message_id||selected.received_ip||selected.originating_ip"><summary>{{t('邮件头信息')}}</summary><dl><dt>Message-ID</dt><dd>{{selected.message_id||'–'}}</dd><dt>Received IP</dt><dd>{{selected.received_ip||'–'}}</dd><dt>X-Originating-IP</dt><dd>{{selected.originating_ip||'–'}}</dd></dl></details>
   </article>
  </template>
 </section>
</template>

<style scoped>
.mail-cleanup{display:grid;gap:16px;max-width:1160px;--line:var(--edge)}.mail-cleanup .settings-title{margin-bottom:2px}
.mail-panel{padding:16px 18px;border:1px solid var(--line);border-radius:14px;background:var(--panel);min-width:0}
.mail-connection,.mail-tools,.mail-heading{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap}
.mail-connection>div,.mail-actions,.mail-modes,.mail-pages{display:flex;align-items:center;gap:10px;flex-wrap:wrap}.mail-connection small{display:block;color:var(--muted);margin-top:4px}
.mail-settings,.mail-report{display:grid;gap:12px}.mail-settings p,.mail-report p{margin:0}.mail-modes{gap:24px}.mail-modes input{width:auto}
.mail-fields{display:grid;grid-template-columns:repeat(auto-fit,minmax(175px,1fr));gap:12px;align-items:start}.mail-fields .field{min-width:0}.mail-fields input{width:100%}
.mail-feedback,.mail-path{overflow-wrap:anywhere;white-space:pre-wrap}.mail-transfer{margin-top:12px}.mail-tools details{min-width:0}.mail-tools summary,.mail-report summary,.mail-detail summary{cursor:pointer}
.mail-search{display:flex;align-items:end;gap:10px}.mail-search .field{flex:1;min-width:0}.mail-search input{width:100%}
.mail-table-wrap{overflow:auto;margin-top:14px}.mail-table{width:100%;border-collapse:collapse;text-align:left}.mail-table th,.mail-table td{padding:10px;border-bottom:1px solid var(--line);overflow-wrap:anywhere}.mail-table td:first-child{width:42%}.mail-table td button{text-align:left;white-space:normal}
.mail-pages{justify-content:flex-end;margin-top:10px}.mail-empty{display:grid;justify-items:center;padding:32px 8px;color:var(--muted)}.mail-empty p{margin:10px 0 0}
.mail-detail h2{margin:0;overflow-wrap:anywhere}.mail-detail dl{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:6px 14px;margin:14px 0}.mail-detail dd{margin:0;overflow-wrap:anywhere}.mail-detail dt{color:var(--muted)}.mail-body{white-space:pre-wrap;overflow-wrap:anywhere;max-height:44vh;overflow:auto;padding-block:12px;border-top:1px solid var(--line)}
</style>
