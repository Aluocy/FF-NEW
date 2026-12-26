# -*- coding: utf-8 -*-
"""
从"邮件库导出表"抽取四类清单：失效邮箱 + 新增联系方式 + 名称纠错 + 询盘交互邮箱。
==========================================================
输入是一份 Excel 邮件库导出（典型 13 列邮件头：
id/subject/from_user/cc/to_user/content/sendtime/...），本脚本读取 subject 与
content 列，按退信/签名档/询盘措辞抽取，输出四个 JSON 供 clean_customer_emails.py 使用。

用法:
  python extract_from_mails.py <基准xlsx路径> [输出目录]
  例: python extract_from_mails.py "邮件/email_db/email_content/261217-1718.xlsx" ".sheet-materials/261217-1718"

输出:
  invalid_emails.json  失效邮箱清单（证据/置信度/是否需核对）
  new_contacts.json    新增联系方式清单（email/phone/whatsapp）
  name_corrections.json 名称纠错清单（旧称呼→回信自称，按邮箱配对）
  inquiry_emails.json  询盘交互邮箱清单（对方明确询价/问价/要报价，需从客户表删除）
  extract_index.md     抽取说明与统计

名称纠错（2026-12-17 新增）：
  开发信称呼对方 A（Dear A），回信里对方自称 B（from 显示名 / My name is / 签名），
  A≠B 时也可据回信修正称呼。只认【对方自己】的名字，回贴的我方签名不算。

询盘交互邮箱（2026-12-18 新增，口径=明确询价才算）：
  只认【对方发来的邮件】（from 非内部域名），且正文明确出现询价/问价/要报价/索价目/
  问运价舱位交期 等实质询盘措辞，才判为"已有询盘交互"，其邮箱从客户表删除。
  防御：①剥离引用原文(> 行 / On...wrote / -----Original Message-----)后再判定，
        避免把我方开发信里的报价话术当成对方询盘；②排除退信与自动回复/离职休假；
        ③只抽该回信发件人邮箱，不在正文全量扫邮箱。
  置信度：正文明确询价句=high 直接删；仅主题含 inquiry/询价 或正文只有弱关键词
          (price/rate/quote 单词)=medium 需核对，不自动删。

关键判定（已固化 2026-12-15 复核结论）:
  - 主题含 Undeliverable / 正文含 couldn't be delivered / wasn't found at / no mailbox
    的，为【强证据退信】，直接判 high、need_check=False（不再当"需核对"漏删）。
  - 只抽真正指向的那个失效收件邮箱，不把正文回贴的整封原文里所有邮箱都当失效。
  - 内部域名（如公司自己域名）的邮箱不作为新客户联系方式。
"""
import os, re, sys, json
from collections import Counter, defaultdict

try:
    import openpyxl
except ImportError:
    sys.exit("需要 openpyxl: pip install openpyxl")

EMAIL_RE = re.compile(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}")

