#!/usr/bin/env python3
"""Generate the no-header 4-column WhatsApp icebreaker xlsx from a JSON config.

Columns: A=message, B=Chinese translation, C=word-by-word notes, D=grammar notes.
Every message must contain the literal placeholder {name}.
"""
import argparse
import glob
import json
import math
import os
import re
import subprocess
import sys
from collections import Counter

try:
    sys.stdout.reconfigure(encoding="utf-8")
except Exception:
    pass

import openpyxl  # supplied by the desktop spreadsheet runtime

from openpyxl.styles import Alignment, Border, Font, PatternFill, Side

COLUMNS = ["message", "cn", "words", "grammar"]
WIDTHS = {"A": 62, "B": 54, "C": 58, "D": 64}
HEADER_WORDS = {"文案", "破冰文案", "破冰话术", "message", "text", "content"}
URL_RE = re.compile(r"https?://|www\.|wa\.me", re.I)
# 只列「即使含合法 {name} 子串也要拦截」的写法；{Name}/{nombre}/{names} 等
# 不含合法 {name}（区分大小写），已由 MISSING_PLACEHOLDER 拦下。
BAD_PLACEHOLDER_RE = re.compile(
    r"\[Name\]|\[Nombre\]|\{\{name\}\}|【名字】|（名字）|\(name\)",
    re.I,
)
MASS_RE = re.compile(
    r"dear all|hi team|to whom it may concern|各位好|mass outreach|dear sir or madam", re.I
)
URGENT_RE = re.compile(
    r"act now|last chance|limited slots|best price guaranteed|cheapest|lowest price|"
    r"保证最低价|限时|最后机会", re.I
)
EMOJI_RE = re.compile("[\U0001F300-\U0001FAFF\u2600-\u27BF]")
# WhatsApp red lines: no signature block, no em dash.
SIGNATURE_RE = re.compile(
    r"Zeya\s*[|｜/]\s*(?:Cargo\b|CHIMON\b)"
    r"|\b(?:best\s+regards|kind\s+regards|warm\s+regards|sincerely|"
    r"yours\s+(?:sincerely|faithfully)|此致|敬礼)\b",
    re.I,
)
EM_DASH_RE = re.compile(r"[\u2014\u2013]")


def _norm(text):
    text = re.sub(r"\{name\}", " ", text or "", flags=re.I)
    return re.sub(r"[^\w]+", " ", text, flags=re.UNICODE).strip().lower()


def validate(items):
    errors, warnings = [], []
    if not items:
        errors.append("EMPTY_ITEMS: 配置里没有文案")
        return errors, warnings
    if str(items[0].get("message", "")).strip() in HEADER_WORDS:
        errors.append("HEADER_ROW: 第一列第一行疑似表头，必须无表头")

    seen, openings, ctas = set(), [], []
    for idx, item in enumerate(items, 1):
        msg = str(item.get("message", "") or "")
        for key in COLUMNS:
            if not str(item.get(key, "") or "").strip():
                errors.append(f"ROW{idx}: EMPTY_{key.upper()} 为空")

        if "{name}" not in msg:
            errors.append(f"ROW{idx}: MISSING_PLACEHOLDER 文案必须含字面量 {{name}}")
        if SIGNATURE_RE.search(msg):
            errors.append(f"ROW{idx}: SIGNATURE_FORBIDDEN WhatsApp 文案不得写署名/签名块")
        if EM_DASH_RE.search(msg):
            errors.append(f"ROW{idx}: EM_DASH_FORBIDDEN 不得使用破折号 —/–")
        if BAD_PLACEHOLDER_RE.search(msg):
            errors.append(f"ROW{idx}: BAD_PLACEHOLDER 出现非标准姓名占位符")
        if URL_RE.search(msg):
            errors.append(f"ROW{idx}: URL_FORBIDDEN 文案不得含链接")
        if MASS_RE.search(msg):
            errors.append(f"ROW{idx}: MASS_TONE 含群发口吻")
        if URGENT_RE.search(msg):
            errors.append(f"ROW{idx}: SPAM_URGENCY 含无依据的紧急/极限价格话术")
        if msg in seen:
            errors.append(f"ROW{idx}: DUPLICATE_MESSAGE 与前条文案完全相同")
        seen.add(msg)

        lines = [ln for ln in msg.splitlines() if ln.strip()]
        opening = _norm(lines[0]) if lines else ""
        if not opening:
            opening = _norm(msg)
        openings.append(" ".join(opening.split()[:6]))

        cta = lines[-1] if lines else ""
        ctas.append(_norm(cta))

        emojis = len(EMOJI_RE.findall(msg))
        if emojis > 1:
            warnings.append(f"ROW{idx}: TOO_MANY_EMOJI emoji 数量 {emojis}")
        if msg.count("!") > 1:
            warnings.append(f"ROW{idx}: TOO_MANY_EXCLAMATIONS 叹号多于 1 个")
        caps = [
            w for w in re.findall(r"\b[A-Z]{4,}\b", msg)
            if w not in {"CHIMON", "WORKBUDDY", "AIGC"}
        ]
        if caps:
            warnings.append(f"ROW{idx}: ALL_CAPS {','.join(sorted(set(caps)))}")
        if not (80 <= len(msg) <= 220):
            warnings.append(f"ROW{idx}: LENGTH {len(msg)} 字符，建议 80-220")
        if not (3 <= len(lines) <= 4):
            warnings.append(f"ROW{idx}: LINE_COUNT {len(lines)} 行，建议 3-4 行")

    for key, count in Counter(openings).items():
        if count > 1:
            errors.append(f"OPENING_REPEATED: 前 6 词相同的开场出现 {count} 次 ({key!r})")
    for key, count in Counter(ctas).items():
        if count > 2:
            warnings.append(f"CTA_REPEATED: 相同 CTA 出现 {count} 次 ({key!r})")
    if len(items) >= 4:
        no_emoji = sum(1 for it in items if not EMOJI_RE.search(str(it.get("message", "") or "")))
        if no_emoji < 2:
            warnings.append("EMOJI_IN_EVERY_ROW: 每条都放 emoji，建议至少两条不放")

    return errors, warnings


