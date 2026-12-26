"""Structured adapter for the offline JC archive tool. No collection code is imported."""
import csv
import hashlib
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from offline_manager import (
    HEADERS, KEY, LocalError, Store, VERSION, aliases, country_id, country_name,
    export, merge, read, recover, workbook_payload, write,
)

PAGE_SIZE = 25
ACCOUNT = re.compile(r'(?:session-[0-9a-f]{12}|account-[0-9a-f]{24})')
PROJECT_FILE = 'collector-project.json'
def configured_project(store):
    path = store.root / PROJECT_FILE
    return Path(read(path)['path']) if path.is_file() else None


def checkpoint_root(value):
    path = Path(value)
    if not path.is_absolute() or not path.is_dir():
        raise LocalError('请选择有效的 JCtrans 项目或断点目录。')
    source = path.resolve()
    if not ((source / 'jctrans_collect.py').is_file() or any((source / name).is_dir()
                                    for name in ('data', 'runs', 'account-runs', 'accounts'))
            or source.name in ('data', 'runs', 'account-runs', 'accounts')
            or ACCOUNT.fullmatch(source.name)):
        raise LocalError('请选择有效的 JCtrans 项目或断点目录。')
    return source


def run_reports(source):
    # Resolve the same run to the same ID whether the user picks the project, data, or an account folder.
    if source.name in ('runs', 'account-runs'):
        containers = [(source.parent, source.name)]
    else:
        roots = [source / 'data', source] if (source / 'data').is_dir() else [source]
        accounts = [p for root in roots for p in sorted((root / 'accounts').glob('*'))
                    if ACCOUNT.fullmatch(p.name) and p.is_dir()]
        if source.name == 'accounts':
            accounts.extend(p for p in sorted(source.iterdir()) if ACCOUNT.fullmatch(p.name) and p.is_dir())
        containers = [(root, kind) for root in roots + accounts for kind in ('account-runs', 'runs')]
    for root, kind in containers:
        for report in sorted((root / kind).glob('*/result.json')):
            key = f'{kind}/{report.parent.name}'
            if not KEY.fullmatch(key):
                continue
            if ACCOUNT.fullmatch(root.name) and root.parent.name == 'accounts':
                owner = root.name
                # Read only the display name. Never import account binding or session files.
                try:
                    name = read(root / 'resume-profile.json').get('name')
                    if isinstance(name, str) and 1 <= len(name) <= 40 and name.isprintable():
                        owner = name
                except (OSError, ValueError, TypeError, AttributeError):
                    pass
                yield root.parent.parent.parent, f'accounts/{root.name}/{key}', report, owner, '2.1.5'
            else:
                legacy_root = root.parent if root.name == 'data' else root
                is_account_run = kind == 'account-runs'
                yield (legacy_root, key if root.name == 'data' else f'project/{key}', report,
                       '原账号' if is_account_run else '', '2.1.5' if is_account_run else '旧版')


def candidates(value, store, index):
    source = checkpoint_root(value)
    found = {}
    for project, key, report, account, generation in run_reports(source):
        identity = hashlib.sha256((str(project).casefold() + '\0' + key).encode()).hexdigest()[:24]
        isolated_key = 'account-runs/' + identity
        owner = index['claims'].get(isolated_key)
        if owner is not None and owner != index['active']:
            continue
        try:
            snapshot = recover(read(report), read(report.with_name('state.json')))
        except (LocalError, OSError, ValueError, KeyError, AttributeError, TypeError):
            continue
        update = False
        if owner is not None:
            previous = read(store.sources_path(owner) / store.filename(isolated_key))
            current = combined_progress(previous, snapshot)
            if current == previous:
                continue
            snapshot, update = current, True
        found[isolated_key] = (snapshot, generation, account, update)
    return found


