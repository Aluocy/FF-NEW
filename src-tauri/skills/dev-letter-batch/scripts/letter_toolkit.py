# -*- coding: utf-8 -*-
"""Reusable toolkit for market development-letter batches.

Used by generate_letters.py / verify_letters.py. No hard-coded workspace path:
every output location comes from the config or --base-dir.
"""
import os
import re
import sys
import glob
import json
import copy
import zipfile
import subprocess
import difflib
from xml.sax.saxutils import escape
from xml.etree import ElementTree as ET

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
HERE = os.path.dirname(os.path.abspath(__file__))
SKILL_DIR = os.path.dirname(HERE)
DEFAULT_STYLE = os.path.join(SKILL_DIR, "assets", "style_base.docx")
DEFAULT_TEMPLATE = os.path.join(SKILL_DIR, "assets", "master_template.docx")

RPR = ('<w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" '
       'w:eastAsia="微软雅黑" w:cs="Arial"/><w:sz w:val="22"/>'
       '<w:szCs w:val="22"/>{bold}</w:rPr>')

# --- Hard rule (user, 2026-12-03): no sign-off block at the end of a letter ---
# A letter must end with the contact line. Any trailing signature / job title /
# company line / date / separator is a defect, not a style choice.
SIGNATURE_PARA = re.compile(
    r"^\s*(?:"
    r"Zeya\s*[|｜/]"                       # Zeya | Cargo | CHIMON, Zeya / CHIMON
    r"|Zeya\b[^.!?]{0,40}\|\s*CHIMON"      # Zeya (anything) | CHIMON
    r"|Zeya\s*$"                           # bare "Zeya"
    r"|best\s+regards?,?\s*Zeya"           # Best regards, Zeya
    r"|kind\s+regards?,?\s*Zeya"
    r"|Zeya\s*,?\s*Cargo\b"
    r")\s*$",
    re.I)
SIGNATURE_ANY = re.compile(r"Zeya\s*[|｜/]\s*Cargo\b|Zeya\s*[|｜/]\s*CHIMON", re.I)
# A bare closing salutation ("Saludos cordiales," / "Best regards," ...) is part of
# the sign-off block: the letter must stop at the contact sentence.
CLOSING_PARA = re.compile(
    r"^\s*(?:saludos\s+cordiales|atentamente|atenciosamente|cordialmente|un\s+saludo|"
    r"best\s+regards|kind\s+regards|warm\s+regards|regards|best\s+wishes|sincerely|"
    r"yours\s+(?:sincerely|faithfully)|mit\s+freundlichen\s+grüßen|"
    r"с\s+уважением|よろしくお願いいたします|감사합니다|此致|敬礼|顺颂商祺)"
    r"[,，.。:：]?\s*$",
    re.I)

# --- Hard rule (user, 2026-12-07): every letter opens with the merge field ---
# First paragraph must be the literal "Dear {{name}}," so the downstream mail
# merge can replace the addressee. "Dear Partner", "[Name]", "{Name}" and
# "{{Name}}" are not acceptable substitutes.
DEAR_NAME_RE = re.compile(r"^Dear \{\{name\}\},$")
DEAR_NAME_VARIANT = re.compile(r"\{\{\s*Name\s*\}\}|\bDear\s*\[|\{Name\}|\[Name\]|\{\{\s*name\s*\}\}(?!,)")


def strip_signature(paragraphs):
    """Drop trailing signature paragraphs from a letter body (list of str)."""
    out = list(paragraphs)
    changed = False
    while True:
        while out and not str(out[-1]).strip():
            out.pop()
        if out and (SIGNATURE_PARA.match(str(out[-1]).strip()) or CLOSING_PARA.match(str(out[-1]).strip())):
            out.pop()
            changed = True
            continue
        break
    while out and not str(out[-1]).strip():
        out.pop()
    return out, changed



