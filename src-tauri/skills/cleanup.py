"""Evidence-driven cleanup. Preview never writes customer files."""
import hashlib, importlib.util, json, re, shutil
from collections import defaultdict, Counter
from copy import copy
from pathlib import Path
from tables import MAIL, add, emails, label, norm, put, read_text, schema, sheets, txt, xl

RULE='cleanup-2026-12-22'
P=Path(__file__).parent/'customer-resource-cleanup/scripts/extract_from_mails.py'
s=importlib.util.spec_from_file_location('extract_from_mails',P); ext=importlib.util.module_from_spec(s); s.loader.exec_module(ext)
KINDS={'bounce':'失效邮箱','inquiry':'已有询盘','new':'新增联系方式','name':'修正称呼'}
SKIP=('.ref','备份','副本','_backup','test')
DERIVED=('整理','核对版','统计','收件箱','询盘邮件','去重表','号码去重')
POOL=('全邮箱','全量','全邮件')
TECHNICAL=re.compile(r'5\.7\.\d+|message[- ]id|spam|virus|blocked|mailbox (?:is )?full|策略拦截|技术退信|邮箱已满',re.I)
UNKNOWN_ADDRESS=re.compile(r'5\.1\.1|no (?:such )?mailbox|user unknown|地址不存在|收件人不存在',re.I)

