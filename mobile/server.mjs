import { randomBytes, timingSafeEqual } from 'node:crypto';
import { createServer as http } from 'node:http';
import { createServer as https } from 'node:https';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { readFileSync, writeFileSync, mkdirSync, existsSync, copyFileSync, mkdtempSync, rmdirSync, unlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve, extname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const dist = resolve(root, 'dist');
const exe = resolve(root, 'src-tauri/target/debug/chimon-outreach.exe');
const rootForSecrets = resolve(root, '.secrets');
const host = process.env.CHIMON_MOBILE_HOST || '127.0.0.1';
const port = Number(process.env.CHIMON_MOBILE_PORT || 1432);
const cert = process.env.CHIMON_MOBILE_CERT, key = process.env.CHIMON_MOBILE_KEY;
const tls = Boolean(cert && key);
if (Boolean(cert) !== Boolean(key) || (!tls && host !== '127.0.0.1')) throw Error('手机接入须配置 HTTPS 证书与密钥；HTTP 仅允许本机回环。');
if (!Number.isSafeInteger(port) || port < 1024 || port > 65535) throw Error('无效预览端口');
if (!existsSync(exe) || !existsSync(resolve(dist, 'index.html'))) throw Error('请先构建测试版前端，并运行一次 npm.cmd run dev:test 生成测试 EXE。');
mkdirSync(rootForSecrets, { recursive:true });
const codePath = resolve(rootForSecrets, 'mobile-test-access.txt');
let code;
try { code = readFileSync(codePath, 'utf8').trim(); }
catch (e) {
  if (e.code !== 'ENOENT') throw e;
  code = randomBytes(24).toString('base64url');
  writeFileSync(codePath, code+'\n', { flag:'wx', mode:0o600 });
}
if (!/^[a-zA-Z0-9_-]{32}$/.test(code)) throw Error('移动预览访问码格式无效');

let worker, pending;
function stop(error) {
  if (pending) { const p = pending; pending = undefined; p.reject(error); }
  if (worker) { const old = worker; worker = undefined; old.kill(); }
}
function startWorker() {
  // A running .exe is locked on Windows. Keep Cargo's build output replaceable.
  const workerDir = mkdtempSync(resolve(tmpdir(), 'chimon-mobile-worker-'));
  const workerExe = resolve(workerDir, 'chimon-outreach.exe');
  function cleanup() {
    try { unlinkSync(workerExe); } catch {}
    try { rmdirSync(workerDir); } catch {}
  }
  let proc;
  try {
    copyFileSync(exe, workerExe);
    proc = spawn(workerExe, ['--mobile-test-worker'], { cwd: root, stdio:['pipe','pipe','pipe'], windowsHide:true });
  } catch(e) { cleanup(); throw e; }
  proc.once('close', cleanup);
  worker = proc;
  proc.stderr.resume();
  proc.on('exit', () => { if (worker === proc) stop(Error('测试版移动服务无法启动，请重新编译测试 EXE。')); });
  proc.on('error', e => { if (worker === proc) stop(e); });
  proc.stdin.on('error', e => { if (worker === proc) stop(e); });
  createInterface({ input:proc.stdout, crlfDelay:Infinity }).on('line', line => {
    if (worker !== proc || !pending) return;
    const p = pending; pending = undefined;
    try { p.resolve(JSON.parse(line)); } catch { p.reject(Error('测试工作进程返回无效结果')); }
  });
}
let queued=0, tail=Promise.resolve();
function call(command, args) {
  if (queued >= 20) return Promise.reject(Error('移动端请求过多，请稍后重试。'));
  queued++;
  const task = tail.then(() => new Promise((resolve, reject) => {
    if (!worker) startWorker();
    const timer = setTimeout(() => stop(Error('本机测试数据读取超时。')), 12_000);
    pending = { resolve(v) { clearTimeout(timer); resolve(v); }, reject(e) { clearTimeout(timer); reject(e); } };
    worker.stdin.write(JSON.stringify({ command,args })+'\n');
  }));
  tail = task.catch(()=>{});
  return task.finally(()=>queued--);
}

function authorized(req) {
  const auth=Buffer.from(String(req.headers.authorization || ''));
  const expected=Buffer.from('Bearer '+code);
  return auth.length===expected.length && timingSafeEqual(auth,expected);
}
function result(res,status,value) {
  res.writeHead(status,{'Content-Type':'application/json; charset=utf-8','Cache-Control':'no-store'});
  res.end(JSON.stringify(value));
}
async function body(req) {
  const chunks = []; let size = 0;
  for await (const chunk of req) {
    size += chunk.length; if (size > 512 * 1024) throw Error('内容超过测试接口的大小限制。');
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

const allowed = new Set(['daily_board','daily_change','jobs','workbook','company','quote_api']);
const media={'.html':'text/html; charset=utf-8','.css':'text/css; charset=utf-8','.js':'text/javascript; charset=utf-8','.svg':'image/svg+xml','.json':'application/json; charset=utf-8','.webmanifest':'application/manifest+json; charset=utf-8'};
async function handle(req,res) {
  res.setHeader('X-Content-Type-Options','nosniff');
  res.setHeader('Referrer-Policy','no-referrer');
  res.setHeader('Content-Security-Policy',"default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'");
  const url=new URL(req.url,'http://localhost');
  if (url.pathname==='/mobile-api') {
    if (req.method!=='POST') return result(res,405,{error:'请求方法不支持'});
    if (!authorized(req)) return result(res,401,{error:'测试访问码不正确'});
    if (String(req.headers['content-type']||'').split(';')[0].toLowerCase()!=='application/json') return result(res,415,{error:'请使用 JSON 请求'});
    try {
      const msg=await body(req);
      if (!msg || !allowed.has(msg.command)) return result(res,400,{error:'未知移动端操作'});
      const reply=await call(msg.command,msg.args || {});
      return result(res,reply.ok?200:409,reply.ok?{value:reply.value}:{error:reply.error});
    } catch(e) { return result(res,400,{error:e.message}); }
  }
  if (req.method!=='GET' && req.method!=='HEAD') return result(res,405,{error:'请求方法不支持'});
  if (url.pathname==='/') { res.writeHead(302,{Location:'/mobile'}); return res.end(); }
  // Serve compiled assets and the mobile shell only. Never serve the checkout or secrets.
  const file = url.pathname==='/mobile' ? 'index.html' : /^(\/assets\/[\w.-]+|\/mobile\/(?:icon\.svg|manifest\.webmanifest|worker\.js))$/.test(url.pathname) ? url.pathname.slice(1) : '';
  if (!file) return result(res,404,{error:'找不到页面'});
  try {
    const content=readFileSync(resolve(dist,file));
    if (file==='mobile/worker.js') res.setHeader('Service-Worker-Allowed','/mobile');
    res.writeHead(200,{'Content-Type': media[extname(file)] || 'application/octet-stream', 'Cache-Control':'no-cache'});
    res.end(req.method==='HEAD'?undefined:content);
  } catch { return result(res,404,{error:'找不到资源'}); }
}
const server = tls ? https({cert:readFileSync(cert),key:readFileSync(key)},handle) : http(handle);
server.requestTimeout=15_000;
server.listen(port,host,()=>{
  console.log('测试移动入口：'+(tls?'https':'http')+'://'+host+':'+port+'/mobile');
  console.log('访问码文件：'+codePath);
});
for (const signal of ['SIGINT','SIGTERM']) process.on(signal,()=>{server.close();stop(Error('服务已关闭'));});