# ---------------------------------------------------------------------------
# Config
# ---------------------------------------------------------------------------
def load_config(path, base_dir_override=None, out_dir_override=None):
    with open(path, "r", encoding="utf-8") as f:
        cfg = json.load(f)
    if base_dir_override:
        cfg["base_dir"] = base_dir_override
    if not cfg.get("base_dir"):
        raise SystemExit("config.base_dir is empty: the user must choose the output root directory")
    if out_dir_override:
        cfg["out_dir"] = out_dir_override
    cfg.setdefault("country_cn", "")
    cfg.setdefault("prefix", (cfg.get("country_cn") or "市场") + "开发")
    cfg.setdefault("out_dir", (cfg.get("country_cn") or "市场") + "自动化")
    cfg.setdefault("doc_folder", "开发-" + (cfg.get("country_cn") or "市场"))
    cfg.setdefault("xlsx_name", cfg["prefix"] + "标题.xlsx")
    cfg.setdefault("sheet_title", cfg["prefix"] + "标题")
    cfg["base_dir"] = os.path.abspath(os.path.expanduser(cfg["base_dir"]))
    cfg["out_root"] = os.path.join(cfg["base_dir"], cfg["out_dir"])
    cfg["doc_dir"] = os.path.join(cfg["out_root"], cfg["doc_folder"])
    cfg["xlsx_path"] = os.path.join(cfg["out_root"], cfg["xlsx_name"])
    cfg["style_doc"] = os.path.abspath(os.path.expanduser(
        cfg.get("style_doc") or DEFAULT_STYLE))
    cfg["template_doc"] = os.path.abspath(os.path.expanduser(
        cfg.get("template_doc") or DEFAULT_TEMPLATE))
    return cfg


# ---------------------------------------------------------------------------
# DOCX reading / building
# ---------------------------------------------------------------------------
def read_docx_paragraphs(path):
    """Return plain-text paragraphs from a docx (read-only)."""
    with zipfile.ZipFile(path) as z:
        root = ET.fromstring(z.read("word/document.xml").decode("utf-8"))
    return ["".join(t.text or "" for t in p.iter(W + "t"))
            for p in root.iter(W + "p")]


def read_docx_marked_paragraphs(path):
    """Like read_docx_paragraphs, but restores the '# ' bold-heading marker."""
    with zipfile.ZipFile(path) as z:
        root = ET.fromstring(z.read("word/document.xml").decode("utf-8"))
    out = []
    for p in root.iter(W + "p"):
        text = "".join(t.text or "" for t in p.iter(W + "t"))
        if text and p.find(".//" + W + "b") is not None:
            text = "# " + text
        out.append(text)
    return out


def split_master_letters(paras, marker="Dear Partner"):
    """Split the master template into its 10 letters by the greeting marker."""
    starts = [i for i, t in enumerate(paras) if marker in t]
    if not starts:
        raise SystemExit("master template: no letter marker found")
    starts.append(len(paras))
    return [paras[starts[i]:starts[i + 1]] for i in range(len(starts) - 1)]


def make_p(text, kind):
    if kind == "empty":
        return "<w:p/>"
    ppr = ('<w:pPr><w:ind w:left="480" w:hanging="240"/></w:pPr>'
           if kind == "bullet" else "")
    bold = "<w:b/>" if kind == "head" else ""
    return ('<w:p>' + ppr + '<w:r>' + RPR.format(bold=bold) +
            '<w:t xml:space="preserve">' + escape(text) + "</w:t></w:r></w:p>")


def build_docx(style_doc, out_path, paragraphs):
    """Write a docx reusing the style package, replacing word/document.xml only.

    Paragraph markers: "" blank, "• " bullet, "# " bold heading.
    """
    if not os.path.isfile(style_doc):
        raise SystemExit("style doc not found: " + style_doc)
    with zipfile.ZipFile(style_doc) as z:
        raw = z.read("word/document.xml").decode("utf-8")
        doc_open = re.search(r"<w:document\b[^>]*>", raw).group(0)
        m = re.search(r"<w:sectPr\b.*?</w:sectPr>", raw, re.S)
        sect = m.group(0) if m else ""
        parts = []
        for t in paragraphs:
            if t == "":
                parts.append(make_p("", "empty"))
            elif t.startswith("• "):
                parts.append(make_p(t, "bullet"))
            elif t.startswith("# "):
                parts.append(make_p(t[2:], "head"))
            else:
                parts.append(make_p(t, "normal"))
        xml = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
               doc_open + "<w:body>" + "".join(parts) + sect +
               "</w:body></w:document>")
        os.makedirs(os.path.dirname(out_path), exist_ok=True)
        with zipfile.ZipFile(out_path, "w", zipfile.ZIP_DEFLATED) as out:
            for item in z.infolist():
                if item.filename == "word/document.xml":
                    continue
                out.writestr(copy.copy(item), z.read(item.filename))
            out.writestr("word/document.xml", xml.encode("utf-8"))