def _display_units(text):
    return sum(2 if ord(ch) > 127 else 1 for ch in str(text))


def _estimated_lines(text, width):
    total = 0
    for seg in str(text).split("\n"):
        total += max(1, math.ceil(_display_units(seg) / max(10, width - 4)))
    return total


def _row_height(item):
    lines = max(
        _estimated_lines(item.get(key, ""), WIDTHS[col])
        for col, key in zip("ABCD", COLUMNS)
    )
    return min(409, max(60, lines * 15 + 8))


def add_aigc_label(xlsx_path):
    script = os.environ.get("AIGC_LABEL_SCRIPT")
    if not script:
        hits = glob.glob(os.path.join(
            os.path.expanduser("~"), ".workbuddy", "plugins", "cache", "**", "aigc_label.py"
        ), recursive=True)
        if hits:
            script = max(hits, key=os.path.getmtime)
    if not script or not os.path.isfile(script):
        return "skipped (aigc_label.py not found)"
    r = subprocess.run(
        [sys.executable, script, xlsx_path, "--platform", "WORKBUDDY"],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    return "ok" if r.returncode == 0 else "failed: " + (r.stderr or r.stdout)[:200]


def write_xlsx(config, items, output):
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = str(config.get("sheet_title") or f"{config.get('country', '')}破冰文案")[:31] or "破冰文案"
    wb.properties.title = f"{config.get('country', '')}whatsapp破冰"
    wb.properties.keywords = "WORKBUDDY generated"

    thin = Side(style="thin", color="FFBFBFBF")
    border = Border(left=thin, right=thin, top=thin, bottom=thin)
    font = Font(name="Microsoft YaHei", size=10, color="FF1A1A1A")
    align = Alignment(horizontal="left", vertical="top", wrap_text=True)

    for row_idx, item in enumerate(items, start=1):
        for col_idx, key in enumerate(COLUMNS, start=1):
            cell = ws.cell(row=row_idx, column=col_idx, value=str(item.get(key, "") or ""))
            cell.font = font
            cell.alignment = align
            cell.border = border
            if row_idx % 2 == 1:
                cell.fill = PatternFill("solid", fgColor="FFF2F5FB")
        ws.row_dimensions[row_idx].height = _row_height(item)

    for col, width in WIDTHS.items():
        ws.column_dimensions[col].width = width
    ws.sheet_view.showGridLines = False

    parent = os.path.dirname(os.path.abspath(output))
    if parent and not os.path.isdir(parent):
        raise FileNotFoundError(f"输出目录不存在: {parent}")
    wb.save(output)
    return add_aigc_label(output)


def verify_xlsx(path, expected):
    wb = openpyxl.load_workbook(path)
    ws = wb.active
    max_col = ws.max_column
    max_row = ws.max_row
    problems = []
    if max_col > 4:
        problems.append(f"列数 {max_col} > 4")
    if max_row != expected:
        problems.append(f"行数 {max_row} != 预期 {expected}")
    for row in range(1, max_row + 1):
        value = ws.cell(row=row, column=1).value
        if not value:
            problems.append(f"A{row} 为空")
        elif "{name}" not in str(value):
            problems.append(f"A{row} 缺少 {{name}}")
        elif SIGNATURE_RE.search(str(value)):
            problems.append(f"A{row} 含署名/签名块")
        elif EM_DASH_RE.search(str(value)):
            problems.append(f"A{row} 含破折号 —/–")
        for col in range(2, 5):
            if not ws.cell(row=row, column=col).value:
                problems.append(f"{chr(64 + col)}{row} 为空")
    print(f"VERIFY: {'FAIL' if problems else 'PASS'} | rows={max_row} cols={max_col}")
    for p in problems:
        print("  - " + p)
    return 1 if problems else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", required=True, help="UTF-8 JSON 配置路径")
    parser.add_argument("--output", help="输出 xlsx 绝对路径（--check-only 时可不填）")
    parser.add_argument("--check-only", action="store_true", help="只校验 JSON，不写文件")
    parser.add_argument("--verify", action="store_true", help="回读校验已生成的 xlsx")
    args = parser.parse_args()

    with open(args.input, "r", encoding="utf-8") as fh:
        config = json.load(fh)
    items = config.get("items", [])

    if args.verify:
        if not args.output:
            parser.error("--verify 需要 --output")
        return verify_xlsx(args.output, len(items))

    errors, warnings = validate(items)
    print(f"CHECK: {'FAIL' if errors else 'PASS'} | items={len(items)}")
    for e in errors:
        print("  ERROR " + e)
    for w in warnings:
        print("  WARN  " + w)
    if errors:
        return 1
    if args.check_only:
        return 0

    if not args.output:
        parser.error("生成模式需要 --output")
    label = write_xlsx(config, items, args.output)
    print(f"SAVED: {args.output}")
    print(f"AIGC_LABEL: {label}")
    return verify_xlsx(args.output, len(items))


if __name__ == "__main__":
    sys.exit(main())
