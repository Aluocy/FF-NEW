# -*- coding: utf-8 -*-
"""Generate a batch of one-paragraph short development letters.

Usage:
  python generate_short.py --config cfg.json --base-dir "C:/Users/2/Desktop/zeya/邮件" --dry-run
  python generate_short.py --config cfg.json --base-dir "C:/Users/2/Desktop/zeya/邮件"

Wraps dev-letter-batch's letter_toolkit (docx/xlsx/diversity) and adds the
short-letter gates: one body paragraph, 30-100 words, four elements only
(route + JC ID + quotation CTA + personal intro with website).
"""
import os
import re
import sys
import json
import argparse

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from letter_toolkit import (load_config, build_docx, clean_letters,
                            build_manifest, write_title_workbook,
                            add_aigc_label, check_text, check_batch_diversity)

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

SIGNATURE_PAT = re.compile(
    r"\b(?:best regards|kind regards|warm regards|sincerely|yours sincerely|"
    r"zeya\s*\||zeya\s*\|\s*cargo|chimon international logistics co\.?,?\s*ltd)\b", re.I)
BACKGROUND_PAT = re.compile(
    r"\b(?:founded in 2011|since 2011|beijing, tianjin, shanghai and shenzhen|"
    r"sinopec|teba|crrc|24/7|around the clock|whatsapp)\b", re.I)
EMPTY_TITLE_PAT = re.compile(
    r"^(?:a brief introduction|field notes on|an open question|at a glance|"
    r"without the sales pitch)", re.I)
ZEYA_INTRO = "Here's Zeya from CHIMON (www.chimon.com.cn)"
# 2026-12-22 用户红线：推荐自家产品 与 需要报价援助 必须分段
ASSISTANCE_PAT = re.compile(
    r"\b(?:urgent(?:ly)?|need your help|need your urgent help|asking for your help|"
    r"your help is urgently needed|value your urgent help)\b", re.I)
OLD_SITE_CTA_PAT = re.compile(
    r"(?:see|at|:|details at|learn more at|visit|more at|full details at|"
    r"full routing at|routing details at)\s+www\.chimon\.com\.cn", re.I)


def check_structure(cfg):
    """硬校验目录结构/内部命名：内部一律用完整文件夹名（含变体后缀）。

    2026-12-21 用户纠正：外层文件夹叫 `巴西(短)直客`，内部就必须是
    `开发-巴西(短)直客/` + `巴西(短)直客开发<N>-FF_ *.docx` +
    `巴西(短)直客开发标题.xlsx`，不得只留国家名。
    标准 xx自动化 文件夹同理：core = 文件夹名去掉尾部「自动化」。
    """
    problems = []
    out_dir = str(cfg.get("out_dir") or "").strip()
    if not out_dir:
        return ["BAD_STRUCTURE:no_out_dir"]
    # 外层文件夹必须带尾部「自动化」，和 xx自动化 一模一样（2026-12-21 用户红线）
    if not out_dir.endswith("自动化"):
        problems = ["BAD_STRUCTURE:out_dir_must_end_with_自动化:%s" % out_dir]
        return problems
    core = out_dir[:-3]  # 去掉尾部「自动化」，保留变体后缀
    canon_prefix = core + "开发"
    prefix = str(cfg.get("prefix") or "").strip()
    doc_folder = str(cfg.get("doc_folder") or "").strip()
    xlsx_name = str(cfg.get("xlsx_name") or "").strip()
    sheet_title = str(cfg.get("sheet_title") or "").strip()
    if prefix != canon_prefix:
        problems.append("BAD_PREFIX:%s != %s" % (prefix, canon_prefix))
    if doc_folder != "开发-" + core:
        problems.append("BAD_STRUCTURE:doc_folder=%r != %r" % (doc_folder, "开发-" + core))
    if xlsx_name != canon_prefix + "标题.xlsx":
        problems.append("BAD_STRUCTURE:xlsx_name=%r != %r" % (xlsx_name, canon_prefix + "标题.xlsx"))
    if sheet_title != canon_prefix + "标题":
        problems.append("BAD_STRUCTURE:sheet_title=%r != %r" % (sheet_title, canon_prefix + "标题"))
    return problems