# 退信/不可达主题关键词
BOUNCE_SUBJECT = (
    "undeliverable", "undelivered", "returned mail", "returned:", "delivery failed",
    "delivery status notification", "failure notice", "mail delivery subsystem",
    "退信", "邮件退回", "无法送达",
)
# 退信正文关键词（用于主题不明显时兜底）
BOUNCE_BODY = (
    "no mailbox here by that name", "user unknown", "recipient address rejected",
    "mailbox unavailable", "5.1.1", "550 ", "couldn't be delivered", "wasn't found at",
)
# 强证据：确认真实失效，直接 high，不需核对
STRONG = (
    "undeliverable", "couldn't be delivered", "wasn't found at",
    "no mailbox", "no mailbox here", "user unknown", "5.1.1",
)
# 明确指向失效收件人的模式（按优先级）
BOUNCE_PATTERNS = [
    re.compile(r"Bounced mail sent to\s+([\w.\-+]+@[\w.\-]+\.\w{2,})", re.I),
    re.compile(r"Failed recipient:\s*([\w.\-+]+@[\w.\-]+\.\w{2,})", re.I),
    re.compile(r"([\w.\-+]+@[\w.\-]+\.\w{2,})\s*:\s*host\s+.*?said:\s*5\d\d", re.I | re.S),
    re.compile(r"Your message to\s+([\w.\-+]+@[\w.\-]+\.\w{2,})\s*couldn't be delivered", re.I),
    re.compile(r"([\w.\-+]+@[\w.\-]+\.\w{2,})\s+wasn't found at\s+([\w.\-]+\.\w{2,})", re.I),
    re.compile(r"([\w.\-+]+@[\w.\-]+\.\w{2,})\s*:\s*no mailbox here by that name", re.I),
]
# 新增替代邮箱措辞
NEW_EMAIL_HINTS = (
    "本信箱已停用", "請發", "请发", "新邮箱", "新信箱", "新的邮件地址", "please use",
    "please contact", "new email", "訂艙事宜請發", "改用", "请改投", "use my new",
)
# 电话/WA 关键词
PHONE_HINTS = ("whatsapp", "call & whatsapp", "tel", "mobile", "phone", "电话", "手机", "联络", "联系方式")
PHONE_RE = re.compile(r"(?:\+\d{1,3}[\s\-]?)?(?:\d[\s\-()]{0,3}){7,15}\d")

# 内部域名：这些域名的邮箱不作为新客户联系方式（按需填写公司自有域名）
INTERNAL_DOMAINS = ("chimon.com.cn",)

# ---- 名称纠错相关 ----
# 我方自己人（回信正文回贴我方签名时会提到，绝不能当对方姓名）；可按需补充
SELF_PEOPLE = ("zeya", "rick cai", "rick", "vinson", "elaine", "bell",
               "肖依琳", "蔡康盛", "赵启迪", "张骞", "陈俊彬", "池铭", "chimon")
# 泛化称呼/部门/自动署名，不是具体联系人姓名
GENERIC_NAMES = ("team", "all", "sir", "madam", "there", "support", "sales",
                 "service", "admin", "customer", "dear", "hello", "hi", "group",
                 "customer service", "lord", "gentleman", "everyone", "friends")
# 公司/机构后缀特征：命中则判为公司署名而非人名
ORG_WORDS = ("customer service", "logistics", "group", "ltd", "pty", "inc", "co.",
             "company", "support", "team", "trusted", "global.", "seamless", "mail")
# 开发信称呼：Dear/Hi/Hello <name>
GREET_RE = re.compile(r"^\s*(?:dear|hi|hello|hey|good\s+day)\s+[,，]?\s*"
                      r"([A-Za-z][A-Za-z.\-' ]{0,40})", re.I)
# 自我声明：My name is / I am / This is / I'm <name>
SELF_RE = re.compile(r"\b(?:my\s+name\s+is|i\s+am|i'm|this\s+is)\s+"
                     r"([A-Z][a-zA-Z.\-']{1,20}(?:\s+[A-Z][a-zA-Z.\-']{1,20}){0,2})")
# 签名收尾：Best regards / Kind regards / Regards / Thanks 后的姓名行
SIGN_NAME_RE = re.compile(r"(?:best\s+regards|kind\s+regards|regards|sincerely|"
                          r"thanks|thank\s+you|cheers)[,，]?\s*[\r\n]+"
                          r"\s*([A-Z][a-zA-Z.\-']{1,20}(?:\s+[A-Z][a-zA-Z.\-']{1,20}){0,2})", re.I)
DISPLAY_RE = re.compile(r'^\s*"?(.*?)"?\s*<([^>]+)>')

