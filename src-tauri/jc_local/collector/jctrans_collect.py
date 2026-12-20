#!/usr/bin/env python3
"""JCtrans company directory collector. Uses the site's read-only query APIs."""
from __future__ import annotations
import argparse
import csv
import hashlib
import json
import math
import socket
import http.client
import os
from pathlib import Path
import re
import sys
import time
from time import monotonic
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timezone, timedelta

ROOT = Path(__file__).resolve().parent
API = 'https://cloudapi.jctrans.com'
DIRECTORY = 'https://www.jctrans.com/cn/company/'
HEADERS = ['公司名', 'member ID', '姓名', '职位', '邮箱', '电话', 'wechat', 'whatsapp']
MEMBERS = ['JC Elite', 'JC Premium', 'JC Rising', 'JC Projects']
CONTACT_KEYS = {'邮箱': 'email', '电话': 'mobile', 'wechat': 'wechat', 'whatsapp': 'whatsapp'}
from risk_guard import CollectionError, Guard, RunLock, load_quota_limits, protection_root
from xlsx_export import export_xlsx
import resume_checkpoint as checkpoints

DATA = ROOT / 'data'
QUOTA_PATH = ROOT / 'quota.json'

def timestamp():
    return datetime.now(timezone(timedelta(hours=8))).isoformat(timespec='seconds')

def atomic_json(path, data):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(path.name + '.tmp')
    temp.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding='utf-8')
    temp.replace(path)

def read_json(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))

def clean(value):
    if value is None:
        return ''
    if isinstance(value, (dict, list)):
        raise CollectionError('字段结构发生变化，请检查原始响应，不直接把对象写入单元格。')
    return str(value).strip()

def field_status(value):
    text = clean(value)
    if not text:
        return '未返回'
    if re.search(r'\*{2,}|＊{2,}|[xX]{5,}', text):
        return '已脱敏'
    return '有值（未核验）'

def auth_headers(session_path):
    if not session_path:
        default = ROOT / 'session.json'
        if not default.exists():
            return {}, 'anonymous'
        session_path = default
    if Path(session_path).stat().st_size > 65536:
        raise CollectionError('会话文件过大。')
    obj = read_json(session_path)
    if not isinstance(obj,dict) or not isinstance(obj.get('headers'),dict):
        raise CollectionError('会话文件格式不正确。')
    allowed = {'authorization': 'Authorization', 'cookie': 'Cookie'}
    headers = {}
    for key, value in obj.get('headers', {}).items():
        if key.lower() in allowed:
            text = clean(value)
            if '\r' in text or '\n' in text:
                raise CollectionError('会话文件包含无效换行。')
            if text:
                headers[allowed[key.lower()]] = text
    if not headers:
        raise CollectionError('会话文件没有 Authorization 或 Cookie。')
    # A separate cache for each session prevents anonymous masked data from being reused.
    fingerprint = hashlib.sha256(json.dumps(headers, sort_keys=True).encode()).hexdigest()[:12]
    return headers, 'session-' + fingerprint

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        # Never forward session credentials to any redirected URL, even on the same host.
        raise urllib.error.HTTPError(req.full_url, code, 'Redirect refused', headers, fp)