# ---------------------------------------------------------------------------
# IATA code cleanup (full names -> 3-letter codes)
# ---------------------------------------------------------------------------
DEFAULT_CITY_MAP = {
    "Ho Chi Minh City": "SGN", "Hanoi": "HAN", "Shenzhen": "SZX",
    "Chengdu": "CTU", "Bangkok": "BKK", "Guangzhou": "CAN",
    "Beijing": "PEK", "Incheon": "ICN", "Almaty": "ALA",
    "Tashkent": "TAS", "Moscow": "SVO", "Amsterdam": "AMS",
    "London": "LHR", "Liege": "LGG", "Frankfurt": "FRA",
}
DEFAULT_KEEP = ["Beijing, Tianjin, Shanghai and Shenzhen"]


def to_codes(text, city_map=None, keep_phrases=None):
    """Collapse 'Shenzhen (SZX)' and 'SZX (Shenzhen)' to 'SZX'.

    Keep-phrases (the company background city list) are protected verbatim.
    """
    city_map = city_map or DEFAULT_CITY_MAP
    keep_phrases = keep_phrases if keep_phrases is not None else DEFAULT_KEEP
    holders = {}
    for i, phrase in enumerate(keep_phrases):
        key = "\u0000KEEP%d\u0000" % i
        holders[key] = phrase
        text = text.replace(phrase, key)
    names = "|".join(sorted((re.escape(k) for k in city_map), key=len, reverse=True))
    codes = "|".join(sorted(set(city_map.values())))
    text = re.sub(r"\b(" + names + r")\s+\((" + codes + r")\)",
                  lambda m: city_map[m.group(1)], text)
    text = re.sub(r"\b(" + codes + r")\s+\((" + names + r")\)",
                  lambda m: m.group(1), text)
    for key, phrase in holders.items():
        text = text.replace(key, phrase)
    return text


def clean_letters(letters, cfg):
    # Hard rule first, regardless of code_cleanup: a letter ends with the
    # contact line, never with a "Zeya | Cargo | CHIMON" style sign-off.
    letters = [{"title": item["title"],
                "paragraphs": strip_signature(item["paragraphs"])[0]}
               for item in letters]
    cc = cfg.get("code_cleanup") or {}
    if not cc.get("enabled", True):
        return letters
    city_map = cc.get("city_map") or DEFAULT_CITY_MAP
    keep = cc.get("keep_phrases", DEFAULT_KEEP)
    out = []
    for item in letters:
        out.append({"title": item["title"],
                    "paragraphs": [to_codes(p, city_map, keep)
                                   if isinstance(p, str) else p
                                   for p in item["paragraphs"]]})
    return out


# ---------------------------------------------------------------------------
# Title workbook
# ---------------------------------------------------------------------------
def build_manifest(cfg):
    """Return [{'a','b','file'}] for the configured letters."""
    manifest = []
    for i, item in enumerate(cfg["letters"], 1):
        title = item["title"]
        if "_" in title or ":" in title:
            raise SystemExit("letter %d title must not contain '_' or ':': %s" % (i, title))
        stem = "%s%d-FF_ %s" % (cfg["prefix"], i, title)
        manifest.append({"a": "%s%d" % (cfg["prefix"], i),
                         "b": "FF: " + title,
                         "file": stem + ".docx"})
    return manifest


XLSX_NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
XLSX_MAIN = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
XLSX_REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PKG_REL = "http://schemas.openxmlformats.org/package/2006/relationships"


def _col_index(letters):
    n = 0
    for ch in letters:
        n = n * 26 + (ord(ch) - 64)
    return n


