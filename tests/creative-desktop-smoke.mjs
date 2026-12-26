import assert from 'node:assert/strict';
import {spawn, execFile} from 'node:child_process';
import {randomBytes} from 'node:crypto';
import * as fs from 'node:fs/promises';
import {resolve, join} from 'node:path';
import {createServer} from 'node:net';
import {createServer as httpServer} from 'node:http';
import {crc32, deflateSync} from 'node:zlib';
import {once} from 'node:events';
import {setTimeout as delay} from 'node:timers/promises';
import {promisify} from 'node:util';

const inputs=resolve('src-tauri/target/release-inputs');
const runtime=join(inputs,'creative-runtime');
const pg=join(inputs,'postgres-runtime','bin');
const ffmpeg=resolve(process.argv[2] || 'C:/Program Files/ffmpeg/bin');
const pwsh=process.argv[3] || 'pwsh.exe';
const work=resolve('src-tauri/target');
const root=await fs.mkdtemp(join(work,'creative-smoke-'));
const password=randomBytes(16).toString('hex');
const passwordFile=join(root,'pg-pass.txt');
const exec=promisify(execFile);
const readStartup=file=>fs.readFile(file,'utf8');
const run=async (bin,args,env=process.env,cwd=root)=>{
  const result=await exec(bin,args,{env,cwd,windowsHide:true,timeout:300000});
  return result.stdout.trim();
};
const nextPort=async()=>{
  const server=createServer().listen(0,'127.0.0.1');
  await once(server,'listening');const {port}=server.address();
  await new Promise((ok,fail)=>server.close(err=>err?fail(err):ok()));
  return port;
};
let servers=[], children=[];
let provider;
function tinyPng(pixels){
  const pngChunk=(name,data)=>{
    const tag=Buffer.from(name),head=Buffer.alloc(4),tail=Buffer.alloc(4);
    head.writeUInt32BE(data.length);tail.writeUInt32BE(crc32(Buffer.concat([tag,data])));
    return Buffer.concat([head,tag,data,tail]);
  };
  const head=Buffer.alloc(13);head.writeUInt32BE(pixels.length/4);head.writeUInt32BE(1,4);head[8]=8;head[9]=6;
  return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),pngChunk('IHDR',head),pngChunk('IDAT',deflateSync(Buffer.from([0,...pixels]))),pngChunk('IEND',Buffer.alloc(0))]);
}
const wait=async(fn,ms=30000)=>{
  const start=Date.now();let error;
  while(Date.now()-start<ms){
    try {const result=await fn();if(result)return result;}catch(e){error=e;}
    await delay(350);
  }
  throw Error('Timed out waiting for creative backend',{cause:error});
};
const makeDb=async name=>{
  const cluster=join(root,name), port=await nextPort();
  await run(join(pg,'initdb.exe'),['-D',cluster,'-U','smoke','-A','scram-sha-256','--pwfile='+passwordFile,'--encoding=UTF8','--locale=C','--no-sync']);
  const ctlLog=await fs.open(cluster+'-startup.log','w');
  try {
    const ctl=spawn(join(pg,'pg_ctl.exe'),['-D',cluster,'-l',cluster+'.log','-o','-h 127.0.0.1 -p '+port,'-w','-t','20','start'],{windowsHide:true,stdio:['ignore',ctlLog.fd,ctlLog.fd]});
    const [status]=await once(ctl,'exit');
    assert.equal(status,0,await readStartup(cluster+'-startup.log'));
  } finally {await ctlLog.close();}
  servers.push(cluster);
  const url='postgresql://smoke:'+password+'@127.0.0.1:'+port+'/postgres';
  const env={...process.env,PGHOST:'127.0.0.1',PGPORT:String(port),PGUSER:'smoke',PGPASSWORD:password,PGDATABASE:'postgres'};
  return {url,env};
};
const media=dir=>({AI_VIDEO_DATA:dir,FFMPEG_PATH:join(ffmpeg,'ffmpeg.exe'),FFPROBE_PATH:join(ffmpeg,'ffprobe.exe'),CHIMON_CREATIVE_PYTHON:join(inputs,'python-runtime','python.exe')});
const launch=async(db,dir)=>{
  const port=await nextPort(), addr='127.0.0.1:'+port, base='http://'+addr, token=randomBytes(16).toString('hex');
  const env={...process.env,...media(dir),DATABASE_URL:db.url,CHIMON_CREATIVE_LOCAL:'1',CHIMON_CREATIVE_SESSION:token,AI_VIDEO_BIND:addr,AI_VIDEO_ROOT:runtime};
  for(const [name,instance] of [['api','1'],['worker','2']]){
    const child=spawn(join(runtime,name+'.exe'),[],{env:{...env,INSTANCE_ID:instance},cwd:runtime,windowsHide:true,stdio:['ignore','pipe','pipe']});
    child.on('error',e=>console.error(name,e.message));
    child.stdout.on('data',()=>{});child.stderr.on('data',chunk=>process.stderr.write(chunk));children.push(child);
  }
  const get=(path,options={})=>fetch(base+path,{signal:AbortSignal.timeout(45000),...options});
  await wait(async()=>{const res=await get('/api/health');return res.status===403});
  const boot=await get('/desktop-open?'+token,{redirect:'manual'});
  assert.equal(boot.status,303);assert.equal(boot.headers.get('location'),'/');
  const cookie=boot.headers.get('set-cookie').split(';')[0];
  const request=(path,options={})=>get(path,{...options,headers:{Cookie:cookie,Origin:base,'X-Workbench-Request':'1',...options.headers}});
  const json=async(path,method='GET',body=undefined)=>{
    const options=body instanceof Uint8Array?{body}:body!==undefined?{body:JSON.stringify(body),headers:{'Content-Type':'application/json'}}:{};
    const res=await request(path,{method,...options}).catch(error=>{throw new Error(method+' '+path.split('?')[0]+' failed: '+error.message,{cause:error});});
    const data=await res.json();assert.equal(res.ok,true,JSON.stringify(data));return data;
  };
  await wait(async()=>{const health=await json('/api/health');return health.worker&&health.postgres&&health.redis});
  assert.equal((await request('/api/series',{method:'POST',headers:{Origin:'http://localhost:9'}})).status,403);
  const page=await (await request('/')).text();
  const entry=page.match(/src="([^"]+.js)"/)[1];assert.equal((await request(entry)).ok,true);
  return {request,json};
};
const stop=async()=>{
  const active=children;children=[];
  await Promise.all(active.map(async child=>{if(child.exitCode===null&&child.signalCode===null&&child.pid){const end=once(child,'exit');child.kill();await end;}}));
};