# ---- 询盘交互判定相关（2026-12-18 新增）----
# 强询盘措辞：正文命中任一即判为"明确询价"，high 直接删。
# 覆盖 中/英/西/俄/日/韩，按用户业务常见问价/问运价/要报价/索资料场景。
INQUIRY_STRONG = (
    # 中文：询价 / 问价 / 要报价 / 索价目 / 问运价舱位交期
    "询价", "询盘", "请报价", "麻烦报价", "帮我报价", "给个报价", "报个价", "报一下价",
    "请问价格", "问一下价格", "什么价格", "什么价位", "价格多少", "多少钱", "报价多少",
    "价格表", "价目表", "报价单", "发一份报价", "发个报价", "提供报价", "能否报价",
    "运费多少", "运价多少", "运费是", "报价", "费用是多少", "怎么收费", "收费多少",
    "最低价", "最优价格", "最好价格", "best price", "希望报价", "期待报价",
    "room / space", "有没有舱位", "有舱位吗", "舱位", "船期", "交期", "什么时候开船",
    "什么时候起飞", "能订舱", "可以订舱", "帮我订舱", "需要订舱", "订一个柜",
    "索要资料", "发些资料", "产品介绍", "catalog", "目录",
    # 英文
    "please quote", "pls quote", "send us your quotation", "send me your quotation",
    "send us your price", "send me your price", "your best price", "best quotation",
    "what is your price", "what's your price", "what is the price", "price list",
    "price list", "pricing", "rate list", "what is your rate", "what's your rate",
    "please send price", "request for quotation", "request a quotation", "rfq",
    "inquire about", "inquiry about", "enquire about", "enquiry about",
    "we are interested in", "i am interested in", "please advise your price",
    "please provide your price", "could you quote", "can you quote", "quotation please",
    "how much does", "how much is", "what would be the cost", "what is the cost",
    "freight rate", "shipping cost", "space available", "do you have space",
    "vessel schedule", "sailing schedule", "transit time", "lead time",
    # 西语
    "por favor cotice", "por favor envíe su cotización", "cuál es su precio",
    "cuánto cuesta", "precio por favor", "lista de precios", "solicito cotización",
    "estamos interesados", "me puede cotizar", "tarifa", "flete",
    # 俄语
    "какая цена", "пришлите цену", "цена", "тариф", "расценк", "запрос цены",
    # 日语
    "見積", "お見積", "価格", "料金", "いくら", "値段",
    # 韩语
    "견적", "가격", "얼마", "요금",
)
# 弱询盘关键词：仅主题命中或正文仅见孤立单词时 → medium 需核对，不自动删
INQUIRY_WEAK_SUBJECT = ("inquiry", "enquiry", "inquire", "rfq", "quotation", "询价", "询盘", "报价")
INQUIRY_WEAK_BODY = ("price", "pricing", "rate", "quotation", "quote", "cost",
                     "价格", "报价", "运价", "运费", "费用", "прейскурант")
# 自动回复/离职休假：即使正文提到价格也不算询盘交互
INQUIRY_EXCLUDE = (
    "out of office", "automatic reply", "auto-reply", "auto reply", "autoresponder",
    "on leave", "annual leave", "on vacation", "out of town", "no longer", "has left",
    "自动回复", "休假", "离职", "不在办公室", "已离职", "另谋高就", "отпуск", "уволю",
)
# 引用原文起始标志：从这里开始的内容是我方开发信/历史邮件回贴，须剥离后再判定。
# 分两类：行首才算（避免把正文 "On Monday..." / "From China" 误截断）；行内命中即可。
QUOTE_LINESTART = (
    "on ", "from:", "sent:", "to:", "subject:",
    "发件人:", "发件人：", "日期:", "日期：", "收件人:", "主题:",
)
QUOTE_INLINE = (
    "-----original message-----", "-----原始邮件-----", " wrote:",
    "写道：", "写道:", "原始邮件", "original message",
)


def clean_name(s):
    """把显示名/签名行规整成人名，过滤公司署名与泛化称呼；不合格返回 ''。"""
    s = (s or "").strip().strip("'\" .,，:：")
    s = re.sub(r"\s+", " ", s)
    if not s:
        return ""
    low = s.lower()
    if low in GENERIC_NAMES or low in SELF_PEOPLE:
        return ""
    if any(w in low for w in ORG_WORDS):
        return ""
    toks = s.split()
    if not (1 <= len(toks) <= 4):
        return ""
    # 每个 token 应是人名样式（字母/点/连字符/撇号），排除纯数字或带括号备注
    for t in toks:
        if not re.fullmatch(r"[A-Za-z][A-Za-z.\-']*", t):
            return ""
    return s