def read_xlsx_rows(path):
    """Read the first worksheet with the stdlib only (no openpyxl needed).

    Returns (rows, max_col); rows is [(A, B), ...] with string/None values.
    Handles inline strings, shared strings, cached formula values and numbers.
    """
    with zipfile.ZipFile(path) as z:
        names = set(z.namelist())
        shared = []
        if "xl/sharedStrings.xml" in names:
            root = ET.fromstring(z.read("xl/sharedStrings.xml"))
            for si in root.iter(XLSX_NS + "si"):
                shared.append("".join(t.text or "" for t in si.iter(XLSX_NS + "t")))
        sheet = "xl/worksheets/sheet1.xml"
        if sheet not in names:
            cands = sorted(n for n in names
                           if n.startswith("xl/worksheets/") and n.endswith(".xml"))
            if not cands:
                raise ValueError("no worksheet found in " + path)
            sheet = cands[0]
        root = ET.fromstring(z.read(sheet))
        table = {}
        max_col = 0
        for c in root.iter(XLSX_NS + "c"):
            m = re.match(r"([A-Z]+)([0-9]+)", c.get("r") or "")
            if not m:
                continue
            col, r = m.group(1), int(m.group(2))
            max_col = max(max_col, _col_index(col))
            kind = c.get("t")
            if kind == "inlineStr":
                val = "".join(t.text or "" for t in c.iter(XLSX_NS + "t"))
            else:
                v = c.find(XLSX_NS + "v")
                if v is None or v.text is None:
                    val = None
                elif kind == "s":
                    val = shared[int(v.text)]
                elif kind == "b":
                    val = "TRUE" if v.text == "1" else "FALSE"
                else:
                    val = v.text
            table.setdefault(r, {})[col] = val
    rows = [(table.get(i, {}).get("A"), table.get(i, {}).get("B"))
            for i in range(1, max(table) + 1)] if table else []
    return rows, max_col


def write_xlsx_minimal(path, rows, sheet_title="Sheet1", width_a=18, width_b=95):
    """Write a two-column Arial-11 title workbook using zipfile only.

    Fallback for environments without openpyxl; keeps the same visual layout.
    """
    def cell(ref, value, bold):
        return ('<c r="%s" s="%d" t="inlineStr">'
                '<is><t xml:space="preserve">%s</t></is></c>'
                % (ref, 1 if bold else 2,
                   escape("" if value is None else str(value))))

    body = "".join(
        '<row r="%d">%s%s</row>' % (i, cell("A%d" % i, a, True),
                                      cell("B%d" % i, b, False))
        for i, (a, b) in enumerate(rows, 1))
    safe_title = re.sub(r"[\[\]:*?/\\]", "", str(sheet_title))[:31] or "Sheet1"
    sheet = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
             '<worksheet xmlns="%s"><cols>'
             '<col min="1" max="1" width="%d" customWidth="1"/>'
             '<col min="2" max="2" width="%d" customWidth="1"/>'
             '</cols><sheetData>%s</sheetData></worksheet>'
             % (XLSX_MAIN, width_a, width_b, body))
    styles = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
              '<styleSheet xmlns="%s">'
              '<fonts count="2">'
              '<font><sz val="11"/><name val="Arial"/></font>'
              '<font><b/><sz val="11"/><name val="Arial"/></font>'
              '</fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills>'
              '<borders count="1"><border/></borders>'
              '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
              '<cellXfs count="3">'
              '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'
              '<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment vertical="center"/></xf>'
              '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1"><alignment vertical="center"/></xf>'
              '</cellXfs></styleSheet>' % XLSX_MAIN)
    types = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
             '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
             '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
             '<Default Extension="xml" ContentType="application/xml"/>'
             '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
             '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
             '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
             '</Types>')
    root_rels = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                 '<Relationships xmlns="%s">'
                 '<Relationship Id="rId1" Type="%s/officeDocument" Target="xl/workbook.xml"/>'
                 '</Relationships>' % (PKG_REL, XLSX_REL))
    workbook = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<workbook xmlns="%s" xmlns:r="%s"><sheets>'
                '<sheet name="%s" sheetId="1" r:id="rId1"/>'
                '</sheets></workbook>' % (XLSX_MAIN, XLSX_REL, escape(safe_title)))
    wb_rels = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
               '<Relationships xmlns="%s">'
               '<Relationship Id="rId1" Type="%s/worksheet" Target="worksheets/sheet1.xml"/>'
               '<Relationship Id="rId2" Type="%s/styles" Target="styles.xml"/>'
               '</Relationships>' % (PKG_REL, XLSX_REL, XLSX_REL))
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", types)
        z.writestr("_rels/.rels", root_rels)
        z.writestr("xl/workbook.xml", workbook)
        z.writestr("xl/_rels/workbook.xml.rels", wb_rels)
        z.writestr("xl/worksheets/sheet1.xml", sheet)
        z.writestr("xl/styles.xml", styles)