class Client:
    def __init__(self, headers=None, interval=15, guard=None, opener=None):
        self.headers = headers or {}
        self.guard = guard or Guard(interval=interval)
        self.request_count = 0
        self.opener = opener or urllib.request.build_opener(NoRedirect())

    def cached(self, path, payload, filename):
        if filename.exists() and time.time()-filename.stat().st_mtime < 7*86400:
            return read_json(filename)
        answer=self.post(path, payload)
        atomic_json(filename, answer)
        return answer

    def post(self, path, payload):
        if path not in {
            '/system/dms/fr/aggr/findPageList', '/era/fr/shop/productCodeList',
            '/cmc/fr/findShopDictList', '/era/fr/shop/companyDirectory',
            '/era/fr/shop/getEraShopInfoDetail'
        }:
            raise CollectionError('查询路径不在只读接口清单中。')
        self.guard.reserve(company=path.endswith('getEraShopInfoDetail'))
        headers = {'Accept': 'application/json', 'Content-Type': 'application/json; charset=utf-8',
                   'Origin': 'https://www.jctrans.com', 'Referer': DIRECTORY,
                   'Accept-Language': 'zh-CN', **self.headers}
        request = urllib.request.Request(API + path, json.dumps(payload, ensure_ascii=False).encode('utf-8'), headers, method='POST')
        self.request_count += 1
        try:
            with self.opener.open(request, timeout=35) as response:
                content_type=response.headers.get('Content-Type','').lower()
                if 'application/json' not in content_type:
                    self.guard.trip('接口返回非 JSON 类型，可能是验证页')
                raw = response.read(8*1024*1024+1)
                if len(raw)>8*1024*1024:
                    self.guard.trip('接口响应过大，结构可能变化')
        except urllib.error.HTTPError as error:
            if error.code == 429:
                self.guard.trip('HTTP 429，访问频率受限', self.guard.retry_after(error.headers.get('Retry-After')))
            if error.code == 401:
                self.guard.trip('HTTP 401，登录已失效，请人工登录后重新导出会话', 900)
            if error.code == 403:
                self.guard.trip('HTTP 403，网站拒绝访问，请先人工检查账号', 86400)
            self.guard.trip(f'HTTP {error.code}，接口异常或重定向')
        except (urllib.error.URLError, TimeoutError, socket.timeout, http.client.HTTPException, OSError):
            raise CollectionError('网络连接失败；已停止并保留进度，不自动重试。') from None
        try:
            result = json.loads(raw.decode('utf-8-sig'))
        except (ValueError, UnicodeError):
            self.guard.trip('接口返回无法解析的 JSON，可能是验证页')
        if not isinstance(result,dict):
            self.guard.trip('接口顶层结构变化')
        code = result.get('code')
        # Do not log server messages: they may contain tokens or personal identifiers.
        message = str(result.get('msg') or result.get('message') or '')
        if str(code) != '0':
            self.guard.trip('接口业务状态异常，需要人工检查登录和权限')
        if re.search(r'验证码|人机验证|访问频繁|异常访问|账号冻结|帐号冻结|captcha|challenge|rate.?limit|too many requests', message, re.I):
            self.guard.trip('接口提示验证、限流或账号异常')
        if not isinstance(result.get('data'), dict):
            self.guard.trip('接口 data 结构发生变化')
        kind = 'company' if path.endswith('getEraShopInfoDetail') else 'page' if path.endswith('companyDirectory') else 'lookup'
        self.guard.after_response(kind)
        return result

    def resolve_filters(self, country, save_dir):
        response = self.cached('/system/dms/fr/aggr/findPageList', {
            'sort': 'nameEn', 'current': 1, 'prefixSearchContent': country,
            'level': 2, 'displayInfo': ['Country']}, save_dir / 'country-lookup.json')
        target = country.strip().casefold()
        choices = [row.get('country', {}) for row in response['data'].get('records', [])]
        matched = [row for row in choices if target in {
            clean(row.get(key)).casefold() for key in
            ['nameCn', 'nameEn', 'nameEnShow', 'fullnameCn', 'fullnameEn', 'shortCode']
        }]
        unique = {clean(row.get('id')): row for row in matched}
        if len(unique) != 1:
            names = '、'.join(clean(row.get('nameCn') or row.get('nameEn')) for row in choices)
            raise CollectionError('国家没有唯一精确匹配，请输入完整中英文国名。候选：' + names)
        selected = next(iter(unique.values()))
        member_response = self.cached('/era/fr/shop/productCodeList', {}, DATA / 'dictionary/member.json')
        member_codes = []
        for name in MEMBERS:
            matches = [row for row in member_response['data'].get('records', []) if clean(row.get('name')) == name]
            if len(matches) != 1:
                raise CollectionError('会员字典缺少或重复：' + name)
            member_codes.append(clean(matches[0]['vipCode']))
        shop_response = self.cached('/cmc/fr/findShopDictList', {}, DATA / 'dictionary/shop.json')
        air = [row for row in shop_response['data'].get('advantageDicts', [])
               if row.get('labelCn') == '空运' and row.get('labelEn') == 'Air Freight']
        if len(air) != 1:
            raise CollectionError('未能唯一确认空运业务代码。')
        return selected, member_codes, clean(air[0]['value'])