def display_name(from_user):
    """从 'Prachi Singh <prachi.singh@x.com>' 取显示名 Prachi Singh。"""
    m = DISPLAY_RE.match(str(from_user or ""))
    if not m:
        return ""
    return m.group(1).strip()


def norm(e):
    return (e or "").strip().lower()


def is_internal(email):
    # 入参可能是纯邮箱，也可能是 'Name <email>'（from_user/to_user 常见格式），
    # 必须先取出纯邮箱再判断域名，否则 split('@')[-1] 尾部带 '>' 会漏判。
    s = str(email or "")
    m = EMAIL_RE.search(s)
    d = (m.group(0).split("@")[-1] if m else s.strip()).lower()
    return any(d == x or d.endswith("." + x) for x in INTERNAL_DOMAINS)


def find_col(header_row, *keywords):
    """按关键词找列号（1-based），返回第一个匹配。"""
    for i, v in enumerate(header_row, 1):
        s = str(v or "").strip().lower()
        if any(k.lower() in s for k in keywords):
            return i
    return None


def iter_mail_rows(ws):
    """产出 (行号, subject, content, from_user, to_user)，跳过 .eml 残片行。"""
    hdr = [c.value for c in ws[1]]
    subj_c = find_col(hdr, "subject", "主题")
    cont_c = find_col(hdr, "content", "正文", "body")
    id_c = find_col(hdr, "id", "编号")
    from_c = find_col(hdr, "from_user", "from", "发件人")
    to_c = find_col(hdr, "to_user", "to", "收件人")
    if not subj_c or not cont_c:
        return
    for r in range(2, ws.max_row + 1):
        # 残片行：id 非数字（.eml 被拆断）→ 跳过
        if id_c:
            iv = ws.cell(row=r, column=id_c).value
            if iv is not None and not str(iv).strip().isdigit():
                continue
        subj = ws.cell(row=r, column=subj_c).value
        cont = ws.cell(row=r, column=cont_c).value
        frm = ws.cell(row=r, column=from_c).value if from_c else ""
        to = ws.cell(row=r, column=to_c).value if to_c else ""
        yield r, str(subj or ""), str(cont or ""), str(frm or ""), str(to or "")


def extract_invalid(rows):
    """抽失效邮箱。"""
    hits = defaultdict(lambda: {"rows": [], "subjects": [], "evidence": "", "strong": False, "kw": False})
    for r, subj, cont, frm, to in rows:
        sl, cl = subj.lower(), cont.lower()
        subj_bounce = any(k in sl for k in BOUNCE_SUBJECT)
        body_bounce = any(k in cl for k in BOUNCE_BODY)
        if not (subj_bounce or body_bounce):
            continue
        # 只从"错误行"抽失效收件人：逐行匹配含错误措辞的行，避免把回贴原文里
        # 所有邮箱都当失效（曾踩坑：一封退信回贴整封原文→误抽35个同域名邮箱）。
        candidates = []
        for line in cont.splitlines():
            ll = line.lower()
            if not any(k in ll for k in ("couldn't be delivered", "wasn't found at",
                                         "no mailbox", "user unknown", "bounced mail sent to",
                                         "failed recipient", "was not found", "5.1.1",
                                         "said: 550", "recipient address rejected")):
                continue
            for pat in BOUNCE_PATTERNS:
                for m in pat.finditer(line):
                    candidates.append(norm(m.group(1)))
        # 主题里 Undeliverable: <email>（主题指向最可靠）
        m = re.match(r"(?:undeliverable|returned mail):\s*([\w.\-+]+@[\w.\-]+\.\w{2,})", subj, re.I)
        if m and subj_bounce:
            candidates.append(norm(m.group(1)))
        candidates = [e for e in candidates if e and EMAIL_RE.fullmatch(e)]
        if not candidates:
            continue
        strong = any(k in sl or k in cl for k in STRONG)
        for e in set(candidates):
            d = hits[e]
            d["rows"].append(r)
            d["subjects"].append(subj[:120])
            if not d["evidence"]:
                # 截取含邮箱的证据句
                idx = cl.find(e)
                d["evidence"] = cont[max(0, idx - 80): idx + 120].replace("\n", " ")[:200]
            d["strong"] = d["strong"] or strong
            d["kw"] = d["kw"] or True
    out = []
    for e, d in hits.items():
        need = not d["strong"]  # 强证据直接删；其余需核对
        out.append({
            "email": e,
            "source_rows": sorted(set(d["rows"])),
            "subjects": list(dict.fromkeys(d["subjects"]))[:10],
            "evidence": d["evidence"],
            "confidence": "high" if d["strong"] else "medium",
            "need_check": need,
        })
    return out


