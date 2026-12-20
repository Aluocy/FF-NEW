"""Local account labels and checkpoint handoff. No browser or network access."""
import hashlib
import json
import re
from pathlib import Path
from time import time
from unicodedata import normalize

from risk_guard import CollectionError

RUN = re.compile(r'[0-9a-f]{16}(?:-[0-9]{20})?')
SESSION = re.compile(r'session-[0-9a-f]{12}')
ACCOUNT = re.compile(r'(?:session-[0-9a-f]{12}|account-[0-9a-f]{24})')
PAGE_TTL = 7 * 86400
PROFILE = 'resume-profile.json'


def account_name(text):
    name = ' '.join(normalize('NFKC', text).split())
    if (not 1 <= len(name) <= 40 or not any(c.isalnum() for c in name)
            or not all(c.isalnum() or c in ' _-.' for c in name)):
        raise ValueError('账号名须为 1–40 个字符，可用汉字、字母、数字、空格、下划线、连字符和点。')
    return name


def owns_session(profile, mode):
    return profile is not None and (mode == profile['session'] or mode in profile.get('previous_sessions', []))


def set_session(profile, mode):
    if profile['session'] == mode:
        return profile.copy()
    history = set(profile.get('previous_sessions', [])) | {profile['session']}
    return dict(profile, session=mode, generation=profile['generation'] + 1,
                previous_sessions=sorted(history - {mode}))


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def load_profile(root):
    path = root / PROFILE
    if not path.exists():
        return None
    try:
        profile = read(path)
        if (profile['version'] != 1 or not SESSION.fullmatch(profile['session'])
                or type(profile['generation']) is not int or profile['generation'] < 1
                or not isinstance(profile['legacy'], list)
                or any(not RUN.fullmatch(run) for run in profile['legacy'])):
            raise ValueError
        history = profile.get('previous_sessions', [])
        if (not isinstance(history, list) or any(not SESSION.fullmatch(item) for item in history)
                or profile['session'] in history
                or ('name' in profile and account_name(profile['name']) != profile['name'])):
            raise ValueError()
        return profile
    except (ValueError, KeyError, TypeError):
        raise CollectionError('本机断点归属记录无效；请从本机备份检查。') from None


def legacy_runs(root):
    # Original checkpoints remain untouched. Only list runs explicitly marked as authenticated.
    for report in sorted((root / 'runs').glob('*/result.json')):
        folder = report.parent
        if not RUN.fullmatch(folder.name) or not (folder / 'state.json').is_file():
            continue
        try:
            meta = read(report)
            country = meta['country']
            if meta.get('auth_mode') == 'session' and type(meta['company_count']) is int:
                name = ''.join(c for c in str(country.get('nameCn') or country.get('nameEn') or '')
                               if c.isprintable())[:80]
                if name:
                    yield folder.name, name, meta['company_count']
        except (OSError, ValueError, KeyError, TypeError, AttributeError):
            continue


def bind_profile(root, mode, write, ask=input, say=print):
    if not SESSION.fullmatch(mode):
        raise CollectionError('请先确认同一账号已登录，并用菜单 5 手动导入会话。')
    profile = load_profile(root)
    if any(owns_session(account, mode) for _, account in isolated_profiles(root)):
        raise CollectionError('此会话已有独立账号断点，请用菜单 11 绑定，不能绑定到原账号。')
    if profile and profile['session'] == mode:
        say('这个会话已绑定本机断点。')
        return profile
    if profile is None:
        candidates = list(legacy_runs(root))
        for i, (_, country, count) in enumerate(candidates, 1):
            say(f'{i}. {country} · 已存 {count} 家')
        response = ask('输入属于当前账号的旧任务序号（如 1,2；没有则输入 0）: ').strip() if candidates else '0'
        if response == '0':
            selected = []
        else:
            items = response.replace('，', ',').split(',')
            if any(not re.fullmatch(r'[1-9][0-9]{0,5}', item.strip()) for item in items):
                raise CollectionError('旧任务序号无效，断点未绑定。')
            indices = sorted({int(item) for item in items})
            if indices[-1] > len(candidates):
                raise CollectionError('旧任务序号无效，断点未绑定。')
            selected = [candidates[index - 1][0] for index in indices]
    if ask('确认这是原来使用菜单 7 的 JCtrans 账号，输入 同一账号（其他账号请选菜单 11）: ').strip() != '同一账号':
        raise CollectionError('未确认同一账号，断点未绑定。')
    updated = (set_session(profile, mode) if profile else
               {'version': 1, 'session': mode, 'generation': 1, 'legacy': selected})
    write(root / PROFILE, updated)
    say('已绑定原账号断点。')
    return updated