def make_query(country_id, codes, air):
    return {'current': 1, 'size': 20, 'countryId': country_id, 'advCodeList': [air],
            'vipCodeList': codes, 'minVipTotalYears': 0, 'maxVipTotalYears': 150,
            'routes': [], 'seaportAirList': [], 'sortType': 'DEFAULT',
            'certificatesType': [], 'jcvfFlag': None, 'cooperationCaseFlag': '0',
            'creditFlag': '0', 'goodServiceFlag': '0', 'shippings': [], 'airs': []}

def company_uid(record):
    if not isinstance(record, dict):
        raise CollectionError('公司列表项结构异常。')
    value = clean(record.get('compUid') or record.get('uid'))
    if not re.fullmatch(r'[A-Za-z0-9_-]{1,100}', value):
        raise CollectionError('公司详情 ID 缺失或格式异常。')
    return value

def validate_company(record, query):
    if str(record.get('countryId')) != str(query['countryId']):
        raise CollectionError('接口返回公司不符合国家筛选，停止导出。')
    if not set(query['advCodeList']).issubset(set(record.get('advCodeList') or [])):
        raise CollectionError('接口返回公司不符合空运筛选，停止导出。')
    memberships = record.get('vipListVoList') or []
    if not isinstance(memberships,list) or any(not isinstance(row,dict) for row in memberships):
        raise CollectionError('会员身份结构异常。')
    actual = {clean(row.get('code')) for row in memberships}
    if not actual.intersection(query['vipCodeList']):
        raise CollectionError('接口返回公司不符合会员筛选，停止导出。')

def normalize_company(record, data, expected_uid):
    if clean(data.get('compUid')) != expected_uid:
        raise CollectionError('公司详情 ID 与名录 ID 不一致，停止以避免错配。')
    name = clean(data.get('nameCn') or data.get('nameEn') or record.get('compNameCn') or record.get('compName'))
    member_id = clean(data.get('memberCode'))
    link = f'https://www.jctrans.com/cn/company/{expected_uid}/'
    rows, statuses, seen = [], [], set()
    raw_contacts = data.get('userInfoVoList') or []
    if not isinstance(raw_contacts, list):
        raise CollectionError('联系人列表结构异常。')
    for contact in raw_contacts:
        if not isinstance(contact, dict):
            raise CollectionError('联系人项结构异常。')
        contact_name = clean(contact.get('nameCn') or contact.get('nameEn'))
        position = clean(contact.get('jobTitleCn') or contact.get('jobTitleEn'))
        values = {header: clean(contact.get(key)) for header, key in CONTACT_KEYS.items()}
        phone = values['电话']
        area = clean(contact.get('areaCode'))
        if phone and area and not phone.startswith('+') and not phone.startswith('00'):
            phone = (area if area.startswith('+') else '+' + area) + ' ' + phone
        values['电话'] = phone
        person_key = clean(contact.get('userId')) or json.dumps([contact_name, position, *values.values()], ensure_ascii=False)
        if person_key in seen:
            continue
        seen.add(person_key)
        row = {'公司名': name, 'member ID': member_id, '姓名': contact_name, '职位': position, **values}
        rows.append(row)
        statuses.append({'公司名': name, 'member ID': member_id, '姓名': contact_name,
                         '详情页': link, '会员ID状态': '有值' if member_id else '未返回',
                         'contact_key': person_key,
                         **{header + '状态': field_status(value) for header, value in values.items()},
                         '其他联系方式': {key: clean(contact.get(key)) for key in ['qq','skype','messenger']}})
    if not raw_contacts:
        rows.append(dict(zip(HEADERS, [name, member_id, '', '', '', '', '', ''])))
        statuses.append({'公司名': name, 'member ID': member_id, '姓名': '', '详情页': link,
                         '会员ID状态': '有值' if member_id else '未返回',
                         **{header + '状态': '未返回联系人' for header in CONTACT_KEYS}})
    return rows, statuses

def verified_checkpoint(uid, entry, query):
    try:
        record = entry['record']
        if company_uid(record) != uid or not isinstance(entry['checked_at'], str):
            return False
        validate_company(record, query)
        rows, statuses = normalize_company(record, entry['data'], uid)
        return (any(row[field] for row in rows for field in CONTACT_KEYS)
                and not any(value == '已脱敏' for row in statuses for key, value in row.items()
                            if key.endswith('状态')))
    except (CollectionError, KeyError, TypeError, AttributeError, ValueError):
        return False


