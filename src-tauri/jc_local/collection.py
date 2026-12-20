"""Desktop controls for the bundled JC collector. Selected folders are data, never executable code."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys
import time
from uuid import uuid4

from offline_manager import LocalError, Store, read, write, recover

sys.path.append(str(Path(__file__).resolve().parent / 'collector'))
import jctrans_collect as engine
import resume_checkpoint as resume
from risk_guard import CollectionError, Guard, RunLock, load_quota_limits, protection_root

SPACE = re.compile(r'[a-f0-9]{24}|fresh')
TASK_FILE = re.compile(r'(?:state|result|page-[0-9]{5}|detail-[a-zA-Z0-9_-]{1,100})\.json')
JSON_KEY = re.compile(r'[a-zA-Z0-9_-]{1,100}\.json')


def root_for(root, key):
    if not SPACE.fullmatch(key):
        raise LocalError('无效的采集资料区。')
    path = root / 'collection' / key
    if key != 'fresh' and not (path / 'source.json').is_file():
        raise LocalError('找不到已接续的旧断点资料区。')
    return path


def choices(root):
    base = root / 'collection'
    return [dict(id='fresh', source=None)] + [
        dict(id=p.name, source=read(p / 'source.json')['path'])
        for p in sorted(base.glob('*')) if SPACE.fullmatch(p.name) and (p / 'source.json').is_file()
    ]


def copy_files(source, target, allowed):
    if not source.is_dir():
        return
    for path in source.iterdir():
        if path.is_file() and not path.is_symlink() and allowed.fullmatch(path.name):
            target.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target / path.name)


def copy_data(source, target):
    profile = resume.load_profile(source)
    if profile is not None:
        write(target / resume.PROFILE, profile)
    for kind, pattern in [('account-runs', re.compile('[a-f0-9]{24}')), ('runs', resume.RUN)]:
        for run in sorted((source / kind).glob('*')):
            if run.is_dir() and not run.is_symlink() and pattern.fullmatch(run.name):
                copy_files(run, target / kind / run.name, TASK_FILE)
    for directory in ('dictionary', 'active'):
        copy_files(source / directory, target / directory, JSON_KEY)
    for lookup in (source / 'lookups').glob('*'):
        if lookup.is_dir() and not lookup.is_symlink() and re.fullmatch('[a-f0-9]{12}', lookup.name):
            copy_files(lookup, target / 'lookups' / lookup.name, JSON_KEY)


def attach(root, value):
    picked = Path(value)
    if not picked.is_absolute() or not picked.is_dir():
        raise LocalError('请选择包含采集断点的旧项目、data 或账号目录。')
    picked = picked.resolve()
    project, single_account = picked, None
    if resume.ACCOUNT.fullmatch(picked.name) and picked.parent.name == 'accounts':
        single_account, project = picked, picked.parent.parent.parent
    elif picked.name in ('runs', 'account-runs', 'accounts'):
        if resume.ACCOUNT.fullmatch(picked.parent.name) and picked.parent.parent.name == 'accounts':
            single_account, project = picked.parent, picked.parent.parent.parent.parent
        else:
            project = picked.parent.parent if picked.parent.name == 'data' else picked.parent
    elif picked.name == 'data':
        project = picked.parent
    if project.is_relative_to(root.resolve()):
        raise LocalError('请选择原来的断点目录。已接续的资料直接在上方下拉菜单选择。')
    data = project / 'data' if (project / 'data').is_dir() else project
    if not any((data / name).is_dir() for name in ('runs', 'account-runs', 'accounts')):
        raise LocalError('这里没有旧采集断点。若要第一次采集，请选「从零开始」。')
    identity = str(project).casefold() + ('/' + single_account.name if single_account else '')
    key = hashlib.sha256(identity.encode()).hexdigest()[:24]
    base = root / 'collection'
    target = base / key
    if (target / 'source.json').is_file():
        return key
    stage = base / ('.import-' + uuid4().hex)
    try:
        with RunLock(protection_root()):
            if single_account:
                if resume.load_profile(single_account) is None:
                    raise LocalError('该独立账号目录缺少归属记录，请选择完整的旧项目。')
                copy_data(single_account, stage / 'data' / 'accounts' / single_account.name)
            else:
                copy_data(data, stage / 'data')
                for account, _ in resume.isolated_profiles(data):
                    copy_data(account, stage / 'data' / 'accounts' / account.name)
            if not any((stage / 'data').glob('**/state.json')):
                raise LocalError('没有找到可接续的 state.json。Excel 和 CSV 只能作为客户资料导入。')
            quota = project / 'quota.json'
            if quota.is_file():
                load_quota_limits(quota)
                write(stage / 'quota.json', read(quota))
            write(stage / 'source.json', {'path': str(single_account or project), 'project': str(project)})
            stage.rename(target)
    finally:
        if stage.is_dir():
            shutil.rmtree(stage)
    return key


def session_file(workspace):
    return workspace / 'session.json'


def import_session(workspace, value):
    path = Path(value)
    if not path.is_absolute() or path.suffix.lower() != '.json' or not path.is_file():
        raise LocalError('请选择 JC 浏览器扩展导出的会话 JSON。')
    headers, _ = engine.auth_headers(path)
    token = headers.get('Authorization', '')
    if not token.startswith('Bearer ') or len(token) < 9:
        raise LocalError('该文件没有有效的 JC 登录会话。请从浏览器重新导出。')
    write(session_file(workspace), {'headers': {'Authorization': token}})


def session(workspace):
    path = session_file(workspace)
    return engine.auth_headers(path) if path.is_file() else ({}, 'anonymous')


def descendants(data, kind):
    return sorted((data / kind).glob('*/result.json'))


def tasks(data, legacy_ids=()):
    reports = descendants(data, 'account-runs')
    reports.extend(data / 'runs' / name / 'result.json' for name in legacy_ids)
    countries = {}
    for path in reports:
        try:
            report = read(path)
            snapshot = recover(report, read(path.with_name('state.json')))
            country = snapshot['country']['nameCn'] or snapshot['country']['nameEn']
            countries[country] = max(len(snapshot['companies']), countries.get(country, 0))
        except (OSError, LocalError, KeyError, AttributeError, TypeError, ValueError):
            continue
    return [dict(country=country, companies=count) for country, count in sorted(countries.items())]


def collector_info(root, workspace):
    data = workspace / 'data'
    _, mode = session(workspace)
    original = resume.load_profile(data)
    def account(id_, path, profile, label):
        return dict(id=id_, label=label, bound=bool(profile and profile['session'] == mode),
                    named=bool(profile and 'name' in profile), tasks=tasks(path, profile['legacy'] if profile else ()))
    accounts = [account('original', data, original, '原账号')]
    accounts.extend(account(path.name, path, profile, profile.get('name', path.name))
                    for path, profile in resume.isolated_profiles(data))
    old = [dict(id=id_, country=country, companies=count) for id_, country, count in resume.legacy_runs(data)] if original is None else []
    links_path = workspace / 'archive-links.json'
    links = read(links_path) if links_path.is_file() else {}
    for item in accounts:
        item['archiveProfile'] = links.get(item['id'])
    return dict(spaces=choices(root), path=str(data), sessionReady=mode != 'anonymous', accounts=accounts, legacy=old)


def bind(workspace, request):
    if request.get('confirm') is not True:
        raise LocalError('请核对当前浏览器账号确实拥有这份进度，再确认。')
    data = workspace / 'data'
    id_ = request['account']
    _, mode = session(workspace)
    if mode == 'anonymous':
        raise LocalError('请先导入当前 JC 账号的会话。')
    with RunLock(protection_root()):
        if id_ == 'original':
            available = [item[0] for item in resume.legacy_runs(data)]
            selected = request['legacy']
            if any(key not in available for key in selected):
                raise LocalError('旧任务清单已变化，请重新选择。')
            def answer(prompt):
                return (','.join(str(available.index(key) + 1) for key in selected) or '0'
                        if prompt.startswith('输入属于') else '同一账号')
            resume.bind_profile(data, mode, engine.atomic_json, ask=answer, say=lambda _: None)
            return id_
        accounts = resume.isolated_profiles(data)
        target = next((item for item in accounts if item[0].name == id_), None)
        if id_ != 'new' and target is None:
            raise LocalError('请选择有效的旧账号。')
        label = target[1].get('name') if target else None
        label = label or resume.account_name(request['name'])
        if id_ == 'new' and (any(p.get('name', '').casefold() == label.casefold() or resume.owns_session(p, mode)
                                for _, p in accounts) or resume.owns_session(resume.load_profile(data), mode)):
            raise LocalError('该名称或会话已有断点。请选择已有账号，或先导入新账号的会话。')
        if target and 'name' not in target[1] and any(
                p.get('name', '').casefold() == label.casefold() for _, p in accounts):
            raise LocalError('此账号名已被使用，请给旧断点取另一个名称。')
        if target and any(path != target[0] and resume.owns_session(p, mode) for path, p in accounts):
            raise LocalError('当前会话已绑定另一份旧断点。请选正确账号。')
        unnamed = [path for path, profile in accounts if 'name' not in profile]
        def answer(prompt):
            if prompt.startswith('确认是同一账号'):
                return str(unnamed.index(target[0]) + 1) if target and target[0] in unnamed else '0'
            return '同一账号'
        path, _ = resume.bind_named_account(data, mode, engine.atomic_json, ask=answer,
                                             say=lambda _: None, selected_name=label)
        return path.name


def protection(workspace, acknowledge=False):
    if acknowledge:
        with RunLock(protection_root()):
            Guard().acknowledge()
    guard = Guard(limits=limits(workspace))
    return dict(review=guard.data['review'], reason=guard.data['reason'],
                cooldown=max(0, int(guard.data['cooldown_until'] - time.time() + .999)),
                quota=engine.quota_description(guard.limits))


def limits(workspace):
    quota = workspace / 'quota.json'
    return load_quota_limits(quota if quota.is_file() else Path(engine.__file__).with_name('quota.json'))


def selected_account(workspace, id_, mode):
    data = workspace / 'data'
    if id_ == 'anonymous' and mode == 'anonymous':
        return data, None
    if id_ == 'original':
        target = (data, resume.load_profile(data))
    else:
        target = next((item for item in resume.isolated_profiles(data) if item[0].name == id_), None)
    if not target or not target[1] or target[1]['session'] != mode:
        raise LocalError('当前会话没有绑定到所选账号。请先导入会话并确认绑定。')
    return target


def run(root, request, stop):
    workspace = root_for(root, request['space'])
    country = request['country'].strip()
    scope = request['scope']
    if not country or len(country) > 80 or not country.isprintable() or scope not in ('test', 'all', 'slow'):
        raise LocalError('请选择有效的采集方式并填写国家。')
    # Only the worker subprocess changes these globals. Original file naming and resume logic remain intact.
    engine.ROOT, engine.DATA = workspace, workspace / 'data'
    started = time.monotonic()
    report_path = None
    def check_stop():
        if stop.exists():
            raise KeyboardInterrupt
    def sleep(duration):
        until = time.monotonic() + duration
        while time.monotonic() < until:
            check_stop()
            time.sleep(max(0, min(.25, until - time.monotonic())))
        check_stop()
    class StoppableGuard(Guard):
        def reserve(self, company=False):
            check_stop()
            super().reserve(company)
    original_write = engine.write_results
    def remember(run_dir, *args, **kwargs):
        nonlocal report_path
        report_path = run_dir / 'result.json'
        return original_write(run_dir, *args, **kwargs)
    engine.write_results = remember
    message, phase = '', 'completed'
    try:
        with RunLock(protection_root()):
            guard = StoppableGuard(pace='slow' if scope == 'slow' else 'cautious', limits=limits(workspace), sleep=sleep)
            guard.check()
            headers, mode = ({}, 'anonymous') if request['account'] == 'anonymous' else session(workspace)
            if mode == 'anonymous' and scope != 'test':
                raise LocalError('未登录只支持测试两家公司。正式采集请先导入会话。')
            data, profile = selected_account(workspace, request['account'], mode)
            print(engine.quota_description(guard.limits), flush=True)
            args = argparse.Namespace(interval=15, refresh=request['refresh'], limit=2 if scope == 'test' else 0,
                                      output=None, no_xlsx=False)
            check_stop()
            if engine.collect_country(args, country, data, profile, headers, mode, guard) == 130:
                phase, message = 'stopped', '已暂停，重新选择同一账号和国家即可续跑。'
    except KeyboardInterrupt:
        phase, message = 'stopped', '已暂停，重新选择同一账号和国家即可续跑。'
    except (LocalError, CollectionError) as exc:
        phase, message = 'failed', str(exc).replace('菜单 4', '「确认已检查账号权限」').replace('--refresh', '「刷新目录」')
    except (OSError, ValueError, TypeError, KeyError, AttributeError):
        phase, message = 'failed', '本地文件无法读写或格式有误。请检查输出文件是否被 Excel 占用；采集断点仍在。'
    finally:
        engine.write_results = original_write
        print('本次任务总耗时：' + engine.format_elapsed(time.monotonic() - started), flush=True)
    return dict(phase=phase, message=message, report=str(report_path) if report_path and report_path.is_file() else None)


def collection_request(store, index, request):
    root, kind = store.root, request['kind']
    if kind == 'attachCollection':
        key = attach(root, request['source'])
        return dict(space=key, info=collector_info(root, root_for(root, key)))
    workspace = root_for(root, request['space'])
    if kind == 'collectionInfo':
        return collector_info(root, workspace)
    if kind == 'importSession':
        import_session(workspace, request['path'])
        return collector_info(root, workspace)
    if kind == 'bindCollection':
        selected = bind(workspace, request)
        return dict(account=selected, info=collector_info(root, workspace))
    if kind == 'collectionProtection':
        return protection(workspace, request['acknowledge'])
    if kind == 'prepareCollection':
        id_ = request['account']
        profile = request['profile']
        if not profile or index['active'] != profile:
            raise LocalError('请先选择客户资料夹作为本次保存位置。')
        if id_ != 'anonymous':
            _, mode = session(workspace)
            selected_account(workspace, id_, mode)
            linkfile = workspace / 'archive-links.json'
            links = read(linkfile) if linkfile.is_file() else {}
            if links.get(id_, profile) != profile:
                raise LocalError('这个采集账号已关联其他客户资料夹。请切回该资料夹再运行。')
            if any(owner == profile and account != id_ for account, owner in links.items()):
                raise LocalError('这个客户资料夹已关联另一个采集账号。请为本账号选择单独的资料夹。')
            if id_ not in links:
                links[id_] = profile
                write(linkfile, links)
        return None
    if kind == 'syncCollection':
        target = Path(request['report']).resolve()
        if not target.is_relative_to(workspace.resolve()) or target.name != 'result.json':
            raise LocalError('无效的采集结果位置。')
        profile = request['profile']
        if profile not in index['profiles']:
            raise LocalError('找不到本次采集的客户资料夹。')
        snapshot = recover(read(target), read(target.with_name('state.json')))
        from desktop_bridge import combined_progress
        # Sync the task that actually ran; never bring in other accounts or countries.
        relative = target.relative_to(workspace.resolve()).as_posix()
        key = 'account-runs/' + hashlib.sha256((str(workspace).casefold() + '\0' + relative).encode()).hexdigest()[:24]
        owner = index['claims'].get(key)
        if owner not in (None, profile):
            raise LocalError('采集结果已属于另一个客户资料夹。')
        if owner is None:
            write(store.sources_path(profile) / store.filename(key), snapshot)
            index['claims'][key] = profile
            write(store.index, index)
        else:
            path = store.sources_path(profile) / store.filename(key)
            write(path, combined_progress(read(path), snapshot))
        return dict(companies=len(snapshot['companies']))
    raise LocalError('未知采集操作。')
