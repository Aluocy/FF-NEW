"""Dependency-free OOXML export for the distributable application."""
import json
import re
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape, quoteattr

HEADERS = ['公司名','member ID','姓名','职位','邮箱','电话','wechat','whatsapp']
XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
NS = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'

def text(value):
    value = '' if value is None else str(value)
    return re.sub(r'[\x00-\x08\x0b\x0c\x0e-\x1f\ud800-\udfff\ufffe\uffff]', '', value)[:32767]

def col(index):
    result = ''
    while index:
        index, remainder = divmod(index-1,26)
        result = chr(65+remainder)+result
    return result

def sheet(headers, rows, widths, freeze=1):
    if len(rows) > 1048575: raise ValueError('Excel 行数超过单表上限。')
    last = col(len(headers))
    out = [XML, f'<worksheet xmlns="{NS}"><dimension ref="A1:{last}{len(rows)+1}"/>',
           '<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" xSplit="2" topLeftCell="C2" activePane="bottomRight" state="frozen"/></sheetView></sheetViews>',
           '<sheetFormatPr defaultRowHeight="28"/><cols>']
    out += [f'<col min="{i}" max="{i}" width="{w}" customWidth="1"/>' for i,w in enumerate(widths,1)]
    out.append('</cols><sheetData>')
    for r, values in enumerate([headers]+rows, 1):
        out.append(f'<row r="{r}"' + (' ht="32" customHeight="1"' if r==1 else '') + '>')
        for c, value in enumerate(values,1):
            # All imported values are inline strings, including IDs, phone numbers and =text.
            style = 1 if r==1 else (2 if r%2==0 else 0)
            out.append(f'<c r="{col(c)}{r}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{escape(text(value))}</t></is></c>')
        out.append('</row>')
    out += ['</sheetData>',f'<autoFilter ref="A1:{last}{len(rows)+1}"/>',
            '<pageMargins left="0.25" right="0.25" top="0.5" bottom="0.5" header="0.3" footer="0.3"/></worksheet>']
    return ''.join(out)

def export_xlsx(result_file, output, render=False):
    if isinstance(result_file, dict): data=result_file
    else: data=json.loads(Path(result_file).read_text(encoding='utf-8-sig'))
    main = [[row.get(h,'') for h in HEADERS] for row in data['rows']]
    audit_headers = ['公司名','member ID','姓名','详情页','邮箱状态','电话状态','wechat状态','whatsapp状态']
    audit = [[row.get(h,'') for h in audit_headers] for row in data.get('field_status',[])]
    audit.append(['导出说明', '', '', data.get('source_note', '仅包含本地会话有权获得的返回值。星号表示服务端脱敏，空白表示未返回。'), '', '', '', ''])
    audit.append(['范围', '', '', f"{data.get('company_count',0)} 家 / 匹配 {data.get('matched_total','未知')} 家；完整：{data.get('scope_complete',False)}", '', '', '', ''])
    audit.append(['导出时间', '', '', data.get('exported_at',''), '', '', '', ''])
    worksheets = [sheet(HEADERS,main,[42,17,25,28,42,26,25,25]), sheet(audit_headers,audit,[42,17,25,65,20,20,20,20])]
    types = XML + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>' + ''.join(f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>' for i in (1,2)) + '</Types>'
    relns='http://schemas.openxmlformats.org/package/2006/relationships'
    docns='http://schemas.openxmlformats.org/officeDocument/2006/relationships'
    package=XML+f'<Relationships xmlns="{relns}"><Relationship Id="rId1" Type="{docns}/officeDocument" Target="xl/workbook.xml"/></Relationships>'
    workbook=XML+f'<workbook xmlns="{NS}" xmlns:r="{docns}"><bookViews><workbookView/></bookViews><sheets><sheet name="联系方式" sheetId="1" r:id="rId1"/><sheet name="来源与状态" sheetId="2" r:id="rId2"/></sheets></workbook>'
    relations=XML+f'<Relationships xmlns="{relns}">'+''.join(f'<Relationship Id="rId{i}" Type="{docns}/worksheet" Target="worksheets/sheet{i}.xml"/>' for i in (1,2))+f'<Relationship Id="rId3" Type="{docns}/styles" Target="styles.xml"/></Relationships>'
    styles=XML+f'<styleSheet xmlns="{NS}"><fonts count="2"><font><sz val="11"/><name val="Microsoft YaHei"/><color rgb="FF203346"/></font><font><b/><sz val="11"/><name val="Microsoft YaHei"/><color rgb="FFFFFFFF"/></font></fonts><fills count="4"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FF173C57"/><bgColor indexed="64"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFF0F5F9"/><bgColor indexed="64"/></patternFill></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="49" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment vertical="center" wrapText="1"/></xf><xf numFmtId="49" fontId="1" fillId="2" borderId="0" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment vertical="center" wrapText="1"/></xf><xf numFmtId="49" fontId="0" fillId="3" borderId="0" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment vertical="center" wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>'
    output=Path(output); output.parent.mkdir(parents=True,exist_ok=True)
    temp=output.with_name(output.name+'.tmp')
    with zipfile.ZipFile(temp,'w',zipfile.ZIP_DEFLATED) as z:
        for name,content in [('[Content_Types].xml',types),('_rels/.rels',package),('xl/workbook.xml',workbook),('xl/_rels/workbook.xml.rels',relations),('xl/styles.xml',styles)]: z.writestr(name,content)
        for i,content in enumerate(worksheets,1): z.writestr(f'xl/worksheets/sheet{i}.xml',content)
    temp.replace(output)