def format_elapsed(seconds):
    whole_seconds = int(seconds + 0.5)
    if whole_seconds < 1:
        return '不到 1 秒'
    minutes, remainder = divmod(whole_seconds, 60)
    if not minutes:
        return f'约 {remainder} 秒'
    return f'约 {minutes} 分 {remainder} 秒'


def collect(client, query, run_dir, state, limit, stop_on_masked):
    state.setdefault('pages', {})
    state.setdefault('details', {})
    chosen, seen, page_signatures = [], set(), set()
    page = 1
    while True:
        key = str(page)
        if key not in state['pages']:
            payload = {**query, 'current': page}
            result = client.post('/era/fr/shop/companyDirectory', payload)
            atomic_json(run_dir / f'page-{page:05d}.json', result)
            state['pages'][key] = result['data']
            if page == 1 and 'resume_generation' in state:
                state['pages_at'] = time.time()
            atomic_json(run_dir / 'state.json', state)
        block = state['pages'][key]
        if not isinstance(block.get('records'), list):
            raise CollectionError('公司列表结构发生变化。')
        records = block['records']
        total = int(block.get('total') or 0)
        state['matched_total'] = total
        if int(block.get('current') or page) != page:
            raise CollectionError('接口页码与请求不符。')
        if not records:
            if (page - 1) * query['size'] < total:
                raise CollectionError('未到结果末页但返回空页，已停止。')
            break
        signature = tuple(company_uid(record) for record in records)
        if signature in page_signatures:
            raise CollectionError('连续分页返回相同公司，已停止，避免循环采集。')
        page_signatures.add(signature)
        for record in records:
            uid = company_uid(record)
            if uid in seen:
                continue
            seen.add(uid)
            company_started = monotonic()
            validate_company(record, query)
            from_cache = uid in state['details']
            checks = None
            if not from_cache:
                result = client.post('/era/fr/shop/getEraShopInfoDetail', {'compUid': uid})
                # Verify identity before committing a completed company to the checkpoint.
                _, checks = normalize_company(record, result['data'], uid)
                atomic_json(run_dir / f'detail-{uid}.json', result)
                state['details'][uid] = {'record': record, 'data': result['data'], 'checked_at': timestamp()}
                atomic_json(run_dir / 'state.json', state)
            chosen.append(uid)
            state['selected'] = chosen[:]
            state['scope_complete'] = False
            atomic_json(run_dir / 'state.json', state)
            if stop_on_masked and checks is None:
                _, checks = normalize_company(record, state['details'][uid]['data'], uid)
            company_name = clean(record.get('compNameCn') or record.get('compName')) or uid
            source_label = '（使用缓存）' if from_cache else ''
            print(f'已加入 {len(chosen)} / {total} 家：{company_name}{source_label}｜本家公司耗时：{format_elapsed(monotonic() - company_started)}', flush=True)
            if stop_on_masked:
                if any(value == '已脱敏' for check in checks for key, value in check.items() if key.endswith('状态')):
                    if hasattr(client, 'guard'):
                        client.guard.trip('登录会话仍返回脱敏联系方式，请确认会员权益和登录状态', 900)
                    raise CollectionError('检测到脱敏字段，已停止并导出当前结果。')
            if limit and len(chosen) >= limit:
                state['selected'] = chosen
                state['scope_complete'] = len(chosen) >= total
                atomic_json(run_dir / 'state.json', state)
                return chosen
        pages = int(block.get('pages') or math.ceil(total / query['size']))
        if page >= pages:
            break
        page += 1
    state['selected'] = chosen
    state['scope_complete'] = len(chosen) >= state.get('matched_total', 0)
    if not state['scope_complete']:
        raise CollectionError('去重后公司数少于接口总数，结果可能已变化；请用 --refresh 重新查询。')
    atomic_json(run_dir / 'state.json', state)
    return chosen

def safe_csv(value):
    text = clean(value)
    return "'" + text if text.startswith(('=', '+', '-', '@', '\t', '\r')) else text

