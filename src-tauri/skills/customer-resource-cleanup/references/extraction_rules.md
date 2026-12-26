# 抽取判定规则（失效邮箱 / 新增联系方式 / 名称纠错 / 询盘交互邮箱）

## A. 失效邮箱

### 判定来源
从邮件库的 `subject` 和 `content` 列抽取。基准文件常是邮件库导出而非对照表，没有现成的"失效状态"列。

### 退信特征（主题或正文命中任一）
`Undeliverable / Undelivered / Returned mail / Returned: / delivery failed / Delivery Status Notification / FAILURE NOTICE / Mail Delivery Subsystem / 退信 / 邮件退回 / 无法送达`

正文错误码/措辞：`550 / 5.1.1 / no mailbox here by that name / user unknown / recipient address rejected / mailbox unavailable / couldn't be delivered / wasn't found at`

### 关键：只抽真正失效的那一个收件人
退信正文常把原邮件全文一起回贴，里面有很多邮箱。**只能抽被明确判定失效的那一个/几个**，不能把正文里所有邮箱都当失效。做法：逐行匹配含错误措辞的行，只从这些行抽邮箱。明确的模式：
- `Bounced mail sent to <邮箱> ... no mailbox here by that name (#5.1.1)`
- `Your message to <邮箱> couldn't be delivered. <user> wasn't found at <domain>`
- `<邮箱>: host ... said: 550 ...`
- `Failed recipient: <邮箱>`
- 主题 `Undeliverable: <邮箱>`

### 置信度与是否自动删
- **high / 直接删**：主题含 Undeliverable，或正文含 `couldn't be delivered` / `wasn't found at` / `no mailbox` / `user unknown` / `5.1.1`。这些是 O365 标准退信"用户不存在"，证据充分。
- **medium / 需核对**：主题是退信但正文指向不够明确。
- **low / 需核对**：只有关键词命中，无明确指向。

> 2026-12-15 教训：曾有 42 条标准退信（Undeliverable + couldn't be delivered）被保守判为 medium+需核对，导致没删、用户发现后才补删。现已固化为强证据直接 high。

### 理由归类（写进清理记录）
- `no mailbox here / 5.1.1 / user unknown` → 地址不存在/用户不存在
- `has left / no longer in use / 离职` → 员工离职/邮箱停用
- `mailbox is full` → 邮箱已满（临时性，可重试）
- `5.7.1 / message-id / 缺message-id` → 技术退信（非地址失效，我方可修正重发）
- `spam / virus / blocked` → 策略拦截（非地址失效）
- 低置信 → 疑似失效（证据不足，需核对）

## B. 新增联系方式

### 新邮箱
措辞：`本信箱已停用 / 请发 / 請發 / 新邮箱 / 新信箱 / 新的邮件地址 / please use / please contact / new email / 訂艙事宜請發 / 改用 / 请改投 / use my new`，后跟邮箱。

### 电话 / WhatsApp
只在**标签紧邻号码的行**（签名档）抽：`WhatsApp / Call & WhatsApp / Tel / Mobile / Phone / 电话 / 手机 / 联络 / 联系方式`，号码形如 `+91 99718 15137`。
> 曾踩坑：在整个正文里全量扫号码 → 抽出 1060 个垃圾号码。必须限定在含电话标签的行。

### 排除项
- 公司内部域名邮箱（如 chimon.com.cn）不作为新客户联系方式。在 `INTERNAL_DOMAINS` 配置。
- 邮箱需通过 EMAIL_RE.fullmatch 校验（避免脏数据）。

## C. 名称纠错（称呼 A ↔ 回信自称 B）

### 场景
我方开发信称呼对方 A（`Dear A` / `Hi A`），但对方回信里自称 B。客户表 name 列记的是 A（错误信息），应按回信改成 B。
> 实例（`261216.csv`）：发给 `prachi.singh@airsurgegroup.com` 的开发信写 `Dear CC`，对方回信 from 显示名是 `Prachi Singh` → 应把称呼 `CC` 改为 `Prachi Singh`。

### 配对与判定（脚本 `extract_name_corrections`）
- **同一邮箱关联**：我方外发信（`from_user` 是内部域名）的 `to_user` 客户邮箱 ↔ 该邮箱发来的回信（`from_user`）。
- **旧称呼 A 来源**：外发信正文开头的 `Dear/Hi/Hello <name>`。
- **新名字 B 来源**（按可靠度）：①回信 `from_user` 的显示名（`"Prachi Singh" <prachi.singh@...>`）；②正文 `My name is / I am / This is <name>`；③签名收尾 `Best regards` 后一行。取高置信来源里出现最多的。
- **产出条件**：A 与 B 都有效、且 `A ≠ B`（忽略大小写）；A=B 不产出。

