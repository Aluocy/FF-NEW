import csv, hashlib, io, json, random, re, unicodedata
from collections import Counter, defaultdict
from copy import copy
from pathlib import Path
import openpyxl as xl
from openpyxl.styles import Alignment, Font
from openpyxl.utils import get_column_letter

ALIASES = {
 '国家':'国家|国家地区|国籍|country|countryregion', '公司名称':'公司名称|公司名|公司|company|companyname|comapny',
 'member ID':'memberid|会员号|会员编号|wcaid|jcid|id', '姓名':'姓名|称呼|联系人|联系人姓名|name|client|cilent|contact|contactname',
 '职位':'职位|职务|头衔|position|jobtitle|title', '邮箱':'邮箱|电子邮箱|邮件地址|邮件|email|emailaddress|emails|mail',
 '电话':'电话|电话号码|手机|手机号|phone|telephone|tel|moblie|mobile|号码', 'Whatsapp':'whatsapp|wa|wtsapp|whatsapp号码',
 'WeChat':'微信|微信号|wechat', '传真':'传真|fax', '紧急电话':'紧急电话|emergencyphone', '网站':'网站|官网|website|web', 'Skype':'skype'}
COLS = '序号|国家|公司名称|member ID|姓名|职位|邮箱|电话|WeChat|Whatsapp|传真|紧急电话|网站|Skype|源头文件|开发信内容|开发信标题'.split('|')
WA = '序号|公司名称|member ID|姓名|职位|邮箱|号码|去重|WeChat|传真|紧急电话|网站|Skype|添加情况'.split('|')
FAFA = ['姓名','邮箱','国家']
HEAD = {a:f for f, aa in ALIASES.items() for a in aa.split('|')}
MAIL = re.compile(r"[a-z0-9.!#$%&'*+/=?^_{}|~-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)+", re.I|re.ASCII)

def txt(v): return '' if v is None else str(v)
def norm(v): return unicodedata.normalize('NFKC', txt(v)).strip().casefold()
def hkey(v): return re.sub(r'[\W_]+','',norm(v))
def emails(v):
    s=txt(v)
    if s.count('@')>1: s=re.sub(r'(@[^\s,;；，、|/]+)[/|](?=[^\s/|]+@)',r'\1 ',s)
    return MAIL.findall(s)
def numbers(v): return [p.strip() for p in re.split(r'[,，;；、|/\r\n]+',txt(v)) if p.strip()]
def put(c,v):
    c.value = None if v=='' else v
    if isinstance(v,str) and v.startswith('='): c.data_type='s'
def add(ws, vals):
    row=ws.max_row+1 if ws._cells else 1
    for i,v in enumerate(vals,1): put(ws.cell(row,i),v)
    return row

def read_text(path):
    data=path.read_bytes()
    enc=('utf-16','utf-8-sig','gb18030') if data.startswith((b'\xff\xfe',b'\xfe\xff')) else ('utf-8-sig','gb18030')
    for e in enc:
        try: return data.decode(e)
        except UnicodeError: pass
    raise ValueError('无法识别文件编码：'+path.name)

def sheets(path, legacy=None):
    ext=path.suffix.lower()
    if ext=='.xls':
        if not legacy: raise ValueError('旧版 XLS 读取数据缺失。')
        for name, rows in json.loads(Path(legacy).read_text(encoding='utf-8')): yield name,rows,None
    elif ext in ('.csv','.tsv'):
        yield path.stem,list(csv.reader(io.StringIO(read_text(path)),delimiter='\t' if ext=='.tsv' else ',')),None
    elif ext in ('.xlsx','.xlsm'):
        wb=xl.load_workbook(path,data_only=True)
        try:
            for ws in wb:
                if ws.max_row*ws.max_column>4_000_000: raise ValueError('工作表过大：'+ws.title)
                yield ws.title,list(ws.values),ws
        finally: wb.close()
    else: raise ValueError('不支持的文件：'+path.name)