def write_results(run_dir, state, chosen, country, query, mode, output, client):
    rows, checks, companies = [], [], []
    for uid in chosen:
        entry = state['details'][uid]
        normalized, statuses = normalize_company(entry['record'], entry['data'], uid)
        rows.extend(normalized)
        checks.extend(statuses)
        companies.append({'company_uid': uid, 'name': normalized[0]['公司名'],
                          'member_id': normalized[0]['member ID'], 'detail_url': statuses[0]['详情页'],
                          'country': country.get('nameCn') or country.get('nameEn'),
                          'membership_codes': [item['code'] for item in entry['record'].get('vipListVoList') or []],
                          'checked_at': entry['checked_at']})
    masked = sum(1 for check in checks if any(value == '已脱敏' for key, value in check.items() if key.endswith('状态')))
    status = {'checked_at': max((company['checked_at'] for company in companies), default=timestamp()),
              'exported_at': timestamp(), 'country': country, 'query': query,
              'membership_names': MEMBERS, 'auth_mode': 'anonymous' if mode == 'anonymous' else 'session',
              'matched_total': state.get('matched_total'), 'company_count': len(chosen),
              'contact_rows': len(rows), 'contacts_with_masked_fields': masked,
              'scope_complete': state.get('scope_complete', False), 'requests_this_run': client.request_count,
              'pacing': client.guard.pacing_summary() if hasattr(client, 'guard') else {},
              'main_headers': HEADERS, 'companies': companies, 'rows': rows, 'field_status': checks}
    atomic_json(run_dir / 'result.json', status)
    output.parent.mkdir(parents=True, exist_ok=True)
    csv_path = output.with_suffix('.csv')
    csv_temp = csv_path.with_name(csv_path.name + '.tmp')
    with csv_temp.open('w', newline='', encoding='utf-8-sig') as handle:
        writer = csv.writer(handle)
        writer.writerow(HEADERS)
        writer.writerows([[safe_csv(row[header]) for header in HEADERS] for row in rows])
    csv_temp.replace(csv_path)
    atomic_json(output.with_suffix('.status.json'), {key: value for key, value in status.items() if key != 'rows'})
    return status

def main(argv=None):
    parser = argparse.ArgumentParser(description='JCtrans 普及版：空运、四类会员；默认测试两家公司。')
    parser.add_argument('--country', help='完整国家中文名或英文名；留空时询问')
    parser.add_argument('--limit', type=int, default=2, help='累计公司数量目标；2 为测试，0 为全部（分批续跑）')
    parser.add_argument('--session', type=Path, help='本地会话 JSON，默认读取同目录 session.json')
    parser.add_argument('--output', type=Path, help='Excel 输出路径，默认 outputs 目录')
    parser.add_argument('--interval', type=float, default=15, help='请求最短间隔下限；低于 15 秒仍按 15 秒，随机节奏可更长')
    parser.add_argument('--pace', choices=['cautious','slow'], default='cautious', help='随机节奏：cautious 谨慎（默认）；slow 更慢')
    parser.add_argument('--refresh', action='store_true', help='主动新建查询进度；不重置限额与冷却')
    parser.add_argument('--no-xlsx', action='store_true', help='仅导出 CSV 和 JSON')
    parser.add_argument('--export-result', type=Path, help='已有 result.json 离线重新导出，不联网')
    parser.add_argument('--acknowledge-review', action='store_true', help='人工检查账号后解除待确认状态；不能跳过冷却')
    parser.add_argument('--bind-resume', action='store_true', help='离线绑定同一账号的旧断点')
    parser.add_argument('--bind-named-account', action='store_true', help='离线按本地账号名绑定当前会话')
    parser.add_argument('--new-account', action='store_true', help='要求登录会话（兼容菜单 8/9/10）')
    parser.add_argument('--doctor', action='store_true', help='仅检查环境，不联网')
    args = parser.parse_args(argv)
    if args.limit < 0 or not math.isfinite(args.interval) or args.interval < 0:
        parser.error('limit 和 interval 必须是有效的非负数。')
    if args.doctor:
        import platform
        print('Python：' + sys.version.split()[0] + ' / ' + platform.machine())
        print('运行目录：' + str(ROOT))
        print('保护记录目录：' + str(protection_root()))
        print('额度配置：' + str(QUOTA_PATH))
        print(quota_description(load_quota_limits(QUOTA_PATH)))
        print('运行依赖：仅 Python 标准库，无需 Node、pip、Excel 或影刀。')
        print('断点：2.1.5；登录采集前输入本地账号名，按账号和国家续跑。')
        print('环境检测完成；未连接网站。')
        return 0
    if args.bind_resume or args.bind_named_account:
        with RunLock(protection_root()):
            _, mode = auth_headers(args.session)
            try:
                bind = checkpoints.bind_named_account if args.bind_named_account else checkpoints.bind_profile
                bind(DATA, mode, atomic_json)
            except EOFError:
                raise CollectionError('未确认，断点未改动。') from None
        return 0
    if args.export_result:
        if not args.output: parser.error('--export-result 需要 --output。')
        export_xlsx(args.export_result, args.output.resolve())
        print('离线 Excel 已导出：' + str(args.output.resolve()))
        return 0
    if args.acknowledge_review:
        with RunLock(protection_root()):
            Guard(interval=args.interval, pace=args.pace).acknowledge()
        print('已记录人工确认；请求预算和访问间隔保持不变。')
        return 0
    return run_collection(args)