def active_profile(root, mode):
    if mode == 'anonymous':
        return None
    profile = load_profile(root)
    if profile and profile['session'] == mode:
        return profile
    if profile or next(legacy_runs(root), None):
        raise CollectionError('当前会话未绑定到本路径的断点：原账号请选菜单 7，独立账号请选菜单 11。')
    return None


def isolated_profiles(root):
    accounts_dir = root / 'accounts'
    if not accounts_dir.exists():
        return []
    profiles = []
    names, sessions = set(), set()
    for path in sorted(accounts_dir.iterdir()):
        if not ACCOUNT.fullmatch(path.name):
            continue
        profile = load_profile(path)
        if profile is None or (not path.name.startswith('session-') and 'name' not in profile):
            raise CollectionError('独立账号断点缺少归属记录，请检查 data/accounts 目录。')
        name_key = profile['name'].casefold() if 'name' in profile else None
        used = {profile['session'], *profile.get('previous_sessions', [])}
        if name_key in names or sessions.intersection(used):
            raise CollectionError('独立账号断点的名称或会话重复，请检查 data/accounts 目录。')
        if name_key is not None:
            names.add(name_key)
        sessions.update(used)
        profiles.append((path, profile))
    return profiles


def bind_named_account(root, mode, write, ask=input, say=print, *, selected_name=None):
    if not SESSION.fullmatch(mode):
        raise CollectionError('请先用菜单 5 导入当前账号的会话。')
    if owns_session(load_profile(root), mode):
        raise CollectionError('此会话属于原账号，请使用菜单 7。')
    accounts = isolated_profiles(root)
    owner = next(((path, profile) for path, profile in accounts if owns_session(profile, mode)), None)
    names = [profile['name'] for _, profile in accounts if 'name' in profile]
    if selected_name is None:
        if names:
            say('已有账号名：' + '、'.join(names))
        selected_name = ask('【菜单 11】输入本地账号名（首次取名，换会话时输入原名；回车取消）：')
    response = selected_name.strip()
    if not response:
        raise CollectionError('已取消，断点未改动。')
    try:
        name = account_name(response)
    except ValueError as error:
        raise CollectionError(str(error)) from None
    existing = next(((path, profile) for path, profile in accounts
                     if profile.get('name', '').casefold() == name.casefold()), None)
    if owner and 'name' in owner[1] and existing != owner:
        raise CollectionError(f'此会话已归属「{owner[1]["name"]}」，请输入该账号名。')
    if existing:
        if owner and existing != owner:
            raise CollectionError('此会话已关联另一份独立断点，不能合并两个账号的进度。')
        account, profile = existing
        name = profile['name']
        if profile['session'] == mode:
            say(f'当前会话已绑定「{name}」。')
            return account, profile
    elif owner:
        account, profile = owner
    else:
        # A changed session cannot identify an older unnamed directory.
        unnamed = [(path, profile) for path, profile in accounts if 'name' not in profile]
        for i, (path, _) in enumerate(unnamed, 1):
            say(f'{i}. 旧独立断点 {path.name}（可与旧输出文件的后缀核对）')
        legacy = ask('确认是同一账号的旧断点请输入对应序号；全新账号输入 0，回车取消：').strip() if unnamed else '0'
        if legacy == '0':
            key = hashlib.sha256(name.casefold().encode('utf-8')).hexdigest()[:24]
            account = root / 'accounts' / ('account-' + key)
            if account.exists():
                raise CollectionError('目标账号目录已存在，断点未改动。')
            say(f'没有名为「{name}」的旧断点，将创建空进度；若输错名字，请回车取消。')
            profile = {'version': 1, 'session': mode, 'generation': 1, 'legacy': []}
        elif re.fullmatch(r'[1-9][0-9]{0,5}', legacy) and int(legacy) <= len(unnamed):
            account, profile = unnamed[int(legacy) - 1]
        else:
            raise CollectionError('未选择有效的旧独立断点，断点未改动。')
    say(f'将当前导入的会话绑定到「{name}」，对应本地目录：{account.relative_to(root.parent)}。')
    if ask('请核对浏览器账号确实属于这个名称，输入 同一账号 确认（回车取消）：').strip() != '同一账号':
        raise CollectionError('未确认同一账号，断点未改动。')
    updated = dict(set_session(profile, mode), name=name)
    write(account / PROFILE, updated)
    say(f'已绑定「{name}」。')
    return account, updated


