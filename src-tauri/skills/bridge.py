"""JSON boundary for the integrated WorkBuddy business rules."""
import datetime, json, os, shutil, sys, uuid
from contextlib import contextmanager
from pathlib import Path
sys.path[:0]=[str(Path(__file__).parent),str(Path(__file__).with_name('spreadsheet_runtime.zip'))]
from tables import add, file_list, intake, make, norm, txt, xl
import cleanup, content

@contextmanager
def stage_in(parent):
    # The selected destination inherits its own ACL. Do not replace it with
    # the owner-only 0700 ACL used by Python 3.13+ TemporaryDirectory on Windows.
    root=Path(parent).resolve(); tmp=root/('.chimon-'+uuid.uuid4().hex)
    tmp.mkdir()
    try: yield tmp
    finally:
        if tmp.parent==root and tmp.name.startswith('.chimon-'): shutil.rmtree(tmp)

def publish_tree(stage,final):
    # Reserve the name without overwriting any existing delivery.
    final.mkdir()
    try:
        for src in sorted(stage.rglob('*')):
            dst=final/src.relative_to(stage)
            if src.is_dir(): dst.mkdir(exist_ok=True)
            else:
                dst.parent.mkdir(parents=True,exist_ok=True)
                with dst.open('xb') as target, src.open('rb') as data: shutil.copyfileobj(data,target)
    except Exception:
        shutil.rmtree(final)
        raise


def output_path(s,ext=None):
    p=Path(s or '')
    if not p.is_absolute() or (ext and (p.suffix.lower()!=ext or not p.parent.is_dir())) or (not ext and not p.is_dir()): raise ValueError('请在界面选择有效的本地保存位置。')
    return p

def new_path(p):
    if not p.exists(): return p
    stamp=datetime.datetime.now().strftime('%Y%m%d_%H%M%S'); i=0
    while True:
        candidate=p.with_name(p.stem+'_'+stamp+(f'_{i}' if i else '')+p.suffix)
        if not candidate.exists(): return candidate
        i+=1

def save_book(wb,p):
    # Write and read back in a sibling temporary file before publishing without overwrite.
    with stage_in(p.parent) as tmp:
        staged=tmp/p.name; wb.save(staged)
        check=xl.load_workbook(staged,read_only=True,data_only=True)
        try:
            if check.sheetnames!=wb.sheetnames: raise ValueError('导出工作表回读校验失败。')
            for out,src in zip(check,wb):
                rendered=list(out.values) if src._cells else []
                expected=[tuple((None if v=='' else v) for v in row) for row in src.values] if src._cells else []
                if rendered!=expected: raise ValueError('导出表格回读数据不一致：'+out.title)
        finally: check.close()
        final=new_path(p)
        if os.name=='nt': staged.rename(final)
        else: os.link(staged,final)
    return str(final)

def view(wb,meta,r):
    size=max(1,min(100,int(r.get('limit',40)))); page=max(1,int(r.get('page',1)))
    tabs=[]
    for ws in wb:
        first=1+(1 if ws.title in meta.get('headerSheets',[]) else 0); total=max(0,ws.max_row-first+1) if ws._cells else 0
        start=first+(page-1)*size
        values=[[txt(c.value) for c in row] for row in ws.iter_rows(min_row=start,max_row=min(ws.max_row,start+size-1))] if start<=ws.max_row and total else []
        tabs.append(dict(name=ws.title,columns=meta.get('layouts',{}).get(ws.title,[]),total=total,rows=values))
    return {**meta,'tabs':tabs,'page':page,'limit':size}

def table(r,kind):
    if kind=='inspect': return intake(r,True)
    wb,meta=make(r)
    if kind=='table': return view(wb,meta,r)
    if r.get('onlyDisplay'): raise ValueError('仅展示结果时不能导出。')
    if r.get('fingerprint')!=meta['fingerprint']: raise ValueError('请先预览；来源数据变化后须重新预览。')
    p=output_path(r.get('output'),'.xlsx')
    if r['paths'] and any(x==p.resolve() for x in file_list(r['paths'])): raise ValueError('不能覆盖源文件。')
    return {'path':save_book(wb,p),'stats':meta['stats']}

