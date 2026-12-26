"""Offline account folders and checkpoint recovery; no browser or network dependency."""
import argparse
import csv
import hashlib
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import sys
from uuid import uuid4

from xlsx_export import HEADERS, export_xlsx

VERSION = '2.1.6'
BASE = Path(__file__).resolve().parent
CONTACTS = {'邮箱': 'email', '电话': 'mobile', 'wechat': 'wechat', 'whatsapp': 'whatsapp'}
MEMBERS = {'JC Elite', 'JC Premium', 'JC Rising', 'JC Projects'}
UID = re.compile(r'[A-Za-z0-9_-]{1,100}')
PROFILE_ID = re.compile(r'[0-9a-f]{32}')
KEY = re.compile(r'(?:runs/[0-9a-f]{16}(?:-[0-9]{20})?|account-runs/[0-9a-f]{24})')
MASK = re.compile(r'\*{2,}|＊{2,}|[xX]{5,}')
COUNTRY_FIELDS = ('nameCn', 'nameEn', 'shortCode', 'fullnameCn', 'fullnameEn')


class LocalError(Exception):
    pass


def text(value):
    if value is None:
        return ''
    if not isinstance(value, (str, int, float)):
        raise ValueError('invalid scalar')
    return str(value).strip()


def stamped():
    return datetime.now(timezone.utc).isoformat(timespec='microseconds')


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f'.{path.name}.{uuid4().hex}.tmp')
    try:
        with temp.open('x', encoding='utf-8') as stream:
            json.dump(value, stream, indent=2, ensure_ascii=False)
            stream.flush()
            os.fsync(stream.fileno())
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


def field_status(value):
    return '未返回' if not value else '已脱敏' if MASK.search(value) else '有值（未核验）'


def clean_rows(rows, uid):
    if not rows:
        return None
    values, checks, seen = [], [], set()
    for row in rows:
        row = {h: text(row.get(h)) for h in HEADERS}
        if not row['公司名']:
            return None
        signature = tuple(row.values())
        if signature in seen:
            continue
        seen.add(signature)
        audit = {h: row[h] for h in ('公司名', 'member ID', '姓名')}
        audit['详情页'] = f'https://www.jctrans.com/cn/company/{uid}/'
        audit.update({h + '状态': field_status(row[h]) for h in CONTACTS})
        values.append(row)
        checks.append(audit)
    if not any(row[h] for row in values for h in CONTACTS):
        return None
    if any(check[h + '状态'] == '已脱敏' for check in checks for h in CONTACTS):
        return None
    return {'rows': values, 'field_status': checks}


def record_uid(record, query):
    uid = text(record.get('compUid') or record.get('uid'))
    if (UID.fullmatch(uid) and text(record.get('countryId')) == text(query['countryId'])
            and set(query['advCodeList']).issubset(record.get('advCodeList') or [])
            and set(query['vipCodeList']).intersection(row['code'] for row in record.get('vipListVoList') or [])):
        return uid
    return None


def verified(uid, entry, query):
    record, detail = entry['record'], entry['data']
    if record_uid(record, query) != uid or text(detail.get('compUid')) != uid:
        return None
    name = text(detail.get('nameCn') or detail.get('nameEn') or record.get('compNameCn') or record.get('compName'))
    common = {'公司名': name, 'member ID': text(detail.get('memberCode'))}
    rows, people = [], set()
    contacts = detail.get('userInfoVoList') or []
    if not isinstance(contacts, list):
        return None
    for contact in contacts:
        row = {**common, '姓名': text(contact.get('nameCn') or contact.get('nameEn')),
               '职位': text(contact.get('jobTitleCn') or contact.get('jobTitleEn')),
               **{h: text(contact.get(k)) for h, k in CONTACTS.items()}}
        area, phone = text(contact.get('areaCode')), row['电话']
        if area and phone and not phone.startswith(('+', '00')):
            row['电话'] = '+' + area.lstrip('+') + ' ' + phone
        person = text(contact.get('userId'))
        if person and person in people:
            continue
        if person:
            people.add(person)
        rows.append(row)
    result = clean_rows(rows, uid)
    date = datetime.fromisoformat(entry['checked_at'])
    if result is not None and date.tzinfo is not None:
        result['checked_at'] = date.astimezone(timezone.utc).isoformat(timespec='microseconds')
        return result
    return None


