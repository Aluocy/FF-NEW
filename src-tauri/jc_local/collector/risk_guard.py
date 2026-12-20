"""Conservative persistent request budgets. No retry, spoofing or proxy rotation."""
import json
import os
import math
import random
import time
from dataclasses import dataclass, fields
from pathlib import Path
from email.utils import parsedate_to_datetime

class CollectionError(RuntimeError):
    pass

@dataclass(frozen=True)
class QuotaLimits:
    requests_per_24h: int = 100
    company_details_per_24h: int = 75
    requests_per_run: int = 40
    max_run_minutes: int = 45

    def __post_init__(self):
        for field in fields(self):
            value = getattr(self, field.name)
            if type(value) is not int or value < 1:
                raise CollectionError(f'quota.json：{field.name} 必须是正整数。')
        if self.company_details_per_24h > self.requests_per_24h:
            raise CollectionError('quota.json：24 小时公司详情额度不能超过 24 小时总请求额度。')
        if self.requests_per_run > self.requests_per_24h:
            raise CollectionError('quota.json：单次请求额度不能超过 24 小时总请求额度。')


def load_quota_limits(path):
    try:
        config = json.loads(Path(path).read_text(encoding='utf-8-sig'))
    except FileNotFoundError:
        return QuotaLimits()
    except (OSError, UnicodeError, ValueError):
        raise CollectionError('无法读取 quota.json，请用记事本检查 JSON 格式。') from None
    allowed = {field.name for field in fields(QuotaLimits)}
    required = allowed - {'max_run_minutes'}
    if not isinstance(config, dict) or not required <= config.keys() <= allowed:
        raise CollectionError('quota.json 必须保留三个请求额度键，可选 max_run_minutes 设置单次时长。')
    return QuotaLimits(**config)