def extract_contacts(rows):
    """抽新增邮箱/电话/WA。"""
    out = []
    seen = set()
    # 退信措辞：命中则这一段正文里的邮箱是"失效/退回收件人"，不是新联系方式
    BOUNCE_IN_BODY = ("couldn't be delivered", "wasn't found", "delivery has failed",
                      "couldn't be forwarded", "received this transmission in error",
                      "no mailbox", "undeliver", "5.1.1", "recipient address rejected")
    for r, subj, cont, frm, to in rows:
        cl = cont.lower()
        # 新邮箱：措辞命中 + 后面跟邮箱
        if any(h in cl for h in NEW_EMAIL_HINTS):
            for e in EMAIL_RE.findall(cont):
                e = norm(e)
                if is_internal(e) or not EMAIL_RE.fullmatch(e):
                    continue
                # 该邮箱附近若处于退信措辞上下文，跳过（避免把退回收件人当新联系方式）
                idx = cl.find(e)
                ctx = cl[max(0, idx - 90): idx + 90]
                if any(k in ctx for k in BOUNCE_IN_BODY):
                    continue
                key = ("email", e)
                if key in seen:
                    continue
                seen.add(key)
                idx = cl.find(e)
                out.append({
                    "type": "email", "value": e, "domain": e.split("@")[-1],
                    "source_row": r,
                    "evidence": cont[max(0, idx - 80): idx + 120].replace("\n", " ")[:200],
                    "confidence": "high", "need_check": False,
                })
        # 电话/WA：只在"标签紧邻号码"的行抽（签名档），不在正文里全量扫号码
        # 曾踩坑：全量扫号码→1060 个垃圾号码。
        for line in cont.splitlines():
            ll = line.lower()
            if not any(h in ll for h in PHONE_HINTS):
                continue
            typ = "whatsapp" if "whatsapp" in ll else "phone"
            for num in PHONE_RE.findall(line):
                digits = re.sub(r"\D", "", num)
                if not (7 <= len(digits) <= 15):
                    continue
                key = (typ, num.strip())
                if key in seen:
                    continue
                seen.add(key)
                out.append({
                    "type": typ, "value": num.strip(), "domain": "",
                    "source_row": r,
                    "evidence": line[:200].replace("\n", " "),
                    "confidence": "medium", "need_check": False,
                })
    return out


def strip_quoted_body(cont):
    """剥离回信里回贴的引用原文，只保留对方本轮新写的内容。
    命中引用起始标志后，其后所有行不再计入询盘判定。"""
    lines = (cont or "").splitlines()
    kept = []
    for line in lines:
        ls = line.strip()
        low = ls.lower()
        # 以 > 开头的引用行直接丢弃
        if ls.startswith(">"):
            continue
        # 行首标志（On/From:/Sent:/发件人:）与行内标志（-----Original Message-----/wrote:）
        # 命中即从这一行起（含）全部截断；注意行首标志必须 startswith，不能子串匹配，
        # 否则正文 "On Monday we ship..." 会被误当成引用。
        if any(low.startswith(m) for m in QUOTE_LINESTART) or any(m in low for m in QUOTE_INLINE):
            break
        kept.append(line)
    return "\n".join(kept)