try {
  await fs.writeFile(passwordFile,password);
  const source=await makeDb('pg-source');
  const legacy=join(root,'legacy'), originals=join(legacy,'data');
  await fs.mkdir(originals,{recursive:true});
  let api=await launch(source,originals);
  console.log('PASS: authenticated creative desktop API and canvas assets');
  const series=await api.json('/api/series','POST',{title:'隔离测试作品',format:'16:9'});
  const ep=await api.json('/api/series/'+series.id+'/episodes','POST',{title:'短片测试'});
  const image=join(root,'fixture.png');
  await run(join(ffmpeg,'ffmpeg.exe'),['-v','error','-f','lavfi','-i','color=red:s=64x64','-frames:v','1','-threads','1',image]);
  const fixture=await fs.readFile(image);
  console.log('PASS: isolated series and episode created; checking upload and FFprobe');
  const asset=await api.json('/api/uploads?'+new URLSearchParams({seriesId:series.id,episodeId:ep.id,kind:'image',name:'fixture.png'}),'POST',fixture);
  assert.deepEqual(Buffer.from(await (await api.request('/media/'+asset.id)).arrayBuffer()),fixture);
  await api.json('/api/episodes/'+ep.id,'PATCH',{...ep,shots:[{id:'shot1',title:'测试',duration:1,subtitle:'测试字幕。',imageAssetId:asset.id}]});
  console.log('PASS: uploaded image and saved storyboard; rendering MP4');
  const job=await api.json('/api/episodes/'+ep.id+'/jobs','POST',{type:'render',quality:'draft',allowSilent:true});
  const output=await wait(async()=>{
    const j=(await api.json('/api/state')).jobs.find(row=>row.id===job.id);
    if(j?.state==='failed')throw Error(j.error);
    return j?.state==='succeeded'?j:null;
  },180000);
  assert.ok(output.result);
  await fs.access(join(originals,'jobs',job.id,'final.mp4'));
  console.log('PASS: worker produced MP4 with subtitles; testing legacy migration');
  await stop();
  await fs.writeFile(join(originals,'runtime.json'),JSON.stringify({databaseUrl:source.url}));
  const archive=join(root,'transfer.zip');
  await run(pwsh,['-NoProfile','-File',resolve('tools/Export-LegacyCreative.ps1'),'-SourceRoot',legacy,'-Archive',archive,'-PgDump',join(pg,'pg_dump.exe')]);
  const restored=join(root,'restored');await fs.mkdir(restored);
  await run(join(inputs,'python-runtime','python.exe'),['-I','-B','-m','zipfile','-e',archive,restored]);
  const target=await makeDb('pg-target');
  await run(join(pg,'pg_restore.exe'),['--no-owner','--no-privileges','--single-transaction','--exit-on-error','--dbname','postgres',join(restored,'creative.dump')],target.env);
  api=await launch(target,restored);
  const state=await api.json('/api/state');
  assert.equal(state.series.find(row=>row.id===series.id).title,'隔离测试作品');
  assert.equal(state.episodes.find(row=>row.id===ep.id).shots.length,1);
  assert.equal(state.jobs.find(row=>row.id===job.id).state,'succeeded');
  assert.deepEqual(Buffer.from(await (await api.request('/media/'+asset.id)).arrayBuffer()),fixture);
  assert.deepEqual(await fs.readFile(join(restored,'jobs',job.id,'final.mp4')), await fs.readFile(join(originals,'jobs',job.id,'final.mp4')));
  console.log('PASS: real creative API, private PostgreSQL, worker, FFmpeg render, legacy ZIP export, restored projects, and media.');
  const calls=[];
  const generated=tinyPng([250,210,190,255, 200,170,160,255]);
  const videoFixture=await fs.readFile(join(restored,'jobs',job.id,'final.mp4'));
  provider=httpServer(async(req,res)=>{
    const input=[];for await(const chunk of req)input.push(chunk);
    calls.push({path:req.url, key:req.headers.authorization, contentType:req.headers['content-type'], body:Buffer.concat(input).toString('latin1')});
    if(req.url==='/fixture.mp4'){res.setHeader('Content-Type','video/mp4');return res.end(videoFixture);}
    res.setHeader('Content-Type','application/json');
    if(req.url==='/models')return res.end(JSON.stringify({data:[{id:'fake-image'},{id:'fake-video'},{id:'fake-text'},{id:'fake-tts'}]}));
    if(req.url.startsWith('/models/'))return res.end(JSON.stringify({id:req.url.slice('/models/'.length)}));
    if(req.url==='/video/tasks')return res.end(JSON.stringify({id:'remote-fixture'}));
    if(req.url==='/video/tasks/remote-fixture')return res.end(JSON.stringify({status:'complete',url:'http://127.0.0.1:'+provider.address().port+'/fixture.mp4'}));
    res.end(JSON.stringify({data:[{b64_json:generated.toString('base64')}]}));
  }).listen(0,'127.0.0.1');
  await once(provider,'listening');
  const modelUrl='http://127.0.0.1:'+provider.address().port;
  assert.equal((await api.json('/api/image-studio')).configured,false);
  const settings=await api.json('/api/desktop-providers','PATCH',{image:{baseUrl:modelUrl,model:'fake-image',apiKey:'only-test-image',mode:'edits'},video:{baseUrl:modelUrl,model:'fake-video',apiKey:'only-test-video',adapter:{submitPath:'/video/tasks',statusPath:'/video/tasks/{id}',idPath:'id',statePath:'status',urlPath:'url',successStates:['complete'],failureStates:['failed'],body:{model:'{{model}}',prompt:'{{prompt}}',image:'{{imageDataUrl}}'}}},text:{baseUrl:modelUrl,model:'fake-text',apiKey:'only-test-text',protocol:'chat_completions'},tts:{baseUrl:modelUrl,model:'fake-tts',apiKey:'only-test-tts',mode:'api'}});
  assert.ok(settings.image.hasKey&&settings.video.hasKey&&settings.text.hasKey&&settings.tts.hasKey);
  assert.equal(JSON.stringify(settings).includes('only-test-'),false);
  for(const [kind,key,model] of [['image','only-test-image','fake-image'],['video','only-test-video','fake-video'],['text','only-test-text','fake-text'],['tts','only-test-tts','fake-tts']]){
    const catalog=await api.json('/api/desktop-providers/check','POST',{kind,action:'list'});
    assert.ok(catalog.includes(model));
    assert.equal(await api.json('/api/desktop-providers/check','POST',{kind,action:'test'}),true);
    assert.ok(calls.some(c=>c.path==='/models'&&c.key==='Bearer '+key));
  }
  async function awaitOutput(id){
    return wait(async()=>{
      const j=(await api.json('/api/image-studio')).jobs.find(j=>j.id===id);
      if(j?.state==='failed')throw Error(j.error);
      return j?.result?.assetId;
    },90000);
  }
  const options={prompt:'Make a synthetic test image',size:'1024x1024',quality:'auto',references:[],maskId:''};
  const imgJob=await api.json('/api/image-studio','POST',{...options,mode:'generate'});
  const generatedId=await awaitOutput(imgJob.id);
  assert.deepEqual(Buffer.from(await (await api.request('/media/'+generatedId)).arrayBuffer()),generated);
  const src=await api.json('/api/image-studio/upload?kind=source','POST',tinyPng([10,20,30,255, 40,50,60,255]));
  const mask=await api.json('/api/image-studio/upload?kind=mask','POST',tinyPng([0,0,0,255, 0,0,0,0]));
  const edit=await api.json('/api/image-studio','POST',{...options,mode:'inpaint',size:'auto',references:[src.id],maskId:mask.id});
  const editId=await awaitOutput(edit.id);
  const beforeAfter=join(root,'retouch.png');
  await fs.writeFile(beforeAfter,Buffer.from(await (await api.request('/media/'+editId)).arrayBuffer()));
  const raw=await exec(join(ffmpeg,'ffmpeg.exe'),['-v','error','-i',beforeAfter,'-f','rawvideo','-pix_fmt','rgba','-threads','1','pipe:1'],{encoding:'buffer',windowsHide:true,timeout:45000});
  assert.deepEqual([...raw.stdout],[10,20,30,255,200,170,160,255]);
  const imageCalls=calls.filter(x=>x.path==='/images/generations'||x.path==='/images/edits');
  assert.equal(imageCalls.length,2);
  assert.deepEqual(imageCalls.map(x=>x.path),['/images/generations','/images/edits']);
  assert.ok(imageCalls.every(x=>x.key==='Bearer only-test-image'));
  assert.ok(imageCalls[1].contentType.startsWith('multipart/form-data;')&&imageCalls[1].body.includes('name="mask"'));
  assert.equal((await api.json('/api/state')).series.some(s=>s.id==='image-studio'),false);
  await api.json('/api/image-studio/assets/'+editId,'PATCH',{favorite:true});
  assert.equal((await api.json('/api/image-studio')).assets.find(a=>a.id===editId).favorite,true);
  console.log('PASS: independent model keys, mock generation, masked edit preserving exact pixels, image history and favorites.');
  const current=state.episodes.find(row=>row.id===ep.id);
  await api.json('/api/episodes/'+ep.id,'PATCH',{...current,shots:[{...current.shots[0],videoPrompt:'synthetic motion'}]});
  const video=await api.json('/api/episodes/'+ep.id+'/jobs','POST',{type:'video',shotId:'shot1'});
  const videoOutput=await wait(async()=>{
    const row=(await api.json('/api/state')).jobs.find(j=>j.id===video.id);
    if(row?.state==='failed')throw Error(row.error);
    return row?.state==='succeeded'&&row.result?.assetId;
  },90000);
  assert.deepEqual(Buffer.from(await (await api.request('/media/'+videoOutput)).arrayBuffer()),videoFixture);
  const submit=calls.find(x=>x.path==='/video/tasks'),poll=calls.find(x=>x.path==='/video/tasks/remote-fixture');
  assert.equal(submit.key,'Bearer only-test-video');assert.equal(poll.key,'Bearer only-test-video');
  assert.ok(JSON.parse(submit.body).image.startsWith('data:image/png;base64,'));
  assert.equal(calls.find(x=>x.path==='/fixture.mp4').key,undefined);
  console.log('PASS: asynchronous video submission, first-frame payload, remote status, media validation and download.');
} finally {
  if(provider)await new Promise(ok=>provider.close(ok));
  await stop();
  for(const cluster of servers.reverse())await run(join(pg,'pg_ctl.exe'),['-D',cluster,'-w','-t','10','-m','fast','stop']);
  await fs.unlink(passwordFile).catch(()=>{});
  console.log('Isolated test artifacts: '+root);
}