def schema(rows, opts=None):
    opts=opts or {}; best=(0,0); hi=-1; cols={}
    for i,row in enumerate(rows[:12]):
        if any(emails(v) for v in row): continue
        m={HEAD[k]:j for j,v in enumerate(row) if (k:=hkey(v)) in HEAD}
        score=(int(bool(set(m)&{'邮箱','电话','Whatsapp'})),len(m))
        if score>best: best=score; hi=i; cols=m
    if hi<0:
        if any(len(row)>1 and emails(row[1]) for row in rows[:30]): cols=dict(zip(FAFA,range(3)))
        else:
            for row in rows[:30]:
                j=next((j for j,v in enumerate(row) if emails(v)),None)
                if j is not None: cols['邮箱']=j; break
    if opts.get('header') is not None: hi=max(-1,int(opts['header'])-1)
    for f,c in opts.get('columns',{}).items():
        if f in ALIASES and int(c)>0: cols[f]=int(c)-1
    return hi,cols

def file_list(paths):
    out=[]
    def sort(p):
        s=re.fullmatch(r'(.*?)-(\d+)',p.stem.casefold())
        return (0,int(s[2]),s[1]) if s else (1,0,p.stem.casefold())
    for raw in paths:
        p=Path(raw)
        if not p.is_absolute() or not p.exists(): raise ValueError('请选择存在的本地文件或文件夹。')
        if p.is_dir():
            out.extend(sorted((x for x in p.iterdir() if x.is_file() and not x.name.startswith(('~$','.')) and x.suffix.lower() in ('.xlsx','.xlsm','.xls','.csv','.tsv')),key=sort))
        else: out.append(p)
    out=list(dict.fromkeys(x.resolve() for x in out))
    if not out or len(out)>300 or any(x.stat().st_size>80_000_000 for x in out): raise ValueError('请选择 1–300 份有效表格，每份不超过 80 MB。')
    return out

def input_groups(r):
    if r['paths']:
        for path in file_list(r['paths']):
            yield path,((name,rows,ws,None) for name,rows,ws in sheets(path,r.get('legacy',{}).get(str(path).casefold())))
    for item in r.get('jcData',[]):
        yield Path('JC资料夹'),[(item['country'],[item['headers'],*item['rows']],None,item['key'])]

def intake(r, inspect=False):
    info=[]; records=[]; styles={}; warnings=[]
    for path,group in input_groups(r):
        for name,rows,ws,jc in group:
            key=str(path)+' | '+(jc or name); opt=r.get('sheets',{}).get(key,{}); hi,m=schema(rows,opt)
            info.append(dict(key=key,file=path.name,sheet=name,header=hi+1,columns={f:c+1 for f,c in m.items()}, headers=[txt(v) for v in rows[hi]] if 0<=hi<len(rows) else [], count=max(0,len(rows)-hi-1)))
            if inspect or opt.get('include') is False: continue
            status=opt.get('status',False)
            if not status and (not m or (r['mode']=='number' and not set(m)&{'电话','Whatsapp'})):
                warnings.append(f'{path.name} | {name}：请确认列映射或标记为状态表。'); continue
            if ws is not None and not styles:
                for f,c in m.items():
                    if c>=ws.max_column: continue
                    attrs=('font','fill','border','alignment','protection','number_format')
                    styles[f]=(ws.column_dimensions[get_column_letter(c+1)].width, [tuple(copy(getattr(ws.cell(max(1,n),c+1),a)) for a in attrs) for n in (hi+1,hi+2)])
                styles['_freeze']=ws.freeze_panes
            start=max(0,hi+1+int(opt.get('skip') or 0)); company=''; member=''
            for idx,row in enumerate(rows[start:],start+1):
                if not any(norm(v) for v in row): continue
                if not status and hi>=0 and norm(row[0]) and not any(norm(v) for v in row[1:]): company=member=''; continue
                d={f:row[c] for f,c in m.items() if 0<=c<len(row) and (not status or f in ('公司名称','member ID','姓名','国家'))}
                if norm(d.get('公司名称')):
                    if norm(d['公司名称'])!=norm(company): member=''
                    company=d['公司名称']
                elif company: d['公司名称']=company
                if norm(d.get('member ID')): member=d['member ID']
                elif member and r['mode'] in ('number','wide'): d['member ID']=member
                generic=re.fullmatch(r'Sheet\s*\d+|联系方式|来源与状态|状态|联系人|名单|去重主表',name,re.I)
                fallback=path.stem if generic else name
                d.update({'国家':opt.get('country') or d.get('国家') or r.get('country') or fallback,'源头文件':path.name+' | '+name,'_file':path.name,'_path':str(path),'_row':idx})
                records.append(d)
    if inspect: return {'sheets':info}
    if warnings and not r.get('skipUnmapped'): raise ValueError('\n'.join(warnings[:16]))
    if not records: raise ValueError('没有可处理的联系人记录。')
    return records,styles,warnings,info

