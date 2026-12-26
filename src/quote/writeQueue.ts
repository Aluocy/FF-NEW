export type DraftWrite = 'saved' | 'failed';

export function closeWithLegacyHost(destroy: () => Promise<unknown>, nativeClose: () => Promise<unknown>) {
  return async () => {
    try { await destroy(); }
    catch (error) {
      // An older development host can still load the current Vite frontend.
      // A failed write or an archive busy error must always keep the window open.
      if ((error instanceof Error?error.message:String(error)).trim().toLowerCase()!=='command finish_desktop_close not found') throw error;
      await nativeClose();
    }
  };
}

export function createDesktopClose(prepare: () => Promise<boolean>, destroy: () => Promise<unknown>, report: (message: string) => void, setBusy: (value:boolean) => void = () => {}, timeoutMs=15000) {
  let closing = false;
  const timedOut=Symbol('desktop-close-timeout');
  return async () => {
    if (closing) return;
    closing = true;
    setBusy(true);
    report('');
    let destroyed = false;
    let timer:ReturnType<typeof setTimeout>|undefined;
    try {
      const ready=await Promise.race([prepare(),new Promise<symbol>(resolve=>{timer=setTimeout(()=>resolve(timedOut),timeoutMs);})]);
      if (ready===timedOut) {
        report('等待保存超时，工作台仍然打开。请检查提示后重试关闭。');
        return;
      }
      if (ready!==true) {
        report('还有内容未保存。请检查悬浮窗或询盘中的提示，保存后再关闭。');
        return;
      }
      await destroy();
      destroyed = true;
    } catch (error) {
      report(String(error));
    } finally { if(timer!==undefined)clearTimeout(timer);if(!destroyed){ closing = false; setBusy(false); } }
  };
}

// Keep an explicit save, autosave and final flush in order even if one rejects.
export function createWriteQueue<T>() {
  let tail = Promise.resolve();
  return (write: () => Promise<T>): Promise<T> => {
    const result = tail.then(write);
    tail = result.then(() => {}, () => {});
    return result;
  };
}
export function singleFlight<T>(run: () => Promise<T>) {
  let pending: Promise<T> | undefined;
  return () => {
    if(!pending) pending=Promise.resolve().then(run).finally(()=>{pending=undefined});
    return pending;
  };
}

type FloatResult = DraftWrite | 'unconfirmed';

export function collectFloatWrites() {
  const results = new Map<string, DraftWrite>();
  let check = () => {};
  return {
    receive(label: string, result: DraftWrite) { results.set(label, result); check(); },
    wait(expected: string[], timeout: number): Promise<FloatResult[]> {
      return new Promise(resolve => {
        const finish = () => {
          clearTimeout(timer);
          check = () => {};
          resolve(expected.map(label => results.get(label) ?? 'unconfirmed'));
        };
        const timer = setTimeout(finish, timeout);
        check = () => { if (expected.every(label => results.has(label))) finish(); };
        check();
      });
    },
  };
}
