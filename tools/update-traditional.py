"""Regenerate the Traditional Chinese UI catalog using Windows NLS."""
import ctypes
from pathlib import Path
import json
import re

root = Path(__file__).resolve().parents[1] / 'src'
map_string = ctypes.windll.kernel32.LCMapStringEx
map_string.argtypes = [ctypes.c_wchar_p, ctypes.c_uint, ctypes.c_wchar_p, ctypes.c_int,
                       ctypes.c_wchar_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_int64]

def convert(text):
    out = ctypes.create_unicode_buffer(len(text) * 4 + 4)
    if not map_string('zh-CN', 0x04000000, text, -1, out, len(out), None, None, 0):
        raise ctypes.WinError()
    return out.value

edits = {'詢盤':'詢價', '工作台':'工作臺', '軟件':'軟體', '文件夾':'資料夾',
         '文件':'檔案', '默認':'預設', '數據':'資料', '信息':'資訊', '文本':'文字',
         '圖標':'圖示', '日誌':'日誌', '郵件':'郵件', '便箋':'便箋', '連接':'連線',
         '鼠標':'滑鼠', '滾輪':'滾輪', '屏幕':'螢幕', '瀏覽器擴展':'瀏覽器擴充功能',
         '卡車':'卡車', '收貨':'收貨', '打印':'列印', '計算機':'電腦', '激活':'啟用',
         '導出':'匯出', '導入':'匯入', '原字段':'原欄位', '字段':'欄位', '鍵盤':'鍵盤', '清除空行':'清除空白行'}

def localized(text):
    for src, dst in edits.items():
        text = text.replace(src, dst)
    return text.replace('连接', '連線')

keys = set()
for file in (root/'i18n').glob('*.txt'):
    keys.update(line.split('|',1)[0].replace('↵','\n') for line in file.read_text(encoding='utf-8').splitlines() if line and not line.startswith('#'))
for file in root.rglob('*'):
    if file.suffix not in ('.ts','.vue'): continue
    source=file.read_text(encoding='utf-8')
    keys.update(value for value in re.findall(r"'([^'\r\n]{1,190})'", source) if re.search(r'[\u3400-\u9fff]',value))
keys.update(['繁體中文','简体中文','需要连接模型','模板管理'])
characters={ch for key in keys for ch in key if '\u3400'<=ch<='\u9fff'}
for c in range(0x3400,0xa000):
    ch=chr(c)
    mapped=convert(ch)
    if mapped!=ch: characters.add(ch)
result={key:localized(convert(key)) for key in sorted(keys|characters)}
result={k:v for k,v in result.items() if k!=v}
(root/'i18n'/'traditional.json').write_text(json.dumps(result,ensure_ascii=False,sort_keys=True,indent=1)+'\n',encoding='utf-8')