def digest(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for b in iter(lambda:f.read(1<<20),b''): h.update(b)
    return h.hexdigest()

def mail_items(path,kind):
    if not path.is_absolute() or not path.is_file() or path.stat().st_size>80_000_000: raise ValueError('请选择不超过 80 MB 的基准表。')
    if kind=='reference':
        out=[]
        aliases={'旧邮箱':('旧邮箱','失效邮箱','失效的邮箱','原邮箱','邮箱','email'), '新邮箱':('新邮箱','新的邮箱','替代邮箱','new email'), '原称呼':('原称呼','旧姓名','原姓名'), '正确姓名':('正确姓名','更正姓名','新姓名'), '状态':('状态','失效状态','reason','理由','原因'),'公司':('公司','公司名称'),'国家':('国家','国籍'),'姓名':('姓名','称呼')}
        for sheet,rows,ws in sheets(path):
            for i,row in enumerate(rows[:12]):
                pos={key:j for key,names in aliases.items() for j,v in enumerate(row) if norm(v) in names}
                if set(pos)&{'旧邮箱','新邮箱'}: break
            else: continue
            for n,row in enumerate(rows[i+1:],i+2):
                d={k:txt(row[j]) for k,j in pos.items() if j<len(row)}
                evidence=f'{path.name} | {sheet} | 第 {n} 行'; status=d.get('状态',''); olds=emails(d.get('旧邮箱','')); news=emails(d.get('新邮箱',''))
                for e in olds:
                    if re.search(r'失效|无效|退信|invalid|bounce|5\.1\.1|^是$|^true$',status,re.I): out.append(('bounce',dict(email=e,need_check=bool(re.search(r'技术|策略|暂时|待核对',status)),evidence=evidence,reason=status)))
                    if re.search(r'明确询价|已有询盘|已询价',status): out.append(('inquiry',dict(email=e,need_check=False,evidence=evidence,reason=status)))
                    if d.get('原称呼') and d.get('正确姓名'): out.append(('name',dict(email=e,old_name=d['原称呼'],new_name=d['正确姓名'],need_check=False,evidence=evidence)))
                for e in news:
                    out.append(('new',dict(type='email',value=e,domain=e.split('@')[-1],need_check=False,evidence=evidence,company=d.get('公司'),country=d.get('国家'),name=d.get('姓名'))))
        if not out: raise ValueError('对照表没有识别到可用记录，请核对旧邮箱、新邮箱或状态列。')
        return out
    if kind=='auto':
        def is_mail(rows):
            keys={norm(c) for c in (rows[0] if rows else [])}
            return bool(keys&{'subject','主题'}) and bool(keys&{'content','正文','body'})
        if not any(is_mail(rows) for _,rows,_ in sheets(path)): return mail_items(path,'reference')
    rows=[]; base=0
    for _,mail_rows,_ in sheets(path):
        if not mail_rows: continue
        h=mail_rows[0]
        subj=ext.find_col(h,'subject','主题'); body=ext.find_col(h,'content','正文','body')
        sender=ext.find_col(h,'from_user','from','发件人'); recipient=ext.find_col(h,'to_user','to','收件人')
        msgid=next((i for i,x in enumerate(h,1) if norm(x) in ('id','编号')),None)
        if not subj or not body: base+=len(mail_rows); continue
        for n,line in enumerate(mail_rows[1:],2):
            def at(col): return txt(line[col-1]) if col and col<=len(line) else ''
            if msgid and at(msgid) and not at(msgid).strip().isdigit(): continue
            rows.append((base+n,at(subj),at(body),at(sender),at(recipient)))
        base+=len(mail_rows)
    if not rows: raise ValueError('没有找到邮件内容，请核对邮件表的 subject / content 列。')
    failure_text={n:body+' '+sub for n,sub,body,_,_ in rows}
    out=[]
    for x in ext.extract_invalid(rows):
        evidence=' '.join(ext.strip_quoted_body(failure_text.get(n,'')) for n in x.get('source_rows',[]))
        if TECHNICAL.search(evidence) and not UNKNOWN_ADDRESS.search(evidence):
            x={**x,'need_check':True,'confidence':'technical','reason':'技术或临时退信，地址未确认失效'}
        out.append(('bounce',x))
    out.extend((k,x) for k,f in [('new',ext.extract_contacts),('name',ext.extract_name_corrections),('inquiry',ext.extract_inquiry_emails)] for x in f(rows))
    return out

def selected_files(r):
    found={}
    for raw in r['paths']:
        p=Path(raw)
        if not p.is_absolute() or not p.exists(): raise ValueError('请重新选择客户文件或目录。')
        if p.is_dir(): pairs=((x,x.relative_to(p)) for x in sorted(p.rglob('*')) if x.is_file() and not x.is_symlink())
        else: pairs=[(p,Path(p.name))]
        for x,rel in pairs:
            if x.suffix.lower() not in ('.xlsx','.xlsm') or x.name.startswith('~$'): continue
            if r.get('scope')!='all' and any(t in str(rel).lower() for t in SKIP): continue
            if r.get('scope')=='finished' and ('origin' in [s.lower() for s in rel.parts] or any(t in x.name for t in DERIVED)): continue
            if x.stat().st_size>80_000_000: raise ValueError('源工作簿大于 80 MB：'+x.name)
            found.setdefault(x.resolve(),rel)
    if not found or len(found)>300: raise ValueError('请选择 1–300 份待清理的客户工作簿。')
    return found

def hunt(r):
    relation=r.get('relation','new'); source=Path(r['baseline']); evidence=mail_items(source,r.get('baselineType') or 'auto'); old=r.get('history')
    source_state={str(source):digest(source)}
    if old and relation!='new':
        old=Path(old); prior=mail_items(old,'reference'); source_state[str(old)]=digest(old)
        def key(k,x): return (k,norm(x.get('email') or x.get('value')),x.get('type',''))
        if relation=='delta':
            old_keys={key(k,x) for k,x in prior}; evidence=[(k,x) for k,x in evidence if key(k,x) not in old_keys]
        else:
            chosen={key(k,x):(k,x) for k,x in evidence}; chosen.update({key(k,x):(k,x) for k,x in prior}); evidence=list(chosen.values())
    files={p:rel for p,rel in selected_files(r).items() if p not in {Path(s).resolve() for s in source_state}}
    if not files: raise ValueError('基准表不能同时作为待清理客户表。')
    allow_inquiry=r.get('excludeInquiries',False)
    blocks={}; names={}; new=[]; review=[]; records=[]; seen=set(); domains=defaultdict(list); host_states={}
    for kind,x in evidence:
        value=txt(x.get('email') or x.get('value')); confidence=x.get('confidence') or ('low' if x.get('need_check') else 'high')
        why=txt(x.get('reason') or x.get('name_source') or KINDS[kind]); item={'type':KINDS[kind],'value':value,'reason':why,'evidence':txt(x.get('evidence')),'confidence':confidence,'original':x}
        records.append(item)
        if not value: continue
        if x.get('need_check') or (kind=='inquiry' and not allow_inquiry): review.append(item); continue
        k=norm(value)
        if kind in ('bounce','inquiry'): blocks.setdefault(k,item)
        if kind=='name': names[k]=x
        if kind=='new': new.append(item)
    ops=[]; logical_sources={}
    # Distinguish identically named inputs from separate folders.
    for p,rel in files.items():
        prefix=''; suffix=1
        while str(Path(prefix)/rel).casefold() in logical_sources:
            suffix+=1; prefix=f'来源{suffix}'
        logical_sources[str(Path(prefix)/rel).casefold()]=p
        files[p]=Path(prefix)/rel
    for p,rel in files.items():
        host_states[str(p)]=digest(p)
        wb=xl.load_workbook(p,keep_vba=p.suffix.lower()=='.xlsm')
        try:
            for ws in wb:
                if ws.max_row*ws.max_column>4_000_000: raise ValueError(f'工作表过大：{p.name} / {ws.title}')
                hi,m=schema(list(ws.values)); ecol=m.get('邮箱')
                for i in range(hi+2,ws.max_row+1):
                    row=ws[i]; mail_cell=row[ecol] if ecol is not None and ecol<len(row) else None
                    raw=txt(mail_cell.value) if mail_cell else ''; es=emails(raw); all_keys={norm(e) for e in es}; seen.update(all_keys)
                    doomed=all_keys&blocks.keys(); allowed=all_keys-doomed
                    if doomed and mail_cell:
                        after=MAIL.sub(lambda m: '' if norm(m[0]) in doomed else m[0],raw)
                        after=re.sub(r'mailto:(?=\s|[;；,，]|$)','',after,flags=re.I)
                        after=re.sub(r'[;；,，]\s*(?:[;；,，]\s*)+','; ',after).strip(' ;；,，/|、\n\r\t')
                        op='row' if r.get('deleteMode')=='row' else 'cell'
                        if r.get('deleteMode')=='clear': after=''
                        marks=[blocks[e] for e in sorted(doomed)]
                        ops.append(dict(kind=op,file=str(p),relative=str(rel),sheet=ws.title,row=i,col=mail_cell.column,before=raw,after=after,
                                        reason=' / '.join(dict.fromkeys(x['type'] for x in marks)),evidence=' / '.join(x['evidence'] for x in marks)))
                    if doomed and r.get('deleteMode')=='row': continue
                    for c in row:
                        hyp=c.hyperlink
                        if hyp and hyp.target and hyp.target.lower().startswith('mailto:') and set(map(norm,emails(hyp.target)))&blocks.keys():
                            ops.append(dict(kind='link',file=str(p),relative=str(rel),sheet=ws.title,row=i,col=c.column,before=hyp.target,after='',reason='移除残留 mailto 超链接',evidence=''))
                        if c is not mail_cell and 'mailto:' in txt(c.value).lower() and set(map(norm,emails(c.value)))&blocks.keys() and c.data_type!='f':
                            before=txt(c.value); after=MAIL.sub(lambda x:'' if norm(x[0]) in blocks else x[0],before); after=re.sub(r'mailto:(?=\s|[;；,，]|$)','',after,flags=re.I).strip(' ;；,，')
                            ops.append(dict(kind='cell',file=str(p),relative=str(rel),sheet=ws.title,row=i,col=c.column,before=before,after=after,reason='移除残留退信或已询盘地址',evidence=''))
                    n=m.get('姓名'); found=[names[e] for e in sorted(allowed) if e in names]
                    if n is not None and len({norm(x['new_name']) for x in found})==1 and found:
                        x=found[0]; c=row[n]; cur=norm(c.value)
                        if cur in ('','partner','合作伙伴',norm(x.get('old_name'))) and cur!=norm(x.get('new_name')):
                            ops.append(dict(kind='name',file=str(p),relative=str(rel),sheet=ws.title,row=i,col=c.column,before=txt(c.value),after=x['new_name'],reason='根据对方回信修正称呼',evidence=txt(x.get('evidence'))))
                    for e in allowed:
                        dom=e.rsplit('@',1)[-1]
                        country=txt(row[m['国家']].value) if '国家' in m else ''
                        domains[dom].append((p,rel,ws.title,i,m,country))
        finally: wb.close()
    grouped=defaultdict(dict)
    for item in new:
        x=item['original']; k=x.get('source_row')
        if k is not None and x.get('type') in ('phone','whatsapp'):
            grouped[k].setdefault(x['type'],[]).append(txt(x.get('value')))
    for item in new:
        x=item['original']; ev=norm(item['value']); dom=txt(x.get('domain') or ev.rsplit('@',1)[-1]); candidates=domains[dom]
        if r.get('addMode')=='log' or x.get('type')!='email' or not candidates or ev in seen or ev in blocks:
            if x.get('type')=='email' and ev not in seen: review.append(item)
            continue
        good=[c for c in candidates if not any(v in str(c[1]) for v in DERIVED)]
        country=norm(x.get('country')); exact=[c for c in good if country and (norm(c[5])==country or country==norm(c[2]) or country in norm(c[1]))]
        main=[c for c in exact or good if not any(v in str(c[1]) for v in POOL)] or (exact or good or candidates)
        locations=list(dict.fromkeys((c[0],c[2]) for c in main))
        if len(locations)!=1:
            review.append({**item,'reason':item['reason']+'；同域名命中多个工作表，请核对目标'}); continue
        chosen=[main[0]]
        if r.get('addMode')=='append':
            for c in candidates:
                if any(v in str(c[1]) for v in POOL) and (c[0],c[2]) not in {(k[0],k[2]) for k in chosen}: chosen.append(c)
        phones=grouped.get(x.get('source_row'),{})
        for p,rel,w,i,m,_ in chosen:
            fields={'邮箱':item['value'],'公司名称':x.get('company'),'国家':x.get('country'),'姓名':x.get('name'),'电话':'; '.join(phones.get('phone',[])),'Whatsapp':'; '.join(phones.get('whatsapp',[]))}
            ops.append(dict(kind='add' if r.get('addMode')=='append' else 'merge',file=str(p),relative=str(rel),sheet=w,row=i,col=m['邮箱']+1,before='',after=item['value'],reason=item['reason'],evidence=item['evidence'],fields={m[f]+1:v for f,v in fields.items() if f in m and v}))
        seen.add(ev)
    fingerprint=hashlib.sha256(json.dumps([RULE,r.get('deleteMode'),r.get('addMode'),r.get('excludeInquiries'),sorted(host_states.items()),sorted(source_state.items()),ops],ensure_ascii=False,sort_keys=True).encode()).hexdigest()
    return dict(ops=ops,records=records,review=review,files=files,state=host_states,source_state=source_state,fingerprint=fingerprint)



def report(plan,r):
    wb=xl.Workbook(); wb.active.title='清理记录'; review=wb.create_sheet('需核对清单'); ops=wb.create_sheet('改动明细'); info=wb.create_sheet('处理说明')
    for ws,items in ((wb.active,plan['records']),(review,plan['review'])):
        add(ws,['分类','原邮箱或联系方式','新姓名','理由','公司','国家','置信度','证据'])
        for x in items:
            k=x['original']; add(ws,[x['type'],x['value'],k.get('new_name'),x['reason'],k.get('company'),k.get('country'),x['confidence'],x['evidence']])
    add(ops,['源文件','工作表','原行','列','动作','改前','改后','原因','证据'])
    for x in plan['ops']: add(ops,[x['relative'],x['sheet'],x['row'],x['col'],x['kind'],x['before'],x['after'],x['reason'],x['evidence']])
    for k,v in [('规则版本',RULE),('基准文件',Path(r['baseline']).name),('操作',r.get('writeMode') or '预览'),('删除粒度',r.get('deleteMode')),('新增落点',r.get('addMode')),('历史关系',r.get('relation')),('处理范围',r.get('scope')),('工作簿',len(plan['files'])),('候选记录',len(plan['records'])),('实际动作',len(plan['ops'])),('需核对',len(plan['review']))]: add(info,[k,v])
    for ws in list(wb)[:3]: ws.freeze_panes='A2'; ws.auto_filter.ref=ws.dimensions
    for ws in wb:
        for col in 'ABCDEFGHI': ws.column_dimensions[col].width=48 if col in 'BFGHI' else 23
    label(wb); return wb

def apply(plan,r,stage):
    mode=r.get('writeMode'); changes=defaultdict(list)
    if mode=='report': return []
    for x in plan['ops']: changes[Path(x['file'])].append(x)
    written=[]
    for p,rel in plan['files'].items():
        if digest(p)!=plan['state'][str(p)]: raise ValueError('源文件已变化，请重新预览：'+p.name)
        if mode=='replace' or p in changes:
            backup=stage/'原件备份'/rel; backup.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(p,backup)
        if p not in changes: continue
        dest=stage/'清理后'/rel; dest.parent.mkdir(parents=True,exist_ok=True)
        workbook=xl.load_workbook(p,keep_vba=p.suffix.lower()=='.xlsm')
        try:
            deletes=defaultdict(set)
            for x in changes[p]:
                ws=workbook[x['sheet']]; i=x['row']; c=ws.cell(i,x['col']); kind=x['kind']
                if kind=='row': deletes[ws.title].add(i); continue
                if kind=='link':
                    c.hyperlink=None
                    if norm(c.value)==norm(x['before']): put(c,None)
                    continue
                if kind=='add':
                    dst=ws.max_row+1
                    for j in range(1,ws.max_column+1): ws.cell(dst,j)._style=copy(ws.cell(i,j)._style)
                    for j,val in x['fields'].items(): put(ws.cell(dst,j),val)
                elif kind=='merge':
                    for j,val in x['fields'].items():
                        cell=ws.cell(i,j)
                        if j==x['col']:
                            if norm(val) not in set(map(norm,emails(cell.value))): put(cell,'; '.join(v for v in (txt(cell.value),val) if v))
                        elif not norm(cell.value): put(cell,val)
                else: put(c,x['after'])
            for name,rows in deletes.items():
                ws=workbook[name]
                for i in sorted(rows,reverse=True): ws.delete_rows(i)
            workbook.save(dest)
        finally: workbook.close()
        check=xl.load_workbook(dest,keep_vba=p.suffix.lower()=='.xlsm')
        try:
            for x in changes[p]:
                ws=check[x['sheet']]; i=x['row']-sum(j<x['row'] for j in deletes[x['sheet']]); kind=x['kind']
                if kind in ('name','cell') and x['row'] not in deletes[x['sheet']] and txt(ws.cell(i,x['col']).value)!=x['after']:
                    raise ValueError(f'清理回读校验失败：{p.name} / {ws.title} / {i}')
                if kind=='link' and x['row'] not in deletes[x['sheet']] and ws.cell(i,x['col']).hyperlink:
                    raise ValueError(f'退信超链接残留：{p.name} / {ws.title} / {i}')
                if kind in ('add','merge') and not any(norm(x['after']) in set(map(norm,emails(ws.cell(k,x['col']).value))) for k in range(1,ws.max_row+1)):
                    raise ValueError(f'新邮箱回读校验失败：{p.name} / {ws.title}')
        finally: check.close()
        written.append((p,rel))
    return written