def recover(report, state):
    meta, query = report['country'], state['query']
    if (report['auth_mode'] != 'session' or report.get('query') != query
            or text(meta.get('id')) != text(query['countryId'])
            or set(report.get('membership_names', [])) != MEMBERS
            or len(query['vipCodeList']) != 4 or len(query['advCodeList']) != 1):
        raise LocalError('旧任务的国家或筛选不一致，已跳过。')
    country = {k: text(meta.get(k)) for k in COUNTRY_FIELDS}
    country['id'] = text(meta['id'])
    if not country['id'] or not (country['nameCn'] or country['nameEn']):
        raise LocalError('旧任务缺少国家标识，已跳过。')
    known, companies = {}, {}
    for block in state.get('pages', {}).values():
        for record in block.get('records', []):
            uid = record_uid(record, query)
            if uid:
                known[uid] = text(record.get('compNameCn') or record.get('compName'))
    for uid, entry in state.get('details', {}).items():
        try:
            record = entry['record']
            if record_uid(record, query) != uid:
                continue
            known[uid] = text(record.get('compNameCn') or record.get('compName'))
            result = verified(uid, entry, query)
            if result is not None:
                companies[uid] = result
        except (KeyError, ValueError, AttributeError, TypeError):
            continue
    total = state.get('matched_total') or report.get('matched_total')
    return {'country': country, 'known': known, 'companies': companies,
            'reported_total': total if type(total) is int and total >= 0 else None}


class Store:
    def __init__(self, root, archive_root=None):
        self.root = Path(root)
        self.base = Path(archive_root) if archive_root else self.root / 'data' / 'offline'
        self.index = self.base / 'profiles.json'

    def load(self):
        if not self.index.exists():
            return {'version': 1, 'active': None, 'profiles': {}, 'claims': {}}
        try:
            index = read(self.index)
            profiles, claims = index['profiles'], index['claims']
            if (index['version'] != 1 or not isinstance(profiles, dict) or not isinstance(claims, dict)
                    or (index['active'] is not None and index['active'] not in profiles)
                    or any(not PROFILE_ID.fullmatch(pid) or not isinstance(label, str) or not label
                           for pid, label in profiles.items())
                    or any(not KEY.fullmatch(key) or pid not in profiles for key, pid in claims.items())):
                raise ValueError
            return index
        except (KeyError, ValueError, TypeError):
            raise LocalError('档案索引损坏；请检查备份。') from None

    def select(self, index, label=None, pid=None):
        if label is not None:
            label = label.strip()
            if not 1 <= len(label) <= 48 or not label.isprintable():
                raise LocalError('请输入 1 到 48 个可显示字符作为本机档案名称。')
            if any(label.casefold() == name.casefold() for name in index['profiles'].values()):
                raise LocalError('这个名称已有档案，请直接选择。')
            pid = uuid4().hex
            index['profiles'][pid] = label
        if pid not in index['profiles']:
            raise LocalError('请选择有效的档案。')
        index['active'] = pid
        write(self.index, index)
        return pid

    def sources_path(self, pid):
        return self.base / 'profiles' / pid / 'sources'

    def candidates(self, index):
        for kind in ('account-runs', 'runs'):
            for file in sorted((self.root / 'data' / kind).glob('*/result.json')):
                key = f'{kind}/{file.parent.name}'
                if not KEY.fullmatch(key) or key in index['claims']:
                    continue
                try:
                    snapshot = recover(read(file), read(file.with_name('state.json')))
                except (LocalError, OSError, ValueError, KeyError, AttributeError, TypeError):
                    continue
                yield key, snapshot

    def claim(self, index, selected):
        pid = self.require(index)
        if not selected or any(not KEY.fullmatch(key) or key in index['claims'] for key in selected):
            raise LocalError('旧任务不可认领；请重新查看待认领列表。')
        for key, snapshot in selected.items():
            write(self.sources_path(pid) / self.filename(key), snapshot)
            index['claims'][key] = pid
        write(self.index, index)

    @staticmethod
    def filename(key):
        return key.replace('/', '__') + '.json'

    @staticmethod
    def require(index):
        if index['active'] is None:
            raise LocalError('请先选菜单 7 新建或切换本机档案。')
        return index['active']

    def snapshots(self, index):
        pid = self.require(index)
        folder = self.sources_path(pid)
        claimed = [folder / self.filename(key) for key, owner in index['claims'].items() if owner == pid]
        for path in claimed + sorted(folder.glob('local-*.json')):
            yield read(path)

    def import_csv(self, index, path, country_text):
        pid = self.require(index)
        if path.suffix.lower() != '.csv':
            raise LocalError('请选择平台允许下载或有权使用的 CSV 文件。')
        country = resolve_country(list(self.snapshots(index)), country_text, strict=False)
        grouped = {}
        with path.open('r', encoding='utf-8-sig', newline='') as stream:
            reader = csv.DictReader(stream)
            if not reader.fieldnames or not set(['compUid', *HEADERS]).issubset(reader.fieldnames):
                raise LocalError('CSV 缺少 compUid 或八个联系方式表头；请按使用说明整理。')
            for row in reader:
                uid = text(row.get('compUid'))
                if not UID.fullmatch(uid):
                    raise LocalError('CSV 中存在缺少公司 ID 或 ID 格式无效的记录。')
                grouped.setdefault(uid, []).append(row)
        if not grouped:
            raise LocalError('CSV 没有可导入的记录。')
        companies, known = {}, {}
        for uid, rows in grouped.items():
            names = {text(row.get('公司名')) for row in rows if text(row.get('公司名'))}
            ids = {text(row.get('member ID')) for row in rows if text(row.get('member ID'))}
            if len(names) != 1 or len(ids) > 1:
                raise LocalError('同一公司 ID 对应多个公司名或会员号，已取消导入。')
            known[uid] = next(iter(names))
            result = clean_rows(rows, uid)
            if result is not None:
                companies[uid] = {**result, 'checked_at': stamped()}
        write(self.sources_path(pid) / f'local-{uuid4().hex}.json',
              {'country': country, 'known': known, 'companies': companies, 'reported_total': None})
        return len(companies), len(known)


