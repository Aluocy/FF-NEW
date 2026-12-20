import csv
import json
from pathlib import Path
import os
from shutil import rmtree
from uuid import uuid4
import unittest
import zipfile

from desktop_bridge import dispatch, LocalError
from offline_manager import HEADERS, MEMBERS, write


class DesktopBridgeTests(unittest.TestCase):
    def test_fresh_project_and_nested_account_round_trip(self):
        base = Path.cwd() / ('jc-desktop-test-' + uuid4().hex)
        project = base / '原版 JC'
        project.mkdir(parents=True)
        self.addCleanup(rmtree, base)
        (project / 'jctrans_collect.py').touch()
        (project / '开始使用.cmd').touch()
        test = base / 'test'
        call = lambda kind, **args: dispatch(test, dict(kind=kind, **args))
        saved = call('setProject', source=str(project))
        self.assertIsNone(saved['active'])
        self.assertEqual(saved['project'], dict(path=str(project), launchers=['menu']))
        self.assertEqual(call('projectLauncher', launcher='menu'), str(project / '开始使用.cmd'))
        self.assertEqual(call('scan', source=str(project)), [])
        self.assertFalse((project / 'data').exists())
        folder = call('create', name='First')
        profile = folder['active']
        archive = Path(folder['profilePath'])
        self.assertEqual(archive, test / 'data' / 'offline' / 'profiles' / profile / 'sources')

        csv_path = base / 'authorized.csv'
        with csv_path.open('w', encoding='utf-8', newline='') as stream:
            csv.writer(stream).writerows([['compUid', *HEADERS],
                                         ['csv-only', 'Example CSV', '', 'Rep', '', 'csv@example.test', '', '', '']])
        call('importCsv', profile=profile, country='Brazil', path=str(csv_path))

        account = project / 'data' / 'accounts' / ('account-' + 'a'*24)
        old_account = project / 'data' / 'accounts' / ('session-' + 'b'*12)
        write(account / 'resume-profile.json', {'name': '独立账号 A'})
        job = account / 'account-runs' / ('b'*24)
        old_job = old_account / 'account-runs' / job.name
        query = {'countryId': 76, 'advCodeList': ['air'], 'vipCodeList': ['a', 'b', 'c', 'd']}
        country = {'id': 76, 'nameCn': '巴西', 'nameEn': 'Brazil'}
        report = {'auth_mode':'session', 'country':country, 'query':query, 'membership_names':sorted(MEMBERS)}

        def state(uids):
            details = {}
            for uid in uids:
                record = {'compUid': uid, 'countryId': '76', 'advCodeList': ['air'], 'vipListVoList': [{'code':'a'}]}
                data = {'compUid': uid, 'nameEn': uid, 'userInfoVoList': [{'email': uid + '@example.test'}]}
                details[uid] = dict(record=record, data=data, checked_at='2026-12-19T10:00:00+00:00')
            return dict(query=query, details=details)

        for path in (job, old_job):
            write(path / 'result.json', report)
            write(path / 'state.json', state(['first']))
        a, b = call('scan', source=str(project))
        self.assertEqual(a['account'], '独立账号 A')
        self.assertNotEqual(a['id'], b['id'])
        self.assertEqual(call('scan', source=str(account)), [a])
        self.assertEqual(call('scan', source=str(project / 'data')), [a, b])
        saved = call('claim', source=str(project), profile=profile, sameAccount=True, ids=[a['id'], b['id']])
        self.assertEqual([(c['id'], c['companies']) for c in saved['countries']], [('76', 2)])
        # CSV can still be imported under either name after the official country ID becomes known.
        call('importCsv', profile=profile, country='Brazil', path=str(csv_path))
        self.assertEqual(call('scan', source=str(project)), [])

        write(job / 'state.json', state(['second']))
        original = (job / 'state.json').read_bytes()
        update, = call('scan', source=str(account / 'account-runs'))
        self.assertEqual((update['id'], update['update'], update['companies']), (a['id'], True, 2))
        call('create', name='Second folder')
        self.assertEqual(call('scan', source=str(project)), [])
        call('select', profile=profile)
        saved = call('claim', source=str(account), profile=profile, sameAccount=True, ids=[update['id']])
        self.assertEqual(saved['countries'][0]['companies'], 3)
        self.assertEqual((job / 'state.json').read_bytes(), original)
        self.assertEqual(call('scan', source=str(project)), [])
        self.assertEqual(len(list(archive.glob('account-runs__*.json'))), 2)

    def test_source_is_read_only_and_exports_are_per_profile(self):
        parent=Path(os.environ.get('CHIMON_JC_TEST_TMP',Path.cwd())).resolve()
        base=parent/('jc-desktop-test-'+uuid4().hex)
        base.mkdir()
        self.addCleanup(rmtree,base)
        source, test = base / 'original', base / 'test'
        job = source / 'data' / 'runs' / ('a' * 16)
        query = {'countryId': 76, 'advCodeList': ['air'], 'vipCodeList': ['a', 'b', 'c', 'd']}
        country = {'id': 76, 'nameCn': '巴西', 'nameEn': 'Brazil', 'shortCode': 'BR'}
        record = {'compUid': 'ex1', 'countryId': '76', 'advCodeList': ['air'], 'vipListVoList': [{'code':'a'}], 'compName':'Example A'}
        write(job / 'result.json', {'auth_mode':'session', 'country':country, 'query':query, 'membership_names':sorted(MEMBERS)})
        write(job / 'state.json', {'query':query, 'details':{}, 'matched_total':2, 'pages':{'1':{'records':[record]}}})
        original = {p.relative_to(source):p.read_bytes() for p in source.rglob('*.json')}
        call = lambda kind, **args: dispatch(test, dict(kind=kind, **args))
        first = call('create', name='First')['active']
        scan = call('scan', source=str(source))
        self.assertEqual(len(scan),1)
        self.assertEqual(scan[0]['pending'],1)
        with self.assertRaises(LocalError):
            call('claim', source=str(source), profile=first, sameAccount=False, ids=[scan[0]['id']])
        claimed = call('claim', source=str(source), profile=first, sameAccount=True, ids=[scan[0]['id']])
        self.assertEqual(claimed['countries'][0]['pending'],1)
        selection = dict(profile=first, country=claimed['countries'][0]['id'], page=1)
        remaining = call('companyList', pendingOnly=True, **selection)
        self.assertEqual(remaining['rows'], [dict(id='ex1', name='Example A', pending=True)])
        old_preview = call('previewExport', **selection)
        self.assertEqual(old_preview['rows'], [])
        csv_file = base / 'authorized.csv'
        with csv_file.open('w', encoding='utf-8-sig', newline='') as f:
            csv.writer(f).writerows([['compUid', *HEADERS], ['ex1','Example A','0001','Sample','','example@example.test','','','']])
        added = call('importCsv',profile=first,path=str(csv_file),country='巴西')
        self.assertEqual(added['companies'],1)
        self.assertEqual(call('companyList', pendingOnly=True, **selection)['rows'], [])
        self.assertEqual(call('companyList', pendingOnly=False, **selection)['rows'],
                         [dict(id='ex1', name='Example A', pending=False)])
        target=base/'chosen.xlsx'
        preview = call('previewExport', **selection)
        self.assertEqual(preview['headers'], HEADERS)
        self.assertIn('example@example.test', preview['rows'][0])
        self.assertFalse(target.exists())
        self.assertFalse(target.with_suffix('.status.json').exists())
        with self.assertRaisesRegex(LocalError, '重新预览'):
            call('export', profile=first, country=selection['country'], path=str(target), revision=old_preview['revision'])
        self.assertFalse(target.exists())
        exported = call('export',profile=first,country=selection['country'],path=str(target),revision=preview['revision'])
        path = Path(exported['path'])
        self.assertEqual(path,target)
        with zipfile.ZipFile(path) as document:
            self.assertIn(b'example@example.test',document.read('xl/worksheets/sheet1.xml'))
        self.assertEqual(json.loads(path.with_suffix('.status.json').read_text(encoding='utf-8'))['pending'],[])
        self.assertEqual({p.relative_to(source):p.read_bytes() for p in source.rglob('*.json')},original)
        second = call('create', name='Second')['active']
        self.assertNotEqual(first,second)
        self.assertEqual(call('overview')['countries'],[])
        with self.assertRaises(LocalError):
            call('companyList', pendingOnly=False, **selection)
        self.assertEqual(call('scan',source=str(source)),[])
        self.assertEqual(call('select',profile=first)['countries'][0]['companies'],1)

    def test_company_list_paginates_known_records(self):
        parent = Path(os.environ.get('CHIMON_JC_TEST_TMP', Path.cwd())).resolve()
        base = parent / ('jc-desktop-test-' + uuid4().hex)
        base.mkdir()
        self.addCleanup(rmtree, base)
        call = lambda kind, **args: dispatch(base / 'test', dict(kind=kind, **args))
        profile = call('create', name='Pagination')['active']
        csv_file = base / 'authorized.csv'
        with csv_file.open('w', encoding='utf-8', newline='') as f:
            writer = csv.writer(f)
            writer.writerow(['compUid', *HEADERS])
            for n in range(26, 0, -1):
                writer.writerow([f'id-{n:02}', f'Example {n:02}', '', '', '', '', '', '', ''])
        country = call('importCsv', profile=profile, path=str(csv_file), country='巴西')['overview']['countries'][0]['id']
        page = call('companyList', profile=profile, country=country, pendingOnly=True, page=1)
        self.assertEqual((page['total'], page['pages'], len(page['rows'])), (26, 2, 25))
        self.assertEqual(page['rows'][0]['id'], 'id-01')
        last = call('companyList', profile=profile, country=country, pendingOnly=True, page=99)
        self.assertEqual((last['page'], [row['id'] for row in last['rows']]), (2, ['id-26']))


if __name__ == '__main__':
    unittest.main()
