// Save/close waits for clipboard image decoding already started in this WebView.
const clipboardWork=new Set<Promise<unknown>>();

export function trackPaste(work:Promise<unknown>){
  clipboardWork.add(work);
  void work.then(()=>clipboardWork.delete(work),()=>clipboardWork.delete(work));
}

export async function finishPastes(){
  await Promise.allSettled([...clipboardWork]);
}