def check_short_letter(item, cfg):
    """Return list of problem codes for one short letter."""
    problems = []
    paras = item.get("paragraphs", [])
    nonempty = [p.strip() for p in paras if str(p).strip()]
    v = cfg.get("validation") or {}
    sv = v.get("short") or {}
    min_w = int(sv.get("min_words", 30))
    max_w = int(sv.get("max_words", 100))
    max_p = int(sv.get("max_paragraphs", 2))
    title = str(item.get("title", ""))
    if EMPTY_TITLE_PAT.search(title):
        problems.append("EMPTY_TITLE:" + title[:40])
    if len(nonempty) > max_p:
        problems.append("TOO_MANY_PARAGRAPHS:%d" % len(nonempty))
    if len(nonempty) < 2:
        problems.append("TOO_FEW_PARAGRAPHS:%d" % len(nonempty))
        return problems
    if nonempty[0] != "Dear {{name}},":
        problems.append("DEAR_NAME_MISSING:" + nonempty[0][:40])
    body_paras = nonempty[1:]
    body = "\n".join(body_paras)
    words = " ".join(body_paras).split()
    n = len(words)
    if n < min_w:
        problems.append("TOO_FEW_WORDS:%d" % n)
    if n > max_w:
        problems.append("TOO_MANY_WORDS:%d" % n)
    if SIGNATURE_PAT.search(body):
        problems.append("SIGNATURE_NOT_ALLOWED")
    if BACKGROUND_PAT.search(body):
        problems.append("BACKGROUND_NOT_ALLOWED")
    if len(re.findall(r"www\.chimon\.com\.cn", body, re.I)) != 1:
        problems.append("WEBSITE_COUNT_INVALID")
    if len(re.findall(r"JC ID:\s*158928", body, re.I)) != 1:
        problems.append("JC_ID_COUNT_INVALID")
    if ZEYA_INTRO not in body_paras[-1]:
        problems.append("ZEYA_INTRO_MISSING")
    if OLD_SITE_CTA_PAT.search(body):
        problems.append("OLD_WEBSITE_CTA")
    if not re.search(r"\bquotation\b", body, re.I):
        problems.append("NO_QUOTATION_CTA")
    # 2026-12-22 用户红线：产品推荐段与「急需报价援助」段必须分段
    if ASSISTANCE_PAT.search(body):
        if len(body_paras) < 2 or ASSISTANCE_PAT.search(body_paras[0]):
            problems.append("ASSISTANCE_NOT_SEPARATED")
    body = "\n".join(paras)
    problems.extend(check_text(body, cfg, paras))
    return problems


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--config", required=True)
    ap.add_argument("--base-dir", help="override cfg.base_dir")
    ap.add_argument("--out-dir", help="override cfg.out_dir")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()

    cfg = load_config(a.config, a.base_dir, a.out_dir)
    cfg["letters"] = clean_letters(cfg["letters"], cfg)

    fatal = []
    struct_problems = check_structure(cfg)
    if struct_problems:
        fatal.append({"letter": 0, "problems": struct_problems})
    letters = cfg["letters"]
    if not letters:
        fatal.append({"letter": 0, "problems": ["NO_LETTERS"]})
    for i, item in enumerate(letters, 1):
        problems = check_short_letter(item, cfg)
        if problems:
            fatal.append({"letter": i, "problems": problems})
    div = check_batch_diversity(letters, cfg)
    if div:
        fatal.append({"letter": 0, "problems": div})
    if fatal:
        print(json.dumps({"result": "FAIL", "fatal": fatal},
                         ensure_ascii=False, indent=2))
        raise SystemExit(2)

    manifest = build_manifest(cfg)
    if a.dry_run:
        print(json.dumps({"result": "DRY_RUN_OK", "count": len(manifest),
                          "doc_dir": cfg["doc_dir"], "xlsx": cfg["xlsx_path"],
                          "manifest": manifest}, ensure_ascii=False, indent=2))
        return

    os.makedirs(cfg["doc_dir"], exist_ok=True)
    for m, item in zip(manifest, letters):
        build_docx(cfg["style_doc"], os.path.join(cfg["doc_dir"], m["file"]),
                   item["paragraphs"])
    state = write_title_workbook(cfg, manifest)
    label = "not-needed"
    if state == "written":
        label = add_aigc_label(cfg["xlsx_path"])
    print(json.dumps({"result": "OK", "count": len(manifest),
                      "doc_dir": cfg["doc_dir"], "xlsx": cfg["xlsx_path"],
                      "title_workbook": state, "aigc_label": label,
                      "manifest": manifest}, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