def write_title_workbook(cfg, manifest):
    """Write (or leave unchanged) the title workbook.

    Prefers openpyxl for full styling; falls back to a stdlib-only writer so
    generation/verification never depend on a third-party package being present.
    """
    path = cfg["xlsx_path"]
    os.makedirs(os.path.dirname(path), exist_ok=True)
    wanted = [(m["a"], m["b"]) for m in manifest]
    if os.path.exists(path):
        try:
            existing, _ = read_xlsx_rows(path)
            existing = [(a, b) for a, b in existing if a is not None or b is not None]
            if existing == wanted:
                return "unchanged"
        except Exception:
            pass
    try:
        import openpyxl
        from openpyxl.styles import Font, Alignment
        wb = openpyxl.Workbook()
        ws = wb.active
        ws.title = cfg["sheet_title"][:31]
        ws.column_dimensions["A"].width = max(18, len(cfg["prefix"]) + 6)
        ws.column_dimensions["B"].width = 95
        for r, m in enumerate(manifest, 1):
            ws.cell(r, 1, m["a"]).font = Font(name="Arial", size=11, bold=True)
            c = ws.cell(r, 2, m["b"])
            c.font = Font(name="Arial", size=11)
            c.alignment = Alignment(vertical="center")
        ws.freeze_panes = "A1"
        wb.properties.title = cfg["sheet_title"]
        wb.save(path)
    except ImportError:
        write_xlsx_minimal(path, wanted, cfg["sheet_title"][:31],
                           max(18, len(cfg["prefix"]) + 6), 95)
    except PermissionError:
        raise SystemExit("title workbook is open/locked, close it and retry: " + path)
    return "written"


def add_aigc_label(xlsx_path):
    """Best-effort: call the sheet-generation aigc_label.py if available."""
    script = os.environ.get("AIGC_LABEL_SCRIPT")
    if not script:
        hits = glob.glob(os.path.join(
            os.path.expanduser("~"), ".workbuddy", "plugins", "cache", "**",
            "aigc_label.py"), recursive=True)
        if hits:
            script = max(hits, key=os.path.getmtime)
    if not script or not os.path.isfile(script):
        return "skipped (aigc_label.py not found)"
    r = subprocess.run([sys.executable, script, xlsx_path, "--platform", "WORKBUDDY"],
                       capture_output=True, text=True, encoding="utf-8", errors="replace")
    return "ok" if r.returncode == 0 else "failed: " + (r.stderr or r.stdout)[:200]


