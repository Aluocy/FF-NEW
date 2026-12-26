export const offlineQuote = location.pathname === '/offline-quote.html';
export const mobile = location.pathname === '/mobile'||offlineQuote;
let accessCode = '';
export function setMobileCode(value:string) { accessCode=value.trim(); }
export async function mobileInvoke<T=unknown>(command:string,args:Record<string,unknown>={}):Promise<T> {
  const response = await fetch('/mobile-api',{
    method:'POST',
    headers:{'Content-Type':'application/json','Authorization':'Bearer '+accessCode},
    body:JSON.stringify({command,args}),
    cache:'no-store',
  });
  const result=await response.json() as {value:T;error?:string};
  if(!response.ok)throw new Error(result.error || '无法连接本机测试服务');
  return result.value;
}