def combined_progress(previous, snapshot):
    if country_id(previous['country']) != country_id(snapshot['country']):
        # The same run ID must never silently move to another country.
        return previous
    known = {**previous['known'], **snapshot['known']}
    companies = previous['companies'].copy()
    for uid, detail in snapshot['companies'].items():
        if uid not in companies or detail['checked_at'] > companies[uid]['checked_at']:
            companies[uid] = detail
    return dict(snapshot, known=known, companies=companies,
                reported_total=snapshot['reported_total'] if snapshot['reported_total'] is not None
                else previous['reported_total'])


def archive_snapshots(store, index):
    snapshots = list(store.snapshots(index))
    # CSV may have been imported before the project provided an official country ID.
    official = {country_id(s['country']): s['country'] for s in snapshots if s['country']['id']}
    for snapshot in snapshots:
        country = snapshot['country']
        if not country['id']:
            matches = [item for item in official.values() if aliases(item) & aliases(country)]
            if len(matches) == 1:
                snapshot = dict(snapshot, country=matches[0])
        yield snapshot


def describe(store, index):
    active = index['active']
    snapshots = list(archive_snapshots(store, index)) if active else []
    summary = []
    countries = {country_id(s['country']): s['country'] for s in snapshots}
    for identity, country in sorted(countries.items(), key=lambda item: country_name(item[1])):
        known, companies, total = merge(snapshots, country)
        summary.append(dict(id=identity, name=country_name(country), companies=len(companies), pending=len(known)-len(companies), reported=total))
    project = configured_project(store)
    return dict(active=active, profiles=[dict(id=pid, name=name) for pid, name in index['profiles'].items()],
                countries=summary, archiveRoot=str(store.base),
                profilePath=str(store.sources_path(active)) if active else None,
                project=dict(path=str(project)) if project else None)


def selected_country(store, index, request):
    if not index['active'] or request['profile'] != index['active']:
        raise LocalError('当前资料夹已变更，请重新选择。')
    snapshots = list(archive_snapshots(store, index))
    country = next((s['country'] for s in snapshots if country_id(s['country']) == request['country']), None)
    if country is None:
        raise LocalError('请从当前资料夹选择一个国家。')
    return country, snapshots