def label(wb):
    from openpyxl.packaging.custom import StringProperty
    if 'AIGC_Generated' not in wb.custom_doc_props.names:
        wb.custom_doc_props.append(StringProperty(name='AIGC_Generated',value='CHIMON'))

def fingerprint(wb):
    digest=hashlib.sha256()
    for w in wb:
        digest.update(w.title.encode())
        for row in w.values if w._cells else (): digest.update(json.dumps(row,default=txt,ensure_ascii=False).encode())
    return digest.hexdigest()

def apply_reference(wb,path):
    p=Path(path)
    if not p.is_absolute() or p.suffix.lower()!='.xlsx' or not p.is_file() or p.stat().st_size>80_000_000: raise ValueError('请选择一份现有 Excel 成品用作样式参考。')
    ref=xl.load_workbook(p)
    try:
        for ws in wb:
            if ws.title not in ref and ws!=wb.active: continue
            sample=ref[ws.title] if ws.title in ref else ref.active
            if not sample._cells: continue
            for j in range(1,ws.max_column+1):
                if j>sample.max_column: continue
                key=get_column_letter(j); ws.column_dimensions[key].width=sample.column_dimensions[key].width
                cell=sample.cell(1,j)
                for i in range(1,ws.max_row+1):
                    c=ws.cell(i,j)
                    for a in ('font','fill','border','alignment','number_format','protection'): setattr(c,a,copy(getattr(cell,a)))
                    if c.font.bold: c.font=copy(c.font); c.font=Font(name=c.font.name,size=c.font.sz,bold=False,italic=c.font.italic,color=c.font.color)
            for i in range(1,ws.max_row+1): ws.row_dimensions[i].height=sample.row_dimensions[1].height
    finally: ref.close()

def fill_fafa(r):
    paths=file_list(r['paths'])
    if len(paths)!=1 or paths[0].suffix.lower()!='.xlsx': raise ValueError('请添加一份已经做好的发发 Excel。')
    p=paths[0]; wb=xl.load_workbook(p); count=0; layouts={}
    for ws in wb:
        if ws.title not in ('去重主表','重复记录核对表') and ws!=wb.active: continue
        if ws.title=='统计': continue
        layouts[ws.title]=FAFA+(['重复来源文件','首次出现来源文件','重复来源行号','原始来源行号'][:max(0,ws.max_column-3)] if ws.max_column>3 else [])
        if ws.max_column<2: continue
        for row in ws.iter_rows(min_col=1,max_col=2):
            if emails(row[1].value) and not norm(row[0].value): put(row[0],'Partner');count+=1
    return wb,{'stats':{'Partner 填充':count},'layouts':layouts,'name':p.stem+'-补称呼.xlsx','fingerprint':fingerprint(wb)}