def country_name(country):
    return country['nameCn'] or country['nameEn']


def country_id(country):
    return country['id'] or 'local:' + country_name(country).casefold()


def aliases(country):
    return {country[k].casefold() for k in COUNTRY_FIELDS if country.get(k)}


def resolve_country(snapshots, term, strict=True):
    term = term.strip()
    if not term or not term.isprintable() or len(term) > 80:
        raise LocalError('请输入有效的国家／区域名称。')
    found = {country_id(s['country']): s['country'] for s in snapshots if term.casefold() in aliases(s['country'])}
    official = [country for country in found.values() if country['id']]
    if len(official) == 1:
        return official[0]
    if len(found) == 1:
        return next(iter(found.values()))
    if found or strict:
        raise LocalError('没有唯一匹配的档案内国家，请先选菜单 1 查看。')
    return {**dict.fromkeys(COUNTRY_FIELDS, ''), 'nameCn': term, 'id': ''}


def merge(snapshots, country):
    key, known, companies, totals = country_id(country), {}, {}, []
    for snapshot in snapshots:
        if country_id(snapshot['country']) != key:
            continue
        known.update(snapshot['known'])
        for uid, detail in snapshot['companies'].items():
            if uid not in companies or detail['checked_at'] > companies[uid]['checked_at']:
                companies[uid] = detail
        if snapshot['reported_total'] is not None:
            totals.append(snapshot['reported_total'])
    return known, companies, max(totals, default=None)


def workbook_payload(snapshots, country_entry):
    known, companies, total = merge(snapshots, country_entry)
    ordered = sorted(companies, key=lambda uid: (companies[uid]['rows'][0]['公司名'].casefold(), uid))
    rows = [row for uid in ordered for row in companies[uid]['rows']]
    checks = [row for uid in ordered for row in companies[uid]['field_status']]
    pending = sorted(set(known) - set(companies))
    return {'company_count': len(companies), 'matched_total': total if total is not None else '未知',
            'scope_complete': '未联网验证', 'known_company_count': len(known),
            'pending': [{'compUid': uid, '公司名': known[uid]} for uid in pending],
            'field_status': checks, 'rows': rows}


def export(store, index, country_entry, snapshots, destination=None, prepared=None):
    pid = store.require(index)
    payload = workbook_payload(snapshots, country_entry) if prepared is None else prepared
    key = hashlib.sha256(country_id(country_entry).encode()).hexdigest()[:12]
    label = re.sub(r'[^\w-]+', '_', country_name(country_entry)).strip('_.') or '国家'
    output = destination if destination is not None else store.root / 'outputs' / 'offline' / pid / f'{label}_{key}_本地进度.xlsx'
    status = {k: v for k, v in payload.items() if k != 'rows'}
    status['exported_at'] = stamped()
    export_xlsx({**status, 'rows': payload['rows'], 'source_note': '来自当前档案认领的本地断点或授权 CSV；未联网验证。'}, output)
    write(output.with_suffix('.status.json'), status)
    total = status['matched_total']
    return output, status['company_count'], len(status['pending']), total if isinstance(total, int) else None