def company_list(store, index, request):
    country, snapshots = selected_country(store, index, request)
    known, companies, _ = merge(snapshots, country)
    entries = []
    for uid, listed_name in known.items():
        detail = companies.get(uid)
        if detail and request['pendingOnly']:
            continue
        name = detail['rows'][0]['公司名'] if detail else listed_name
        entries.append(dict(id=uid, name=name, pending=detail is None))
    entries.sort(key=lambda entry: (entry['name'].casefold(), entry['id']))
    page_count = max(1, (len(entries) + PAGE_SIZE - 1) // PAGE_SIZE)
    page = min(max(request['page'], 1), page_count)
    start = (page - 1) * PAGE_SIZE
    return dict(country=country_name(country), rows=entries[start:start + PAGE_SIZE],
                page=page, pages=page_count, total=len(entries))


def payload_revision(payload):
    encoded = json.dumps(payload, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode('utf-8')
    return hashlib.sha256(encoded).hexdigest()


def preview_export(store, index, request):
    country, snapshots = selected_country(store, index, request)
    payload = workbook_payload(snapshots, country)
    rows = payload['rows']
    pages = max(1, (len(rows) + PAGE_SIZE - 1) // PAGE_SIZE)
    page = min(max(request['page'], 1), pages)
    start = (page - 1) * PAGE_SIZE
    return dict(country=country_name(country), companyCount=payload['company_count'],
                pendingCount=len(payload['pending']), page=page, pages=pages, total=len(rows),
                headers=HEADERS, rows=[[row.get(h, '') for h in HEADERS] for row in rows[start:start + PAGE_SIZE]],
                revision=payload_revision(payload))


def dispatch(root, request, archive_root=None):
    store = Store(root, archive_root)
    kind = request['kind']
    if kind == 'doctor':
        return dict(version=VERSION, python=sys.version.split()[0], dataRoot=str(store.base))
    index = store.load()
    if kind == 'overview':
        return describe(store, index)
    if kind in {'attachCollection', 'collectionInfo', 'importSession', 'bindCollection',
                'collectionProtection', 'prepareCollection', 'syncCollection'}:
        from collection import collection_request
        return collection_request(store, index, request)
    if kind == 'create':
        store.select(index, label=request['name'])
    elif kind == 'select':
        store.select(index, pid=request['profile'])
    elif kind == 'scan':
        return [dict(id=key, country=country_name(snapshot['country']), generation=generation,
                     account=account, update=update, companies=len(snapshot['companies']),
                     pending=len(set(snapshot['known'])-set(snapshot['companies'])))
                for key, (snapshot, generation, account, update) in candidates(request['source'], store, index).items()]
    elif kind == 'claim':
        if request['profile'] != index['active'] or request.get('sameAccount') is not True:
            raise LocalError('请确认将所选断点保存到当前资料夹。')
        found = candidates(request['source'], store, index)
        requested = request['ids']
        if not requested or len(requested)>500 or any(key not in found for key in requested):
            raise LocalError('断点列表已变更，请重新扫描。')
        selected = {key: found[key][0] for key in requested if not found[key][3]}
        if selected:
            store.claim(index, selected)
        for key in set(requested) - selected.keys():
            write(store.sources_path(index['active']) / store.filename(key), found[key][0])
    elif kind == 'importCsv':
        if request['profile'] != index['active']:
            raise LocalError('当前资料夹已变更，请重新选择。')
        file = Path(request['path'])
        country = request['country'].strip()
        if not country or len(country)>120 or not file.is_file() or file.stat().st_size > 50_000_000:
            raise LocalError('请填写所属国家并选择小于 50 MB 的 CSV 文件。')
        valid, known = store.import_csv(index, file, country)
        return dict(overview=describe(store,index), companies=valid, known=known)
    elif kind == 'companyList':
        return company_list(store, index, request)
    elif kind == 'skillRows':
        country, snapshots = selected_country(store, index, request)
        payload = workbook_payload(snapshots, country)
        return dict(country=country_name(country), key=request['profile'] + '/' + request['country'],
                    headers=HEADERS, rows=[[row.get(h, '') for h in HEADERS] for row in payload['rows']])
    elif kind == 'previewExport':
        return preview_export(store, index, request)
    elif kind == 'export':
        country, snapshots = selected_country(store, index, request)
        payload = workbook_payload(snapshots, country)
        if request['revision'] != payload_revision(payload):
            raise LocalError('资料夹内容有变化，请重新预览后导出。')
        target = Path(request['path'])
        if not target.is_absolute() or target.suffix.lower() != '.xlsx' or not target.parent.is_dir():
            raise LocalError('请选择有效的 Excel 保存位置。')
        path, count, pending, _ = export(store,index,country,snapshots,destination=target,prepared=payload)
        return dict(path=str(path), companies=count, pending=pending)
    else:
        raise LocalError('未知资料夹操作。')
    return describe(store, index)


if __name__ == '__main__':
    try:
        root, request = Path(sys.argv[1]), json.load(sys.stdin)
        if len(sys.argv) == 4 and sys.argv[2] == '--collect':
            from collection import run
            result = {'value': run(root, request, Path(sys.argv[3]))}
        else:
            result = {'value': dispatch(root, request, sys.argv[2] if len(sys.argv) == 3 else None)}
    except LocalError as e:
        result = {'error': str(e).replace('请先选菜单 7 新建或切换本机档案。', '请先新建或切换资料夹。').replace('本机档案', '资料夹').replace('档案', '资料夹')}
    except (OSError, ValueError, TypeError, KeyError, AttributeError, csv.Error):
        result = {'error': '本地文件无法读写或格式有误。请检查路径、CSV 表头和 Excel 是否占用了输出文件。'}
    except Exception as e:
        from risk_guard import CollectionError
        if not isinstance(e, CollectionError):
            raise
        result = {'error': str(e).replace('菜单 4', '「确认已检查账号权限」').replace('用菜单 5', '在工作台')}
    if len(sys.argv) == 4:
        write(Path(sys.argv[3]).with_name('result.json'), result)
    else:
        print(json.dumps(result,ensure_ascii=False))