def extract_inquiry_emails(rows):
    """抽"已有询盘交互"的邮箱：只认对方发来的邮件(from 非内部域名)，
    正文明确询价/问价/要报价/问运价舱位 → high 直接删；
    仅主题含 inquiry 或正文只有孤立价格词 → medium 需核对。
    退信、自动回复、离职休假、引用原文里的我方话术一律排除。"""
    hits = defaultdict(lambda: {"rows": [], "subjects": [], "evidence": "", "strong": False, "weak": False})
    for r, subj, cont, frm, to in rows:
        sl, cl = subj.lower(), cont.lower()
        # 对方发来的邮件才算：from 必须能取到非内部域名邮箱
        frm_e = None
        for e in EMAIL_RE.findall(frm):
            if not is_internal(e):
                frm_e = norm(e)
                break
        if not frm_e:
            continue  # 我方外发或无 from，跳过（不看 to，避免把开发信收件人当询盘）
        # 排除退信与自动回复/离职休假
        if any(k in sl for k in BOUNCE_SUBJECT) or any(k in cl for k in BOUNCE_BODY):
            continue
        if any(k in cl for k in INQUIRY_EXCLUDE) or any(k in sl for k in INQUIRY_EXCLUDE):
            continue
        # 剥离引用原文后再判定
        body = strip_quoted_body(cont)
        bl = body.lower()
        strong = any(k in bl for k in INQUIRY_STRONG)
        # 弱信号：正文孤立价格词，或主题含 inquiry/询价
        weak_body = any(k in bl for k in INQUIRY_WEAK_BODY)
        weak_subj = any(k in sl for k in INQUIRY_WEAK_SUBJECT)
        if not (strong or weak_body or weak_subj):
            continue
        # 明确询价句high；只有弱信号medium
        is_strong = strong
        d = hits[frm_e]
        d["rows"].append(r)
        d["subjects"].append(subj[:120])
        d["strong"] = d["strong"] or is_strong
        d["weak"] = d["weak"] or (weak_body or weak_subj)
        if not d["evidence"]:
            # 取命中短语附近的正文片段作为证据
            sample = ""
            for k in INQUIRY_STRONG:
                idx = bl.find(k)
                if idx >= 0:
                    sample = body[max(0, idx - 60): idx + len(k) + 100]
                    break
            if not sample:
                sample = (subj if weak_subj and not weak_body else body)[:160]
            d["evidence"] = sample.replace("\n", " ")[:200]
    out = []
    for e, d in hits.items():
        # 若同一邮箱既有强证据又有弱证据，按强证据（直接删）处理
        strong = d["strong"]
        out.append({
            "email": e,
            "source_rows": sorted(set(d["rows"])),
            "subjects": list(dict.fromkeys(d["subjects"]))[:10],
            "evidence": d["evidence"],
            "confidence": "high" if strong else "medium",
            "need_check": not strong,  # 明确询价=直接删；弱信号=需核对
            "source": "对方回信正文（明确询价）" if strong else "主题/弱关键词",
        })
    out.sort(key=lambda x: (x["need_check"], x["email"]))
    return out