class RunLock:
    def __init__(self, root):
        self.path = Path(root) / 'collector.lock'
        self.handle = None
    def __enter__(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.handle = self.path.open('a+b')
        self.handle.seek(0)
        if not self.handle.read(1):
            self.handle.write(b'0'); self.handle.flush()
        self.handle.seek(0)
        try:
            if os.name == 'nt':
                import msvcrt
                msvcrt.locking(self.handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            self.handle.close(); self.handle = None
            raise CollectionError('另一个采集程序正在运行，请关闭后再试。') from None
        return self
    def __exit__(self, *args):
        if self.handle:
            self.handle.seek(0)
            if os.name == 'nt':
                import msvcrt
                msvcrt.locking(self.handle.fileno(), msvcrt.LK_UNLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.handle, fcntl.LOCK_UN)
            self.handle.close()

def protection_root():
    base = os.environ.get('LOCALAPPDATA') if os.name == 'nt' else None
    return (Path(base) if base else Path.home() / '.local/share') / 'JCtransCollector'

PACING = {
    'cautious': {
        'label': '谨慎随机', 'startup': (5, 12), 'request': (15, 25),
        'company': (18, 35), 'page': (25, 45),
        'batch_requests': (6, 10), 'batch_rest': (90, 180),
    },
    'slow': {
        'label': '更慢随机', 'startup': (10, 22), 'request': (22, 40),
        'company': (32, 60), 'page': (45, 90),
        'batch_requests': (4, 7), 'batch_rest': (180, 300),
    },
}

class Guard:
    MIN_INTERVAL = 15
    WINDOW = 86400
    def __init__(self, root=None, interval=15, clock=time.time, sleep=time.sleep,
                 pace='cautious', rng=None, limits=None):
        self.limits = limits if limits is not None else QuotaLimits()
        self.root = Path(root) if root is not None else protection_root()
        self.root.mkdir(parents=True, exist_ok=True)
        self.path = self.root / 'safety.json'
        self.clock, self.sleep = clock, sleep
        if pace not in PACING:
            raise CollectionError('随机节奏档位无效，请选择 cautious 或 slow。')
        self.pace_name = pace
        self.pace = PACING[pace]
        self.rng = rng if rng is not None else random.SystemRandom()
        self.interval = max(self.MIN_INTERVAL, float(interval))
        if not math.isfinite(self.interval):
            raise CollectionError('访问间隔必须是有限数值。')
        self.count = 0
        self.run_started_at = None
        if self.path.exists():
            try:
                self.data = json.loads(self.path.read_text(encoding='utf-8'))
                if self.data.get('version') not in (1, 2): raise ValueError()
                for key in ('requests', 'companies'):
                    if not isinstance(self.data[key], list): raise ValueError()
                    if any(not self.valid_time(v) for v in self.data[key]): raise ValueError()
                for key in ('last_request', 'clock_seen', 'cooldown_until'):
                    if not self.valid_time(self.data[key]): raise ValueError()
                if not isinstance(self.data['review'], bool): raise ValueError()
                if not isinstance(self.data.get('reason'), str): raise ValueError()
                if self.data['version'] == 1:
                    # Migrate without clearing quota, cooldown, or manual-review requirements.
                    used = len(self.data['requests'])
                    old_rest = self.data['last_request'] + 120 if used and used % 10 == 0 else 0
                    self.data.update(version=2, next_allowed_at=max(
                        self.data['last_request'] + self.MIN_INTERVAL, old_rest),
                        pause_until=old_rest, batch_remaining=self.rng.randint(*self.pace['batch_requests']))
                    self.save()
                for key in ('next_allowed_at', 'pause_until'):
                    if not self.valid_time(self.data[key]): raise ValueError()
                remaining = self.data['batch_remaining']
                if isinstance(remaining, bool) or not isinstance(remaining,int) or not 1 <= remaining <= 10:
                    raise ValueError()
            except (ValueError, KeyError, TypeError):
                raise CollectionError('保护记录损坏，已停止。请保留 safety.json 排查，不能自动重置额度。') from None
        else:
            self.data = dict(version=2, requests=[], companies=[], last_request=0,
                             clock_seen=0, cooldown_until=0, review=False, reason='',
                             next_allowed_at=0, pause_until=0,
                             batch_remaining=self.rng.randint(*self.pace['batch_requests']))
    @staticmethod
    def valid_time(value):
        return not isinstance(value,bool) and isinstance(value,(int,float)) and math.isfinite(value) and value >= 0
    def save(self):
        tmp = self.path.with_suffix('.tmp')
        tmp.write_text(json.dumps(self.data, ensure_ascii=False, indent=2), encoding='utf-8')
        tmp.replace(self.path)
    def check(self):
        now = self.clock()
        if now < self.data['clock_seen'] - 60:
            raise CollectionError('系统时间回退，保护性停止；请先校准系统时间。')
        self.data['clock_seen'] = max(now, self.data['clock_seen'])
        if now < self.data['cooldown_until']:
            remaining = math.ceil(self.data['cooldown_until'] - now)
            raise CollectionError(f'保护冷却中，至少还需 {remaining} 秒；重启不会解除。原因：' + self.data['reason'])
        if self.data['review']:
            raise CollectionError('需要先在浏览器人工检查账号和权限，再使用菜单 4 确认。原因：' + self.data['reason'])
        for key in ('requests', 'companies'):
            self.data[key] = [v for v in self.data[key] if v > now-self.WINDOW]
    def check_budget(self, company):
        self.check()
        limits = self.limits
        if self.run_started_at is not None and self.clock()-self.run_started_at >= limits.max_run_minutes * 60:
            raise CollectionError(f'本次已达 {limits.max_run_minutes} 分钟时长上限；已保存进度，请稍后手动续跑。')
        if self.count >= limits.requests_per_run:
            raise CollectionError(f'本次已达 {limits.requests_per_run} 次请求上限；已保存进度，请稍后手动续跑。')
        if len(self.data['requests']) >= limits.requests_per_24h:
            raise CollectionError(f'滚动 24 小时已达 {limits.requests_per_24h} 次请求上限；请稍后续跑。')
        if company and len(self.data['companies']) >= limits.company_details_per_24h:
            raise CollectionError(f'滚动 24 小时已达 {limits.company_details_per_24h} 次公司详情请求上限；请稍后续跑。')
    def deadline(self):
        minimum = self.data['last_request'] + self.interval if self.data['last_request'] else 0
        return max(minimum, self.data['next_allowed_at'], self.data['pause_until'])
    def reserve(self, company=False):
        self.check_budget(company)
        if self.run_started_at is None:
            self.run_started_at = self.clock()
            self.data['next_allowed_at'] = max(self.data['next_allowed_at'],
                self.clock() + self.rng.uniform(*self.pace['startup']))
            self.save()  # Save before waiting. A restart may extend but never shorten the pending deadline.
        wait = self.deadline() - self.clock()
        if wait > 0:
            reason = '批次休息' if self.data['pause_until'] > self.clock() else '随机停顿'
            print(f'{self.pace["label"]} / {reason}：等待 {math.ceil(wait)} 秒（Ctrl+C 可停止并保存）。', flush=True)
        last_report = self.clock()
        while wait > 0:
            self.sleep(min(wait, 30))
            self.check_budget(company)
            wait = self.deadline() - self.clock()
            if wait > 0 and self.clock()-last_report >= 60:
                print(f'继续休息，还剩 {math.ceil(wait)} 秒。', flush=True)
                last_report = self.clock()
        now = self.clock()
        self.data['requests'].append(now)
        if company: self.data['companies'].append(now)
        self.data['last_request'] = now
        self.data['clock_seen'] = max(now, self.data['clock_seen'])
        # Commit both the attempt and its next deadline before any outbound network operation.
        self.data['next_allowed_at'] = max(self.data['next_allowed_at'],
            now + max(self.interval, self.rng.uniform(*self.pace['request'])))
        self.data['batch_remaining'] -= 1
        if self.data['batch_remaining'] == 0:
            self.data['pause_until'] = max(self.data['pause_until'],
                now + self.rng.uniform(*self.pace['batch_rest']))
            self.data['batch_remaining'] = self.rng.randint(*self.pace['batch_requests'])
        self.count += 1
        self.save()
    def after_response(self, kind):
        # Dwell starts after a successful response, representing time to read a result.
        if kind not in ('company','page'):
            return
        self.check()
        self.data['next_allowed_at'] = max(self.data['next_allowed_at'],
            self.clock() + self.rng.uniform(*self.pace[kind]))
        self.save()
    def pacing_summary(self):
        return {'profile':self.pace_name, **self.pace,
                'max_run_minutes':self.limits.max_run_minutes,
                'request_limit':self.limits.requests_per_24h,
                'company_limit':self.limits.company_details_per_24h,
                'run_request_limit':self.limits.requests_per_run}
    def trip(self, reason, seconds=3600):
        self.data['review'] = True
        self.data['reason'] = reason
        self.data['cooldown_until'] = max(self.data['cooldown_until'], self.clock()+seconds)
        self.save()
        raise CollectionError(reason + '；已停止，不重试。冷却后需人工检查并确认。')
    def acknowledge(self):
        if self.clock() < self.data['cooldown_until']:
            raise CollectionError('冷却时间尚未结束，不能人工解除。')
        self.data['review'] = False
        self.data['reason'] = ''
        self.save()
    def retry_after(self, value):
        try:
            seconds = float(value)
        except (ValueError, TypeError):
            try:
                seconds = parsedate_to_datetime(value).timestamp() - self.clock()
            except (ValueError, TypeError, OverflowError):
                seconds = 0
        if not math.isfinite(seconds): seconds = 0
        return max(3600, seconds)