def make(r):
    if r['mode']=='fafaFill': return fill_fafa(r)
    src,styles,warnings,info=intake(r); mode=r['mode']; out=[]; dup=[]; seen={}; after=partners=multi=0
    if mode=='fafaSingle' and len({x['_path'] for x in src})>1: raise ValueError('单表模式只接收一个源文件，请改用合并核对版。')
    raw=Counter(); blank=Counter(); invalid=0
    for rec in src:
        raw[rec['_path']]+=1; es=emails(rec.get('邮箱')); multi+=len(es)>1
        if not es: blank[rec['_path']]+=1; invalid+=bool(norm(rec.get('邮箱')))
        tel=numbers(rec.get('电话')); wa=numbers(rec.get('Whatsapp'))
        if mode=='number' and r.get('emergency'): wa+=numbers(rec.get('紧急电话'))
        fields=({'邮箱':es,'电话':tel,'Whatsapp':wa} if mode=='wide' else {'邮箱':es,'号码':tel+wa} if mode=='number' else {'邮箱':es})
        n=max(1,*(len(a) for a in fields.values())); after+=n
        for i in range(n):
            d={**rec,**{f:a[i] if i<len(a) else None for f,a in fields.items()}}
            if mode in ('wide','number') and not es and i==0: d['邮箱']=rec.get('邮箱')
            if mode.startswith('fafa'):
                if not d['邮箱']: continue
                if not norm(d.get('姓名')): d['姓名']='Partner'; partners+=1
            k=norm(d.get('邮箱')) if es else ''
            if mode=='number':
                k=''.join(c for c in unicodedata.normalize('NFKC',txt(d.get('号码'))) if c.isdecimal()); d['序号']=len(out)+1
                if k and k in seen and not r.get('keepNumbers'):
                    p=seen[k]; same=all(re.sub(r'\s+','',norm(d.get(f)))==re.sub(r'\s+','',norm(p.get(f))) for f in ('公司名称','姓名'))
                    d['去重']=f"同公司同人：与序号{p['序号']} {txt(p.get('姓名'))} 的号码重复" if same else f"与序号{p['序号']} {txt(p.get('公司名称'))} - {txt(p.get('姓名'))} 的号码重复"
                    d['号码']=None; dup.append((d,p))
                elif k: seen.setdefault(k,d)
                out.append(d)
            elif k and k in seen: dup.append((d,seen[k]))
            else:
                if k: seen[k]=d
                out.append(d)
    if mode=='wide':
        groups=defaultdict(list)
        for d in out: groups[d['国家']].append(d)
        order=list(dict.fromkeys((r.get('countryOrder') or [])+list(groups)))
        out=[d for c in order for d in groups[c]]
        for i,d in enumerate(out,1):
            d['序号']=i
            for f in ('传真','紧急电话','网站','Skype','开发信内容','开发信标题'): d[f]=None
    if mode=='fafaRandom': random.Random(r.get('seed')).shuffle(out)
    wb=xl.Workbook(); ws=wb.active
    columns=COLS if mode=='wide' else WA if mode=='number' else FAFA
    ws.title='客户总表' if mode=='wide' else 'WhatsApp号码' if mode=='number' else '去重主表'
    if mode in ('wide','number'): add(ws,columns)
    for d in out: add(ws,[d.get(f) for f in columns])
    for i,f in enumerate(columns,1):
        dim=ws.column_dimensions[get_column_letter(i)]
        inherited=styles.get('电话' if f=='号码' else f) if mode=='number' else None
        dim.width=(7,14,48,24,32,36,42,32,18,18,28,32,42,28,62,40,30)[i-1] if mode=='wide' else (inherited[0] if inherited else 40 if f=='去重' else 20) if mode=='number' else (30,41,17)[i-1] if mode=='fafaRandom' else (15,26,11)[i-1]
        if inherited:
            for n in range(1,ws.max_row+1):
                for a,v in zip(('font','fill','border','alignment','protection','number_format'),inherited[1][min(n-1,1)]): setattr(ws.cell(n,i),a,v)
    if mode=='wide':
        for row in ws.iter_rows():
            h=row[0].row==1; ws.row_dimensions[row[0].row].height=30 if h else 25
            for c in row: c.font=Font(name='Arial',size=10,bold=h); c.alignment=Alignment(horizontal='center' if h else None,vertical='center',wrap_text=True)
    if mode=='fafaRandom' and ws._cells:
        for row in ws.iter_rows():
            for i,c in enumerate(row): c.font=Font(name='Times New Roman' if i<2 else '宋体',size=10); c.alignment=Alignment(vertical='center')
    if mode in ('wide','number'):
        ws.freeze_panes=(styles.get('_freeze') or 'A2') if mode=='number' else 'A2'
        ws.auto_filter.ref=f'A1:{get_column_letter(len(columns))}{ws.max_row}'
        ws.sheet_view.topLeftCell='A1'; ws.sheet_view.zoomScale=100
    stats={'源行数':len(src),'拆分后':after,'拆分增量':after-len(src),'重复数':len(dup),'重复组数':len({id(p) for x,p in dup}),
           '空邮箱源行':sum(blank.values()),'多邮箱单元格':multi,'无法识别的邮箱记录':invalid,'Partner 填充':partners,'输出行数':len(out)}
    layouts={ws.title:columns}
    if mode=='wide': stats['保留空邮箱']=sum(not norm(x.get('邮箱')) for x in out)
    if mode=='number':
        stats['无号码源行']=sum(not(numbers(x.get('电话')) or numbers(x.get('Whatsapp')) or (r.get('emergency') and numbers(x.get('紧急电话')))) for x in src)
        stats['同公司同人重复']=sum(txt(x.get('去重')).startswith('同公司同人') for x,p in dup)
    if mode in ('fafaSingle','fafaAudit'):
        check=wb.create_sheet('重复记录核对表'); layouts[check.title]=FAFA+['重复来源文件','首次出现来源文件','重复来源行号']+(['原始来源行号'] if mode=='fafaSingle' else [])
        for x,p in dup: add(check,[x.get(f) for f in FAFA]+[x['_file'],p['_file'],x['_row']]+([p['_row']] if mode=='fafaSingle' else []))
        st=wb.create_sheet('统计'); layouts[st.title]=['指标','数值']
        wins=Counter(x['_path'] for x in out); losses=Counter(x['_path'] for x,p in dup)
        for p,n in raw.items():
            for k,v in [('源文件',Path(p).name),('数据行数',n),('拆分后记录数',wins[p]+losses[p]),('去重贡献（新增邮箱）',wins[p]),('重复行数',losses[p]),('空邮箱行数',blank[p])]: add(st,[k,v])
        for k,v in [('合并总行数',len(src)),('去重后主表行数',len(out)),('去除重复行数',len(dup)),('涉及重复邮箱数',stats['重复组数']),('空邮箱过滤行数',sum(blank.values())),('含多邮箱单元格数',multi),('空白姓名填Partner行数',partners)]: add(st,[k,v])
        for tab in wb:
            for row in tab.iter_rows() if tab._cells else ():
                tab.row_dimensions[row[0].row].height=15
                for c in row: c.font=Font(name='Calibri',size=11);c.alignment=Alignment(vertical='center')
    if mode.startswith('fafa') and r.get('referenceFile'): apply_reference(wb,r['referenceFile'])
    label(wb)
    p=Path(r['paths'][0]) if r['paths'] else Path(info[0]['sheet']); stem=p.name if p.is_dir() else p.stem
    if norm(stem) in ('origin','原始','原始文件','归纳前','源文件','source','raw','input'): stem=p.parent.name
    if mode=='fafaSingle': stem=re.sub(r'-?\d+$','',stem) or stem
    chosen=[x for x in info if r.get('sheets',{}).get(x['key'],{}).get('include') is not False]
    sheet_prefix=re.sub(r'[\\/:*?"<>|]','_',chosen[0]['sheet'])+'-' if mode=='number' and len(chosen)==1 and len(info)>1 else ''
    name=stem+'发发联系人-邮件'+('-核对版' if r.get('auditSuffix') else '') if mode.startswith('fafa') else '客户整合总表' if mode=='wide' else sheet_prefix+'WhatsApp-'+stem
    return wb,{'stats':stats,'countries':dict(Counter(txt(x.get('国家')) for x in out)),'warnings':warnings,'name':name+'.xlsx','layouts':layouts,'fingerprint':fingerprint(wb),'headerSheets':[ws.title] if mode in ('wide','number') else []}