def main(argv=None, root=BASE, ask=input, say=print):
    parser = argparse.ArgumentParser(description='JCtrans 本地档案整理')
    parser.add_argument('action', choices=['list', 'export', 'doctor', 'select', 'claim', 'csv', 'menu'])
    args = parser.parse_args(argv)
    store = Store(root)
    action = args.action
    if action == 'menu':
        return menu(root, ask, say)
    index = store.load()
    if action == 'doctor':
        say(f'本地档案整理 {VERSION}｜Python {sys.version.split()[0]}｜环境检测完成；未连接网站。')
        return 0
    if action == 'select':
        profiles = list(index['profiles'].items())
        for i, (pid, label) in enumerate(profiles, 1):
            say(f'{i}. {label}' + ('（当前）' if pid == index['active'] else ''))
        answer = ask('输入档案序号、新建，或输入 0 返回：').strip()
        if answer in ('', '0'):
            return 0
        if answer == '新建':
            pid = store.select(index, label=ask('请输入档案简称（例如 公司账号 A）：'))
        elif re.fullmatch(r'[1-9][0-9]{0,6}', answer) and int(answer) <= len(profiles):
            pid = store.select(index, pid=profiles[int(answer) - 1][0])
        else:
            raise LocalError('档案序号无效。')
        say('当前本机档案：' + index['profiles'][pid])
        return 0
    pid = store.require(index)
    say('当前本机档案：' + index['profiles'][pid])
    if action == 'claim':
        candidates = list(store.candidates(index))
        if not candidates:
            say('没有待认领的旧断点。')
            return 0
        for i, (key, snapshot) in enumerate(candidates, 1):
            generation = '2.1.5' if key.startswith('account-runs/') else '旧版'
            say(f'{i}. {country_name(snapshot["country"])} · {generation} · {len(snapshot["companies"])} 家可复用')
        line = ask('输入确属此档案的序号（如 1,2；输入 0 返回）：').strip()
        if line in ('', '0'):
            return 0
        picks = [s.strip() for s in line.replace('，', ',').split(',')]
        if any(not re.fullmatch(r'[1-9][0-9]{0,6}', x) or int(x) > len(candidates) for x in picks):
            raise LocalError('旧任务序号无效。')
        if ask('确认这些断点属于当前档案，输入 同一账号：').strip() != '同一账号':
            say('已取消，断点归属未修改。')
            return 0
        store.claim(index, dict(candidates[i - 1] for i in sorted({int(x) for x in picks})))
        say('已保存断点归属，原文件保留。')
        return 0
    if action == 'csv':
        country = ask('输入 CSV 所属国家（建议沿用菜单 1 所列名称；回车取消）：').strip()
        if not country:
            return 0
        path = ask('粘贴授权 CSV 的完整路径（回车取消）：').strip().strip('"')
        if not path:
            return 0
        valid, known = store.import_csv(index, Path(path), country)
        say(f'已导入 {known} 家，其中 {valid} 家联系方式通过本地校验。')
        return 0
    snapshots = list(store.snapshots(index))
    if action == 'list':
        countries = {country_id(s['country']): s['country'] for s in snapshots}
        for country in countries.values():
            known, companies, total = merge(snapshots, country)
            say(f'{country_name(country)}：可复用 {len(companies)} 家；已知待补 {len(known)-len(companies)} 家；旧名单总数 {total if total is not None else "未知"}。')
        if not countries:
            say('当前档案暂无资料。可在菜单 8 认领旧断点，或在菜单 9 导入授权 CSV。')
    elif action == 'export':
        term = ask('请输入国家（例如 马来西亚，回车取消）：').strip()
        if term:
            path, count, pending, _ = export(store, index, resolve_country(snapshots, term), snapshots)
            say(f'已导出 {count} 家公司；已知待补 {pending} 家。')
            say('输出：' + str(path))
    return 0


ACTIONS = {'1': 'list', '2': 'export', '3': 'doctor', '7': 'select', '8': 'claim', '9': 'csv'}


def handle(action, root, ask, say):
    try:
        return main([action], root, ask, say)
    except (KeyboardInterrupt, EOFError):
        say('已取消。')
        return 130
    except LocalError as error:
        say(str(error))
        return 2
    except (OSError, ValueError, TypeError, KeyError, AttributeError, csv.Error):
        say('本机文件无法读写或格式异常。请检查路径、文件格式和 Excel 是否占用输出。')
        return 2


def menu(root, ask, say):
    prompt = ('\nJCtrans 本地档案整理 ' + VERSION + '\n'
              '1 查看档案内进度\n2 按国家导出本地进度\n3 检查离线环境\n'
              '7 新建或切换档案\n8 认领本机旧断点\n9 导入授权 CSV\n0 退出')
    while True:
        say(prompt)
        try:
            choice = ask('输入序号：').strip()
        except EOFError:
            return 0
        except KeyboardInterrupt:
            say('已取消；输入 0 退出。')
            continue
        if choice == '0':
            return 0
        if choice in ACTIONS:
            handle(ACTIONS[choice], root, ask, say)
        else:
            say('无效序号，请重新输入。')


if __name__ == '__main__':
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    action = sys.argv[1] if len(sys.argv) == 2 and sys.argv[1] in {*ACTIONS.values(), 'menu'} else None
    raise SystemExit(handle(action, BASE, input, print) if action else main())