### 必须排除（否则会改错）
- **回贴的我方签名不算对方姓名**：回信正文常引用我方邮件，出现 `Zeya / Rick Cai / Vinson / Elaine / Bell` 等我方人员名——`SELF_PEOPLE` 名单命中即排除。
- **泛化称呼/部门/公司署名不算人名**：`team / all / support / customer service / logistics / group / Ltd / Pty / Seamless. Global. Trusted.` 等由 `GENERIC_NAMES` + `ORG_WORDS` 过滤。
- **展示名带机构后缀**（`Jackson Doyle | Cub Campers`、`Glen Eira City Council`）过滤。
- 名字规整为 1–4 个英文姓名 token；含数字/括号备注/邮箱的丢弃。

### 置信度
- **high / 直接改**：B 来自 from 显示名或自称句，且与 A 不像同一人。
- **medium/low / 需核对**：B 仅来自签名行，或 A、B 互为子串（`Peter` vs `Peter Chen`，疑似同一人只是写法不同）——不自动改，进需核对清单。

### 回写规则（`clean_customer_emails.py`）
按邮箱在全库定位行，修正 name 列。**仅当当前称呼为空 / Partner / 与旧称呼 A 相符时才改**；当前已是别的真名则跳过，避免覆盖本来正确的名字。改动写入「改动明细」`操作=修正称呼`，清理记录与需核对清单同步登记。

## 置信度字段约定
JSON 里每条含：`confidence`（high/medium/low）、`need_check`（bool）、`evidence`（原文证据片段，≤200字）。脚本 `merge_lists` 再据此决定自动删/加还是仅登记。名称纠错记录额外含 `old_name/new_name/name_source/email`。

## 基准格式：xlsx 或 csv 均可（2026-12-17）
`extract_from_mails.py` 同时支持 xlsx 和 csv 邮件库导出，只要含 subject + content 列即可。名称纠错还依赖 `from_user` / `to_user` 列（缺则抽不到纠错，但失效/新增不受影响）。CSV 自动探测 utf-8-sig/utf-8/gb18030 编码。**无 content 列时无法抽正文信息**，动手前先确认。

## 新增联系方式的"归属过滤"（2026-12-17）
从开发信往来正文抽到的新联系方式，很多是内部签名档（我方同事电话/邮箱）。判定能否补入客户表的规则：
- email：仅当该邮箱域名已在客户表里存在（=老客户换地址），才补到同公司行；
- 电话/WA：号码国家码与目录主线（如澳洲 +61）不符、或归属难判的，一律进需核对，不自动补；
- 退信正文里的邮箱（"Delivery has failed to: xxx"）绝不是新联系方式，必须排除。

## D. 询盘交互邮箱（2026-12-18 新增，口径=明确询价才算）

### 场景与目标
客户已经回信明确问价/要报价/问运价舱位，说明线索已被激活、正在沟通，不该继续留在"待开发客户表"里。这类邮箱要**从客户表删除**（与失效邮箱同路处理），产出 `inquiry_emails.json`。

### 判定来源（必须同时满足）
1. **只认对方发来的邮件**：`from_user` 里取到的邮箱必须是非内部域名（`is_internal` 为假）。我方外发信（from 是内部域名）一律跳过——**绝不能把开发信收件人当询盘**，否则整批客户会被误删。
2. **剥离引用原文**：回信常回贴我方开发信全文（含 `please find our best price` 之类报价话术）。先用 `strip_quoted_body` 截断 `>` 行、`-----Original Message-----`、`On ... wrote:`、`发件人:` 等标志之后的全部内容，**只判定对方本轮新写的内容**。
3. **正文实质询盘措辞**（命中即 high 直接删）：`INQUIRY_STRONG` 覆盖中/英/西/俄/日/韩——询价/请报价/报个价/什么价格/多少钱/报价单/价目表/运费多少/有没有舱位/船期/交期/订舱；`please quote`/`send us your quotation`/`your best price`/`price list`/`rfq`/`inquiry about`/`freight rate`/`space available` 等。

### 排除项（即使提到价格也不算）
- **退信**：主题/正文命中 `BOUNCE_SUBJECT` / `BOUNCE_BODY`。
- **自动回复 / 离职休假**：`INQUIRY_EXCLUDE`（out of office / automatic reply / on leave / 自动回复 / 休假 / 离职 …）。
- **弱信号**：仅主题含 inquiry/询价，或正文只有孤立 `price/rate/quote` 单词（`INQUIRY_WEAK_*`）→ `medium` + `need_check=True`，**只登记需核对、不自动删**。同一邮箱若另有强证据，按强证据 high 直接删。

### 置信度与写回
- `high / 直接删`（need_check=False）：对方回信正文剥离引用后命中 `INQUIRY_STRONG`。
- `medium / 需核对`（need_check=True）：仅弱信号。
- 邮箱只取该回信的**发件人**（from_user），不在正文全量扫邮箱（避免把回贴里的第三方邮箱当询盘）。
- `merge_lists()` 把 high 并入 `inv_map` 删除集合：reason 写"已有询盘交互（对方明确询价/问价/要报价，停止开发）"，来源"询盘交互抽取"；若该邮箱已在失效/旧表中则不覆盖原记录，但 high 会升级为直接删。补扫、校验同路覆盖。