# ---------------------------------------------------------------------------
# Validation
# ---------------------------------------------------------------------------
def check_text(body, cfg, paras=None):
    """Return a list of problem codes for one letter body."""
    v = cfg.get("validation") or {}
    lang = cfg.get("language") or {}
    miss = []
    for pat in v.get("required", []):
        if not re.search(pat, body):
            miss.append("FACT_MISSING:" + pat)
    for pat in v.get("banned", []):
        if re.search(pat, body, re.I):
            miss.append("BANNED:" + pat)
    # Red line: no sign-off block. Letters end with the contact line.
    if SIGNATURE_ANY.search(body):
        miss.append("SIGNATURE_NOT_ALLOWED:Zeya|Cargo|CHIMON")
    if paras:
        tail = [p.strip() for p in paras if p.strip()]
        if tail and SIGNATURE_PARA.match(tail[-1]):
            miss.append("SIGNATURE_NOT_ALLOWED:trailing_block")
        if tail and CLOSING_PARA.match(tail[-1]):
            miss.append("SIGNATURE_NOT_ALLOWED:closing_salutation")
    if "[country]" in body.lower() or "[airline" in body.lower():
        miss.append("PLACEHOLDER_LEFT")
    # Red line: opening line is always the merge field.
    if paras:
        firstp = next((str(p).strip() for p in paras if str(p).strip()), "")
        if not DEAR_NAME_RE.match(firstp):
            miss.append("DEAR_NAME_MISSING:" + firstp[:40])
        elif DEAR_NAME_VARIANT.search(body.replace("Dear {{name}},", "", 1)):
            miss.append("DEAR_NAME_VARIANT")
    elif DEAR_NAME_VARIANT.search(body):
        miss.append("DEAR_NAME_VARIANT")
    scan = body
    for phrase in (cfg.get("code_cleanup") or {}).get("keep_phrases", DEFAULT_KEEP):
        scan = scan.replace(phrase, "")
    left = [w for w in v.get("full_names", []) if w in scan]
    if left:
        miss.append("FULL_NAME:" + ",".join(left))
    brackets = re.findall(r"\b[A-Z]{3}\s*\([A-Za-z ]+\)|\b[A-Za-z ]+\s*\([A-Z]{3}\)", scan)
    if brackets:
        miss.append("BRACKET:" + str(brackets[:2]))
    if paras is not None:
        minp = v.get("min_paragraphs", 5)
        if len([p for p in paras if p.strip()]) < minp:
            miss.append("TOO_FEW_PARAGRAPHS")
    if lang.get("russian"):
        if not re.search(r"[\u0400-\u04FF]", body):
            miss.append("NO_RUSSIAN")
        if paras:
            # The opening line is the merge field, so the local greeting sits
            # in paragraph 2~3; look at the first few paragraphs, not just [0].
            head = "\n".join(paras[:3])
            if not re.search(r"[\u0400-\u04FF]", head):
                miss.append("RU_NOT_FIRST")
            if not re.search(r"[\u0400-\u04FF]", "\n".join(paras[-4:])):
                miss.append("RU_CTA_MISSING")
    if lang.get("telegram_first") and body.find("Telegram") > body.find("WhatsApp"):
        miss.append("WHATSAPP_BEFORE_TELEGRAM")
    for pat in v.get("extra_regex_fail", []):
        if re.search(pat, body):
            miss.append("EXTRA_FAIL:" + pat)
    # Cross-language duplication: a fact must not be stated in both the local
    # language and English. Keep the non-English version, drop the English one.
    for pair in v.get("bilingual_unique", []):
        keep_pat = pair.get("keep") or pair.get("non_english")
        drop_pat = pair.get("drop") or pair.get("english")
        if keep_pat and drop_pat and re.search(keep_pat, body, re.I) and re.search(drop_pat, body, re.I):
            miss.append("BILINGUAL_DUP:" + drop_pat)
    # Anti-redundancy: one fact stated once per letter (see references/anti_redundancy.md).
    red = v.get("redundancy") or {}
    if red:
        limit = red.get("max_occurrences", 1)
        for phrase in red.get("phrases", []):
            n = len(re.findall(re.escape(phrase), body, re.I))
            if n > limit:
                miss.append("REDUNDANT:%s x%d" % (phrase, n))
        max_fs = red.get("max_fs_chars")
        if max_fs and paras:
            for i, p in enumerate(paras):
                if "FS (FlyArystan)" in p:
                    n = len(p) + sum(len(q) for q in paras[i + 1:i + 3] if q.strip())
                    if n > max_fs:
                        miss.append("FS_SECTION_TOO_LONG:%d" % n)
                    break
    return miss


