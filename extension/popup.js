const manifest = chrome.runtime.getManifest();
if (manifest.name.endsWith('（测试版）')) {
  const title = 'CHIMON · 浏览器连接（测试版）';
  document.title = title;
  document.querySelector('h1').textContent = title;
}
document.querySelector('#version').textContent=`扩展版本 ${manifest.version}`;
const statusEl=document.querySelector('#status');
async function update(action){try{const r=await chrome.runtime.sendMessage({action});statusEl.textContent=r?.message||'未连接';}catch{statusEl.textContent='浏览器扩展未启动，请重新加载。';}}
for(const id of ['connect','disconnect'])document.querySelector(`#${id}`).addEventListener('click',()=>update(id));
void update('state');setInterval(()=>void update('state'),1800);
