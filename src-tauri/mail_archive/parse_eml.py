"""Parse user-selected EML files without rendering HTML or accessing the network."""
import hashlib
import ipaddress
import json
import re
import sys
from email import policy
from email.parser import BytesParser
from email.utils import parsedate_to_datetime
from html.parser import HTMLParser
from pathlib import Path

MAX_FILE = 128 * 1024 * 1024
MAX_BODY = 2_000_000


class PlainText(HTMLParser):
    blocks = set('address article blockquote br div footer h1 h2 h3 h4 h5 h6 header hr li p pre section table tr ul ol'.split())
    hidden = set('head script style template'.split())

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []
        self.skip = []

    def handle_starttag(self, tag, attrs):
        if tag in self.hidden:
            self.skip.append(tag)
        if not self.skip and tag in self.blocks:
            self.parts.append('\n')
        if not self.skip and tag in ('td', 'th'):
            self.parts.append(' ')

    def handle_endtag(self, tag):
        if self.skip and self.skip[-1] == tag:
            self.skip.pop()
        if not self.skip and tag in self.blocks:
            self.parts.append('\n')

    def handle_data(self, text):
        if not self.skip:
            self.parts.append(text)


def field(msg, key, limit=65536):
    try:
        return ', '.join(str(value) for value in msg.get_all(key, [])).replace('\x00', '')[:limit]
    except (ValueError, TypeError, LookupError, IndexError):
        return ', '.join(value for name, value in msg.raw_items() if name.lower() == key.lower()).replace('\x00', '')[:limit]


def addresses(msg, key):
    found = {}
    for token in re.findall(r'[0-9a-fA-F:.]+', field(msg, key)):
        try:
            found[str(ipaddress.ip_address(token))] = None
        except ValueError:
            pass
    return ', '.join(found)


def body_text(part):
    if part is None:
        return ''
    decoded = part.get_payload(decode=True) or b''
    charset = part.get_content_charset()
    for encoding in dict.fromkeys(filter(None, (charset, 'utf-8-sig', 'gb18030', 'windows-1252'))):
        try:
            text = decoded.decode(encoding)
            break
        except (UnicodeError, LookupError):
            pass
    else:
        text = decoded.decode('utf-8', 'replace')
    if part.get_content_type() == 'text/html':
        parser = PlainText()
        parser.feed(text)
        parser.close()
        text = re.sub(r'\n(?:[ \t]*\n){2,}', '\n\n', ''.join(parser.parts))
    return text.replace('\x00', '').strip()


def read_eml(path):
    with path.open('rb') as source:
        raw = source.read(MAX_FILE + 1)
    if len(raw) > MAX_FILE:
        raise ValueError('文件超过 128 MiB')
    if raw.startswith(b'\xef\xbb\xbf'):
        raw = raw[3:]
    msg = BytesParser(policy=policy.default).parsebytes(raw)
    if not any(key in msg for key in ('From', 'To', 'Subject', 'Date', 'Message-ID', 'MIME-Version', 'Received')):
        raise ValueError('未识别到邮件头')
    date = field(msg, 'Date')
    sent = None
    try:
        time = parsedate_to_datetime(date)
        if time.tzinfo is not None:
            sent = int(time.timestamp())
    except (ValueError, OverflowError, OSError):
        pass
    attachments = []
    for part in msg.walk():
        if part is not msg:
            name = part.get_filename()
            if name:
                attachments.append(name.replace('\x00', ''))
    body = body_text(msg.get_body(preferencelist=('plain', 'html')) or (msg if msg.get_content_maintype() == 'text' else None))
    if len(body) > MAX_BODY:
        raise ValueError('正文超过 200 万字符')
    message_id = field(msg, 'Message-ID').strip()
    if len(message_id.encode('utf-8', 'replace')) > 1024:
        message_id = ''
    return dict(message_id=message_id,
                fingerprint=hashlib.sha256(raw.replace(b'\r\n', b'\n')).hexdigest(),
                subject=field(msg, 'Subject'), sender=field(msg, 'From'),
                recipients=field(msg, 'To'), cc=field(msg, 'Cc'),
                date_text=date, sent_at=sent, body=body,
                attachments=', '.join(attachments)[:65536], received_ip=addresses(msg, 'Received'),
                originating_ip=addresses(msg, 'X-Originating-IP'), file_name=path.name)


if __name__ == '__main__':
    for line in sys.stdin.buffer:
        path = Path(json.loads(line))
        try:
            result = {'mail': read_eml(path)}
        except (RecursionError, UnicodeError, ValueError, OSError, LookupError, TypeError, IndexError) as exc:
            result = {'error': str(exc) if type(exc) is ValueError and str(exc) in {
                '文件超过 128 MiB', '未识别到邮件头', '正文超过 200 万字符'} else '文件无法读取或邮件格式无效'}
        print(json.dumps(result, ensure_ascii=True), flush=True)