def quota_description(limits):
    return (f"本地额度：单次 {limits.requests_per_run} 次请求 / {getattr(limits, 'max_run_minutes', 45)} 分钟；"
            f'滚动 24 小时 {limits.requests_per_24h} 次请求，'
            f'其中公司详情最多 {limits.company_details_per_24h} 次。')


def run_collection(args):
    limits = load_quota_limits(QUOTA_PATH)
    print(quota_description(limits), flush=True)
    guard_root = protection_root()
    with RunLock(guard_root):
        guard = Guard(root=guard_root, interval=args.interval, pace=args.pace, limits=limits)
        guard.check()
        headers, mode = auth_headers(args.session)
        try:
            if mode == 'anonymous':
                if args.new_account or args.limit == 0 or args.limit > 2:
                    raise CollectionError('请先导入会话（菜单 5）；未登录仅支持两家公司结构测试。')
                data_root, resume_profile = DATA, None
            else:
                data_root, resume_profile = checkpoints.select_run_account(DATA, mode, atomic_json, ask=input)
            country_text = (args.country or input('请输入国家（例如 马来西亚）：')).strip()
        except EOFError:
            raise CollectionError('输入已结束，已取消本次采集。') from None
        if not country_text:
            raise CollectionError('国家不能为空，已取消本次采集。')
        task_started = monotonic()
        try:
            return collect_country(args, country_text, data_root, resume_profile, headers, mode, guard)
        finally:
            print(f'本次任务总耗时：{format_elapsed(monotonic() - task_started)}', flush=True)


