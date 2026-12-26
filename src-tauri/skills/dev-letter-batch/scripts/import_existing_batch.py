# -*- coding: utf-8 -*-
"""Reverse-import an already delivered letter batch into a reusable JSON config.

Useful when the user wants the same batch regenerated into a different root
directory, or wants an existing batch to become the starting point for a new market.

Usage:
  python import_existing_batch.py --doc-dir ".../开发-越南" \
      --xlsx ".../越南开发标题.xlsx" --prefix "越南开发" \
      --country-cn "越南" --output ../assets/preset_vietnam.json
"""
import os
import re
import sys
import json
import glob
import argparse
from letter_toolkit import read_docx_marked_paragraphs, DEFAULT_KEEP

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--doc-dir", required=True)
    ap.add_argument("--xlsx", required=True)
    ap.add_argument("--prefix", required=True, help="e.g. 越南开发")
    ap.add_argument("--country-cn", required=True, help="e.g. 越南")
    ap.add_argument("--output", required=True)
    ap.add_argument("--russian", action="store_true")
    ap.add_argument("--telegram-first", action="store_true")
    a = ap.parse_args()

    files = glob.glob(os.path.join(a.doc_dir, "*.docx"))

    def number(path):
        m = re.search(re.escape(a.prefix) + r"(\d+)-", os.path.basename(path))
        return int(m.group(1)) if m else 10 ** 6

    files.sort(key=number)
    letters = []
    for f in files:
        name = os.path.basename(f)
        m = re.search(re.escape(a.prefix) + r"\d+-FF_ (.*)\.docx$", name)
        if not m:
            raise SystemExit("unexpected filename: " + name)
        letters.append({"title": m.group(1),
                        "paragraphs": read_docx_marked_paragraphs(f)})

    cfg = {
        "base_dir": "",
        "country_cn": a.country_cn,
        "prefix": a.prefix,
        "out_dir": a.country_cn + "自动化",
        "doc_folder": "开发-" + a.country_cn,
        "xlsx_name": a.prefix + "标题.xlsx",
        "sheet_title": a.prefix + "标题",
        "style_doc": "",
        "template_doc": "",
        "language": {"russian": a.russian, "telegram_first": a.telegram_first},
        "code_cleanup": {"enabled": True, "keep_phrases": DEFAULT_KEEP},
        "validation": {
            "required": [],
            "banned": ["\\[country", "\\[airline"],
            "full_names": [],
            "min_paragraphs": 5,
            "extra_regex_fail": []
        },
        "letters": letters,
    }
    os.makedirs(os.path.dirname(os.path.abspath(a.output)), exist_ok=True)
    with open(a.output, "w", encoding="utf-8") as f:
        json.dump(cfg, f, ensure_ascii=False, indent=2)
    print(json.dumps({"output": os.path.abspath(a.output),
                      "letters": len(letters),
                      "note": "fill validation.required / full_names before reuse"},
                     ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