def verify_delivery(cfg, manifest=None):
    """Read back every docx + the title workbook. Returns (problems, stats).

    Uses the stdlib-only xlsx reader so a missing openpyxl can never turn a
    verification run into a false PASS (or a silent crash).
    """
    manifest = manifest or build_manifest(cfg)
    doc_dir, xlsx = cfg["doc_dir"], cfg["xlsx_path"]
    files = [f for f in glob.glob(os.path.join(doc_dir, "*.docx"))
             if not os.path.basename(f).startswith("~$")]
    problems = []
    stats = []
    read_items = []
    if len(files) != len(manifest):
        problems.append(("dir", "DOC_COUNT:%d expected %d" % (len(files), len(manifest))))
    if not os.path.isfile(xlsx):
        problems.append(("xlsx", "MISSING_TITLE_WORKBOOK"))
        return problems, stats
    try:
        xrows, max_col = read_xlsx_rows(xlsx)
    except Exception as e:
        problems.append(("xlsx", "UNREADABLE_TITLE_WORKBOOK:%s" % e))
        xrows, max_col = [], 0
    live_rows = [(a, b) for a, b in xrows if a is not None or b is not None]
    if max_col not in (0, 2) or len(live_rows) != len(manifest):
        problems.append(("xlsx", "SHAPE:%dx%d" % (len(live_rows), max_col)))
    for i, m in enumerate(manifest, 1):
        f = os.path.join(doc_dir, m["file"])
        name = m["file"]
        miss = []
        if not os.path.isfile(f):
            miss.append("MISSING_DOCX")
        else:
            with zipfile.ZipFile(f) as z:
                xml = z.read("word/document.xml").decode("utf-8")
                if z.testzip() is not None:
                    miss.append("BROKEN_ZIP")
            root = ET.fromstring(xml)
            paras = ["".join(t.text or "" for t in p.iter(W + "t"))
                     for p in root.iter(W + "p")]
            body = "\n".join(paras)
            miss.extend(check_text(body, cfg, paras))
            read_items.append({"title": m["b"],
                               "paragraphs": [p.strip() for p in paras if p.strip()]})
            if 'w:ascii="Arial"' not in xml:
                miss.append("FONT_NOT_ARIAL")
        a, b = xrows[i - 1] if i - 1 < len(xrows) else (None, None)
        b = b or ""
        if a != m["a"]:
            miss.append("BAD_A_VALUE")
        if not isinstance(b, str) or not b.startswith("FF: "):
            miss.append("BAD_B_PREFIX")
        elif name[len(m["a"]) + 1:-5] != b.replace(":", "_", 1):
            miss.append("TITLE_MISMATCH")
        stats.append((i, name, miss))
        if miss:
            problems.append((i, miss))
    for d in check_batch_diversity(read_items, cfg):
        problems.append(("diversity", d))
    return problems, stats


# ---------------------------------------------------------------------------
# Cross-letter diversity (user feedback 2026-12-04: "the letters are all the same")
# ---------------------------------------------------------------------------
def _norm_para(text):
    return re.sub(r"\s+", " ", str(text)).strip().lower()


def check_batch_diversity(items, cfg):
    """Audit the batch as a whole, not letter by letter.

    items: [{'title': str, 'paragraphs': [str, ...]}, ...]

    Single-letter checks (required / banned / redundancy) can never detect
    "10 letters = 1 template with two changed sentences", so a config without
    validation.diversity is itself a defect.
    """
    v = cfg.get("validation") or {}
    d = v.get("diversity")
    if d is None:
        return ["DIVERSITY_NOT_CONFIGURED"]
    if d.get("enabled") is False:
        return []
    max_sim = float(d.get("max_similarity", 0.70))
    max_shared = float(d.get("max_shared_ratio", 0.35))
    min_unique = int(d.get("min_unique_paragraphs", 3))
    n = len(items)
    if n < 2:
        return ["DIVERSITY_TOO_FEW_LETTERS"]
    problems = []
    paras = [[_norm_para(p) for p in (it.get("paragraphs") or []) if str(p).strip()]
             for it in items]
    counter = {}
    for ps in paras:
        for p in set(ps):
            counter[p] = counter.get(p, 0) + 1
    shared_at = max(2, int(n * float(d.get("shared_threshold", 0.8))))
    for i, ps in enumerate(paras, 1):
        total = sum(len(p) for p in ps) or 1
        shared = sum(len(p) for p in ps if counter.get(p, 0) >= shared_at)
        if shared / total > max_shared:
            problems.append("SHARED_PARAS:%d:%.2f" % (i, shared / total))
        own = sum(1 for p in ps if counter.get(p, 0) == 1)
        if own < min_unique:
            problems.append("UNIQUE_PARAS:%d:%d" % (i, own))
    texts = ["\n".join(ps) for ps in paras]
    for i in range(n):
        for j in range(i + 1, n):
            r = difflib.SequenceMatcher(None, texts[i], texts[j]).ratio()
            if r > max_sim:
                problems.append("TOO_SIMILAR:%d~%d:%.3f" % (i + 1, j + 1, r))
    titles = [_norm_para(it.get("title") or "") for it in items]
    for i in range(n):
        for j in range(i + 1, n):
            if titles[i] == titles[j]:
                problems.append("TITLE_DUP:%d~%d" % (i + 1, j + 1))
    return problems
