"""Offline integration tests for the packaged December 22 skill bridge."""
import json, os, shutil, subprocess, sys, unittest, uuid
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
BRIDGE=ROOT/'src-tauri/skills/bridge.py'
SCRATCH=ROOT/'src-tauri/target'
SCRATCH.mkdir(exist_ok=True)
os.environ['TEMP']=os.environ['TMP']=str(SCRATCH)
sys.path.insert(0,str(BRIDGE.with_name('spreadsheet_runtime.zip')))
import openpyxl as xl


def call(kind,**payload):
    run=subprocess.run([sys.executable,'-I','-B','-X','utf8',str(BRIDGE)],input=json.dumps({'kind':kind,**payload},ensure_ascii=False),capture_output=True,encoding='utf-8',check=True)
    return json.loads(run.stdout)

def val(kind,**payload):
    res=call(kind,**payload)
    if 'error' in res: raise AssertionError(res['error'])
    return res['value']


class Flows(unittest.TestCase):
    def setUp(self):
        self.home=SCRATCH/('chimon-offline-'+uuid.uuid4().hex); self.home.mkdir()
    def tearDown(self):
        if self.home.parent==SCRATCH and self.home.name.startswith('chimon-offline-'): shutil.rmtree(self.home)
    def book(self,name,groups):
        w=xl.Workbook();w.remove(w.active)
        for s, rows in groups:
            ws=w.create_sheet(s)
            for row in rows: ws.append(row)
        p=self.home/name;w.save(p);return str(p)
    def test_multiple_sheet_modes_and_direct_jc(self):
        p=self.book('partners.xlsx',[('德国',[['Company','Name','Email','Phone','Whatsapp'],['A','', 'One@example.test / TWO@example.test','+49 11 / +49 22',''],['','Dwayne','ONE@example.test','+49 11',None],['B','Bryn',None,None,None]]),('状态',[['公司名','姓名'],['C','Chris']])])
        t=val('inspect',paths=[p],mode='wide'); self.assertEqual(len(t['sheets']),2)
        options={t['sheets'][1]['key']:{'status':True,'country':'法国'}}
        w=val('table',paths=[p],mode='wide',sheets=options);rows=w['tabs'][0]['rows']
        self.assertEqual(len(rows),4);self.assertEqual([r[6] for r in rows],['One@example.test','TWO@example.test','','']);self.assertEqual(rows[-1][1],'法国')
        f=val('table',paths=[p],mode='fafaSingle',sheets=options)
        self.assertEqual([t['total'] for t in f['tabs'][:2]],[2,1]);self.assertEqual(f['tabs'][0]['rows'][0][0],'Partner')
        for mode in ('fafaAudit','fafaRandom'):
            result=val('table',paths=[p],mode=mode,sheets=options,seed=2)
            self.assertEqual(result['tabs'][0]['total'],2)
        n=val('table',paths=[p],mode='number',sheets=options)
        self.assertEqual(len(n['tabs'][0]['rows']),5);self.assertIn('序号1',n['tabs'][0]['rows'][2][7]);self.assertEqual(n['tabs'][0]['rows'][-1][-1],'')
        jc=val('table',paths=[],mode='wide',jcData=[{'country':'韩国','key':'p/k','headers':['公司名','邮箱'],'rows':[['公司','jc@example.test']]}]);self.assertEqual(jc['tabs'][0]['rows'][0][1],'韩国')
        file=self.home/'export.xlsx'
        self.assertIn('error',call('exportTable',paths=[p],mode='wide',onlyDisplay=True,output=str(file),sheets=options));self.assertFalse(file.exists())
        result=val('exportTable',paths=[p],mode='wide',output=str(file),sheets=options,fingerprint=w['fingerprint'])
        wb=xl.load_workbook(result['path']);self.assertEqual(wb.active.freeze_panes,'A2');self.assertEqual(wb.active['Q2'].value,None)
        other=val('exportTable',paths=[p],mode='wide',output=str(file),sheets=options,fingerprint=w['fingerprint']);self.assertNotEqual(other['path'],result['path']);wb.close()
    def test_cleanup_confirmation_stale_and_styles(self):
        baseline=self.book('evidence.xlsx',[('邮件',[['失效的邮箱','理由','新的邮箱','公司','国家'],['old@example.test','邮箱失效','new@example.test','Alpha','英国'],['inq@example.test','明确询价',None,'Alpha','英国']])])
        source=self.book('英国.xlsx',[('名单',[['Dwayne','old@example.test; keep@example.test','英国'],['Riley','inq@example.test','英国']])])
        w=xl.load_workbook(source);w.active['B1'].font=xl.styles.Font(bold=True);w.active['B1'].hyperlink='mailto:old@example.test';w.save(source);w.close()
        dest=self.home/'review';dest.mkdir()
        req=dict(paths=[source],baseline=baseline,baselineType='reference',deleteMode='cell',addMode='append',scope='normal',relation='new',excludeInquiries=False,writeMode='copies')
        p=val('cleanup',**req);self.assertGreaterEqual(p['stats']['拟执行动作'],3)
        self.assertIn('error',call('applyCleanup',**req,output=str(dest),fingerprint='wrong'))
        out=val('applyCleanup',**req,output=str(dest),fingerprint=p['fingerprint']);self.assertEqual(out['updated'],1)
        final=Path(out['folder'])/'清理后'/'英国.xlsx';w=xl.load_workbook(final)
        self.assertTrue(w.active['B1'].font.bold);self.assertIsNone(w.active['B1'].hyperlink);self.assertEqual(w.active['B1'].value,'keep@example.test');self.assertEqual(w.active['B2'].value,'inq@example.test');self.assertEqual(w.active['B3'].value,'new@example.test');w.close()
        orig=xl.load_workbook(source);self.assertIn('old@',orig.active['B1'].value);orig.close()
    def test_content_export_and_matrix_rejection(self):
        catalog=val('contentCatalog');self.assertEqual(sum(p['mode']=='short' for p in catalog['presets']),2);self.assertEqual(sum(p['mode']=='long' for p in catalog['presets']),17)
        i={'message':"Hi {name}, I'm Zeya from CHIMON.\nWe quote ICN from URC and XIY.\nCould you share the cargo weight?",'cn':'你好。','words':'cargo = 货物','grammar':'1. 问候\n2. 主语\n3. 谓语\n4. 疑问句'}
        ctx=dict(mode='ice',country='韩国',origins='URC/XIY',destinations='ICN',count=1,items=[i]);c=val('checkContent',**ctx); self.assertTrue(c['valid'],c['errors'])
        self.assertFalse(val('checkContent',**{**ctx,'origins':'URC/XIY/CKG'})['valid'])
        self.assertFalse(val('checkContent',**{**ctx,'country':'埃及'})['valid'])
        exp=val('exportContent',**ctx,output=str(self.home));wb=xl.load_workbook(exp['path']);self.assertEqual(wb.active['A1'].value,i['message']);self.assertEqual(wb.active.max_column,4);wb.close()
    def test_short_and_quote_segmentation(self):
        intro="Here's Zeya from CHIMON (www.chimon.com.cn)."
        a={'title':'WE and ICN departures for your next shipment','paragraphs':['Dear {{name}},','WE takes cargo into ICN on D2 and D5. JC ID: 158928. Send your carton dimensions and I will provide a quotation so you can compare the cost with your current airline. '+intro]}
        b={'title':'ICN uplift with WE and regular ICN delivery','paragraphs':['Dear {{name}},','Looking for a second option on the ICN lane? Ask me for a quotation based on your pickup date, commodity and target budget, with WE as the carrier. JC ID: 158928. '+intro]}
        req=dict(mode='short',country='韩国',audience='peer',carrier='WE',destinations='ICN',count=2,items=[a,b]);v=val('checkContent',**req);self.assertTrue(v['valid'],v['errors'])
        self.assertIn('ASSISTANCE_NOT_SEPARATED',' '.join(val('checkContent',**req,assistance='need your help')['errors']))
        out=val('exportContent',**req,output=str(self.home));f=Path(out['folder']);self.assertEqual(f.name,'韩国(短)同行自动化');self.assertEqual(len(list((f/'开发-韩国(短)同行').glob('*.docx'))),2)
        old=val('importBatch',titleFile=out['path'],docDir=str(f/'开发-韩国(短)同行'));self.assertEqual(old['items'][0]['title'],a['title'])

if __name__=='__main__':unittest.main(verbosity=2)