def collect_country(args, country_text, data_root, resume_profile, headers, mode, guard):
    client = Client(headers, args.interval, guard=guard)
    lookup_dir = data_root / 'lookups' / hashlib.sha256(country_text.encode()).hexdigest()[:12]
    try:
        country, codes, air = client.resolve_filters(country_text, lookup_dir)
    except (ValueError, KeyError, TypeError, AttributeError):
        guard.trip('筛选字典或本地缓存结构变化，需要人工复核')
    query = make_query(country['id'], codes, air)
    if resume_profile:
        run_dir = checkpoints.local_run(data_root, query)
        state_path = run_dir / 'state.json'
        state = checkpoints.load_run(data_root, run_dir, query, resume_profile, args.refresh,
                                     verified_checkpoint, timestamp)
        atomic_json(state_path, state)
    else:
        base_signature = hashlib.sha256(json.dumps([query, mode], sort_keys=True).encode()).hexdigest()[:16]
        pointer = data_root / 'active' / (base_signature + '.json')
        signature = base_signature
        if args.refresh:
            signature += '-' + datetime.now().strftime('%Y%m%d%H%M%S%f')
        elif pointer.exists():
            signature = read_json(pointer).get('run', '')
            if not re.fullmatch(base_signature + r'(?:-[0-9]{20})?', signature):
                raise CollectionError('当前查询指针格式异常。')
        atomic_json(pointer, {'run':signature})
        run_dir = data_root / 'runs' / signature
        run_dir.mkdir(parents=True, exist_ok=True)
        state_path = run_dir / 'state.json'
        state = read_json(state_path) if state_path.exists() else {'created_at': timestamp(), 'query': query}
        if state.get('query') != query: raise CollectionError('进度文件与当前筛选不符。')
        if state_path.exists() and time.time()-state_path.stat().st_mtime > 7*86400:
            raise CollectionError('该查询超过 7 天未更新；目录可能变化，请保留旧结果后用 --refresh 新建查询。')
    print(f'国家：{country.get("nameCn")} / {country.get("nameEn")}；空运；会员：' + '、'.join(MEMBERS))
    print('会话模式：' + ('未登录（仅验证结构，联系方式可能脱敏）' if mode == 'anonymous' else '本地会话（网站决定实际权益，脱敏立即停止）'))
    timing = guard.pace
    print(f'节奏：{timing["label"]}；请求间隔 {max(args.interval,timing["request"][0]):g}–{max(args.interval,timing["request"][1]):g} 秒起，详情阅读 {timing["company"][0]}–{timing["company"][1]} 秒，翻页停顿 {timing["page"][0]}–{timing["page"][1]} 秒。')
    print(f'分批：每 {timing["batch_requests"][0]}–{timing["batch_requests"][1]} 次请求休息约 {timing["batch_rest"][0]/60:g}–{timing["batch_rest"][1]/60:g} 分钟。')
    slug = re.sub(r'[^A-Za-z0-9_-]+', '_', country.get('nameEn') or 'country').strip('_')
    scope = '全部_累计进度' if args.limit == 0 else str(args.limit) + '家公司测试'
    filename = f'{slug}_空运会员_{scope}'
    if data_root != DATA:
        filename += '_' + data_root.name
    output = (args.output or ROOT / 'outputs' / f'{filename}.xlsx').resolve()
    stopped=None
    try:
        chosen = collect(client, query, run_dir, state, args.limit, bool(headers))
    except (CollectionError, KeyboardInterrupt, OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        state['scope_complete']=False
        state['last_stop_at']=timestamp()
        # Export all completed and verified company entries even on interrupt or quota stop.
        chosen = list(state.get('details', {}))
        stopped=error
    if chosen or stopped is None:
        state['selected']=chosen
        atomic_json(run_dir / 'state.json', state)
        summary = write_results(run_dir, state, chosen, country, query, mode, output, client)
        if not args.no_xlsx: export_xlsx(summary, output)
        print(f'已保存：{summary["company_count"]} 家公司，{summary["contact_rows"]} 行；匹配 {summary["matched_total"]} 家。')
        print(f'脱敏联系人行：{summary["contacts_with_masked_fields"]}；是否全部完成：{summary["scope_complete"]}。')
        print('输出：' + str(output if not args.no_xlsx else output.with_suffix('.csv')))
        print('来源与字段状态：' + str(output.with_suffix('.status.json')))
    if stopped:
        if isinstance(stopped,KeyboardInterrupt):
            print('已中断；重新运行同一国家即可续跑。')
            return 130
        if isinstance(stopped,CollectionError) and not guard.data['review'] and not any(part in str(stopped) for part in ('上限','网络连接失败')):
            guard.trip('返回的数据与筛选条件、分页或公司身份不符，需要人工复核')
        if isinstance(stopped,(ValueError,KeyError,TypeError,AttributeError)):
            guard.trip('接口数据或本地进度结构异常，需要人工复核')
        raise stopped
    return 0

if __name__ == '__main__':
    try:
        if hasattr(sys.stdout, 'reconfigure'): sys.stdout.reconfigure(encoding='utf-8')
        raise SystemExit(main())
    except KeyboardInterrupt:
        print('已中断；进度保留。', file=sys.stderr)
        raise SystemExit(130)
    except OSError:
        print('停止：本地文件无法读写。请检查目录权限、文件是否被 Excel 占用；进度仍保留。', file=sys.stderr)
        raise SystemExit(2)
    except (CollectionError, ValueError, KeyError, IndexError, TypeError, AttributeError):
        # CollectionError messages are ours; do not print arbitrary response data or session contents.
        error=sys.exc_info()[1]
        print('停止：' + (str(error) if isinstance(error,CollectionError) else '数据结构变化或文件无效，请先检查。'), file=sys.stderr)
        raise SystemExit(2)