def extract_name_corrections(rows):
    """抽名称纠错：同一邮箱，开发信称呼 A，对方回信自称 B，A≠B 时产出纠正记录。
    自称来源（按可靠度）：①回信 from 显示名 ②正文 My name is / I am ③签名收尾行。
    只采信【对方自己】的名字；正文里回贴的我方签名（SELF_PEOPLE）一律排除。
    """
    # key=邮箱 -> {"greet": set, "self": [(name,src,evidence,row,conf)]}
    data = defaultdict(lambda: {"greet": [], "self": []})

    for r, subj, cont, frm, to in rows:
        # 我方外发：从 to_user 找客户邮箱，从正文开头抽 Dear <name>
        if is_internal(frm):
            m = GREET_RE.search(cont[:300])
            if not m:
                continue
            old = clean_name(m.group(1))
            if not old:
                continue
            for e in EMAIL_RE.findall(to):
                if is_internal(e):
                    continue
                data[norm(e)]["greet"].append((old, r, m.group(0).strip()[:60]))
        # 对方回信：from_user 是对方邮箱，抽自称
        elif not is_internal(frm):
            frm_e = None
            for e in EMAIL_RE.findall(frm):
                if not is_internal(e):
                    frm_e = norm(e)
                    break
            if not frm_e:
                continue
            cands = []
            dn = clean_name(display_name(frm))
            if dn:
                cands.append((dn, "from显示名", "高", f"{frm[:80]}"))
            for m in SELF_RE.finditer(cont[:1200]):
                nm = clean_name(m.group(1))
                if nm:
                    cands.append((nm, "自称句", "高", m.group(0)[:80]))
            for m in SIGN_NAME_RE.finditer(cont):
                nm = clean_name(m.group(1))
                if nm:
                    cands.append((nm, "签名", "中", m.group(0)[:80].replace("\n", " ")))
            for nm, src, conf, ev in cands:
                data[frm_e]["self"].append((nm, src, conf, ev, r))

    out = []
    for email, d in data.items():
        if not d["greet"] or not d["self"]:
            continue
        # 旧称呼：取出现次数最多的
        greet = Counter(g[0] for g in d["greet"]).most_common(1)[0][0]
        # 新名字：优先"高"置信来源，再按出现次数
        high = [s for s in d["self"] if s[2] == "高"]
        pool = high or d["self"]
        new, src, conf, ev, srow = Counter((s[0], s[1], s[2], s[3], s[4]) for s in pool).most_common(1)[0][0]
        if norm(greet) == norm(new):
            continue  # 称呼=自称，无需纠正
        # 称呼 vs 自称语义接近（如 Peter vs Peter Chen）判低置信、需核对
        need = conf != "高"
        if greet.lower() in new.lower() or new.lower() in greet.lower():
            need = True
        out.append({
            "email": email,
            "old_name": greet,
            "new_name": new,
            "name_source": src,
            "confidence": "high" if conf == "高" and not need else ("medium" if not need else "low"),
            "need_check": need,
            "evidence": f"开发信称呼[{greet}]；回信{src}[{new}]｜{ev[:120]}",
            "greet_rows": sorted({g[1] for g in d["greet"]})[:10],
            "self_row": srow,
        })
    # 高置信优先排序
    out.sort(key=lambda x: (x["need_check"], x["email"]))
    return out