def clean(r,kind):
    plan=cleanup.hunt(r); wb=cleanup.report(plan,r)
    if kind=='cleanup': return view(wb,dict(fingerprint=plan['fingerprint'],layouts={w.title:[txt(x.value) for x in w[1]] for w in list(wb)[:3]},headerSheets=[w.title for w in list(wb)[:3]],stats={'工作簿':len(plan['files']),'候选记录':len(plan['records']),'拟执行动作':len(plan['ops']),'需核对':len(plan['review'])}),r)
    if r.get('onlyDisplay') or r.get('fingerprint')!=plan['fingerprint']: raise ValueError('请先预览并确认当前清理计划；源资料或规则已改变时必须重新预览。')
    mode=r.get('writeMode'); root=output_path(r.get('output')); final=new_path(root/'客户资源清理')
    if mode not in ('report','copies','replace'): raise ValueError('请选择如何保存清理结果。')
    if any(root==p or root.is_relative_to(p) for raw in r['paths'] for p in [Path(raw).resolve()] if p.is_dir()): raise ValueError('清理结果目录不能放在输入目录内。')
    with stage_in(root) as tmp:
        stage=tmp/'work'; stage.mkdir(); written=cleanup.apply(plan,r,stage)
        wb.save(stage/'客户清理记录.xlsx'); verify=xl.load_workbook(stage/'客户清理记录.xlsx',read_only=True); verify.close()
        publish_tree(stage,final)
    if mode=='replace':
        done=[]
        try:
            for p,rel in written:
                if cleanup.digest(p)!=plan['state'][str(p)]: raise ValueError('源文件已改变：'+p.name)
                with stage_in(p.parent) as tmp:
                    stage=tmp/p.name; shutil.copy2(final/'清理后'/rel,stage); os.replace(stage,p)
                done.append((p,rel))
        except Exception as e:
            failed=[]
            for p,rel in reversed(done):
                try:
                    with stage_in(p.parent) as tmp:
                        stage=tmp/p.name; shutil.copy2(final/'原件备份'/rel,stage); os.replace(stage,p)
                except OSError: failed.append(str(p))
            raise ValueError(f'未能完成原件更新：{e}。备份目录：{final}'+('；以下文件需要手动恢复：'+', '.join(failed) if failed else '；已回滚已更新的原件。')) from e
    return {'path':str(final/'客户清理记录.xlsx'),'folder':str(final),'updated':len(written)}

def main(r):
    k=r.get('kind')
    if k in ('inspect','table','exportTable'): return table(r,k)
    if k in ('cleanup','applyCleanup'): return clean(r,k)
    if k=='contentCatalog': return content.catalog()
    if k=='loadPreset': return content.preset(r.get('id'))
    if k=='importBatch': return content.old_batch(r)
    if k=='generationPrompt': return content.generation(r)
    if k=='checkContent': return content.check(r)
    if k=='exportContent':
        if r.get('onlyDisplay'): raise ValueError('仅展示结果时不能导出。')
        result=content.check(r)
        if not result['valid']: return result
        root=output_path(r.get('output'))
        if r['mode']=='ice':
            wb=content.make_wa(result); p=root/(result['country']+'whatsapp破冰文案.xlsx')
            return {**result,'path':save_book(wb,p)}
        final=root/(result['core']+'自动化')
        if final.exists(): raise ValueError('这个目录已有同名批次。请选择另一根目录，或先移动原批次。')
        with stage_in(root) as tmp:
            stage=tmp/'batch'; stage.mkdir(); xlsx=content.stage_letters(r,result,stage); publish_tree(stage,final)
        return {**result,'path':str(final/xlsx),'folder':str(final)}
    if k=='exportPriceSource':
        if r.get('onlyDisplay'): raise ValueError('仅展示结果时不能导出。')
        p=new_path(output_path(r.get('output'),'.xlsx')); raw=next((content.LONG/'references').glob('*.xlsx')).read_bytes()
        with p.open('xb') as f: f.write(raw)
        return {'path':str(p)}
    raise ValueError('未知的工作台操作。')

if __name__=='__main__':
    try: print(json.dumps({'value':main(json.load(sys.stdin))},ensure_ascii=False,default=txt))
    except (Exception,SystemExit) as exc: print(json.dumps({'error':str(exc) or type(exc).__name__},ensure_ascii=False))