def select_run_account(root, mode, write, ask=input, say=print):
    if not SESSION.fullmatch(mode):
        raise CollectionError('请先用菜单 5 导入当前账号的会话。')
    names = [profile['name'] for _, profile in isolated_profiles(root) if 'name' in profile]
    # Preserve existing user labels, even if one was called 原账号 before this menu.
    original = '@原账号' if '原账号' in names else '原账号'
    say('已知账号：' + '、'.join([original, *names]))
    response = normalize('NFKC', ask('【采集前】请输入本地账号名（首次可取名；回车取消）：')).strip()
    if not response:
        raise CollectionError('已取消本次采集。')
    if response == original or response == '@原账号':
        profile = bind_profile(root, mode, write, ask=ask, say=say)
        say('本次采集使用原账号的进度。')
        return root, profile
    return bind_named_account(root, mode, write, ask=ask, say=say, selected_name=response)


def named_account_root(root, mode, say=print):
    if not SESSION.fullmatch(mode):
        raise CollectionError('独立账号采集需要先导入会话（菜单 5）。')
    for path, profile in isolated_profiles(root):
        if profile['session'] == mode and 'name' in profile:
            say(f'当前独立账号：「{profile["name"]}」；断点：{path.relative_to(root.parent)}。')
            return path, profile
    raise CollectionError('当前会话未绑定独立账号，请先用菜单 11 输入账号名并绑定。')


def local_run(root, query):
    key = hashlib.sha256(json.dumps(query, sort_keys=True).encode('utf-8')).hexdigest()[:24]
    return root / 'account-runs' / key


def load_run(root, run_dir, query, profile, refresh, verified, timestamp, now=None):
    if now is None:
        now = time()
    path = run_dir / 'state.json'
    if path.exists():
        state = read(path)
        if state['query'] != query:
            raise CollectionError('断点与当前筛选不符。')
        if state.get('resume_generation') != profile['generation']:
            state['details'] = {uid: entry for uid, entry in state['details'].items()
                                if verified(uid, entry, query)}
    else:
        state = {'created_at': timestamp(), 'query': query, 'pages': {}, 'details': {}}
        for legacy in profile['legacy']:
            original = root / 'runs' / legacy / 'state.json'
            source = read(original)
            if source.get('query') != query:
                continue
            source_at = original.stat().st_mtime
            if source.get('pages') and source_at > state.get('pages_at', 0):
                state['pages'] = source['pages']
                state['pages_at'] = source_at
            for uid, entry in source.get('details', {}).items():
                if verified(uid, entry, query):
                    previous = state['details'].get(uid)
                    if previous is None or entry['checked_at'] > previous['checked_at']:
                        state['details'][uid] = entry
        if state['details']:
            print(f'已复用旧断点：{len(state["details"])} 家公司详情，无需重新请求。', flush=True)
    if refresh or now - state.get('pages_at', 0) >= PAGE_TTL:
        state['pages'] = {}
        state.pop('pages_at', None)
    state['selected'] = [uid for uid in state.get('selected', []) if uid in state['details']]
    state['resume_generation'] = profile['generation']
    return state