def iter_mail_rows_csv(path):
    """从 CSV 邮件库导出读取，产出与 iter_mail_rows 相同的五元组。
    支持 id/subject/content 表头，自动尝试常见编码。"""
    import csv as _csv
    enc = None
    for e in ("utf-8-sig", "utf-8", "gb18030", "latin-1"):
        try:
            with open(path, encoding=e) as f:
                f.read(4096)
            enc = e
            break
        except UnicodeDecodeError:
            continue
    if enc is None:
        enc = "utf-8"
    def pick(hdr, *keywords):
        """按关键词返回实际列名（字符串），DictReader 用列名取值。"""
        for h in hdr:
            s = str(h or "").strip().lower()
            if any(k.lower() in s for k in keywords):
                return h
        return None

    with open(path, encoding=enc, newline="") as f:
        reader = _csv.DictReader(f)
        hdr = reader.fieldnames or []
        subj_c = pick(hdr, "subject", "主题")
        cont_c = pick(hdr, "content", "正文", "body")
        id_c = pick(hdr, "id", "编号")
        from_c = pick(hdr, "from_user", "from", "发件人")
        to_c = pick(hdr, "to_user", "to", "收件人")
        if not subj_c or not cont_c:
            return
        for i, row in enumerate(reader, start=2):
            # 残片行：id 非数字则跳过
            if id_c and row.get(id_c) and not str(row[id_c]).strip().isdigit():
                continue
            yield (i, str(row.get(subj_c, "") or ""), str(row.get(cont_c, "") or ""),
                   str(row.get(from_c, "") or "") if from_c else "",
                   str(row.get(to_c, "") or "") if to_c else "")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    src = sys.argv[1]
    outdir = sys.argv[2] if len(sys.argv) > 2 else os.path.join(
        os.path.dirname(src), ".extract_" + os.path.splitext(os.path.basename(src))[0])
    os.makedirs(outdir, exist_ok=True)

    rows = []
    if src.lower().endswith(".csv"):
        rows = list(iter_mail_rows_csv(src))
    else:
        wb = openpyxl.load_workbook(src, read_only=True, data_only=True)
        for ws in wb.worksheets:
            rows.extend(iter_mail_rows(ws))
        wb.close()

    inv = extract_invalid(rows)
    con = extract_contacts(rows)
    names = extract_name_corrections(rows)
    inq = extract_inquiry_emails(rows)

    json.dump(inv, open(os.path.join(outdir, "invalid_emails.json"), "w", encoding="utf-8"),
              ensure_ascii=False, indent=2)
    json.dump(con, open(os.path.join(outdir, "new_contacts.json"), "w", encoding="utf-8"),
              ensure_ascii=False, indent=2)
    json.dump(names, open(os.path.join(outdir, "name_corrections.json"), "w", encoding="utf-8"),
              ensure_ascii=False, indent=2)
    json.dump(inq, open(os.path.join(outdir, "inquiry_emails.json"), "w", encoding="utf-8"),
              ensure_ascii=False, indent=2)

    strong_n = sum(1 for x in inv if not x["need_check"])
    name_auto = sum(1 for x in names if not x["need_check"])
    inq_auto = sum(1 for x in inq if not x["need_check"])
    idx = [
        "# 抽取说明", "",
        f"- 基准文件：{src}",
        f"- 解析邮件行数：{len(rows)}",
        f"- 失效邮箱：{len(inv)} 条（强证据可直接删 {strong_n}，需核对 {len(inv)-strong_n}）",
        f"- 新增联系方式：{len(con)} 条（按类型：{dict(Counter(x['type'] for x in con))}）",
        f"- 名称纠错：{len(names)} 条（可直接改 {name_auto}，需核对 {len(names)-name_auto}）",
        f"- 询盘交互邮箱：{len(inq)} 条（明确询价可直接删 {inq_auto}，需核对 {len(inq)-inq_auto}）",
        "", "## 判定规则", "",
        "- 失效：主题/正文命中退信措辞，且能定位到明确的失效收件人；强证据（Undeliverable / couldn't be delivered / wasn't found at / no mailbox / 5.1.1）直接判 high，其余需核对。",
        "- 新增：正文含替代邮箱措辞或签名档电话/WA 关键词；排除内部域名邮箱。",
        "- 名称纠错：同一邮箱我方开发信称呼 A、对方回信自称 B，A≠B 则纠正；自称取回信 from 显示名/自称句/签名，我方签名回贴（SELF_PEOPLE）不算。",
        "- 询盘交互：只认对方发来的邮件（from 非内部域名），剥离引用原文后正文明确询价/问价/要报价/问运价舱位→high 直接删；仅主题含 inquiry 或正文孤立价格词→medium 需核对；退信/自动回复/离职休假排除。",
        "- 残片行（id 非数字的 .eml 拆断行）已跳过。",
    ]
    with open(os.path.join(outdir, "extract_index.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(idx))

    print("抽取完成:", outdir)
    print("  失效邮箱:", len(inv), "（强证据", strong_n, "需核对", len(inv) - strong_n, "）")
    print("  新增联系方式:", len(con), dict(Counter(x["type"] for x in con)))
    print("  名称纠错:", len(names), "（可直接改", name_auto, "需核对", len(names) - name_auto, "）")
    print("  询盘交互邮箱:", len(inq), "（明确询价", inq_auto, "需核对", len(inq) - inq_auto, "）")
    print("  询盘样例:", [(x["email"], x["confidence"]) for x in inq[:8]])
    print("  名称纠错样例:", [(x["email"], x["old_name"], "->", x["new_name"]) for x in names[:8]])
    print("  强证据样例:", [x["email"] for x in inv if not x["need_check"]][:5])


if __name__ == "__main__":
    main()
