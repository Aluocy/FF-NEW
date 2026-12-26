---
name: dev-letter-short
description: 短开发信批量生成（用户自定义称呼：短开发信 / xx短 / xx(短)直客 / xx(短)同行）。当用户要为某个海外市场批量生成「一段式、几十到一百词」的极简开发信 Word，建立「xx(短)直客 / xx(短)同行」目录与同名标题表，或要求「按新生成的短开发信 skill 再出一套」「短系列」「和长版一一对应」时使用。适用于「迪拜短」「韩国短」「推 WE-ICN 的短开发信」「直客版和同行版各一套」等场景。
agent_created: true
---

# 短开发信批量生成（xx短）

## 用途

在 `dev-letter-batch` 的目录/命名/校验框架上，生成**极简短开发信**：一封信 = 开头合并域 `Dear {{name}},` + **一个** 30–100 词正文段。正文只有四样东西——主推产品（航线，只用 IATA 三字码）、公司网站 `www.chimon.com.cn`、公司 JC ID `158928`、以及**收尾的报价 CTA + 个人介绍**（2026-12-21 用户修正）。像 WhatsApp 破冰语录一样短，但用 Word 邮件合并格式交付。

**典型交付形态**：同一市场四个版本并列，文件名与标题一一对应——
`<国家>(短)直客`、`<国家>(短)同行`（本 skill）与 `<国家>(长)直客`、`<国家>(长)同行`（`dev-letter-batch`）。

## 开工前必读（每次都读）

1. `C:/Users/2/.workbuddy/skills/dev-letter-batch/references/self_operated_products.md` —— **唯一航线事实来源**。名录没有的航线/口岸/机型/班期/包板协议不得写；用户给的参考与名录冲突时先指出、给替代写法、等确认。
2. `C:/Users/2/.workbuddy/skills/dev-letter-batch/references/price_list_chm_szx.md` —— 价格表口径；与名录冲突以价格表为准。**当次用户明确给出的口径优先于两者**，只在本批生效，不改内置资料。
3. `references/short_letter_rules.md` —— 本 skill 的硬规则（长度、三要素、禁用词、身份、反同质化）。写任何正文前必读。
4. `references/facts_current.md` —— 已确认的迪拜 / 韩国产品事实与本次口径差异记录。

## 输入解析

| 用户输入 | 落到哪里 |
| --- | --- |
| 输出根目录（必给，不硬编码） | `--base-dir`，例 `C:/Users/2/Desktop/zeya/邮件` |
| 市场 + 直客/同行 | 文件夹名 `<国家>(短)直客` / `<国家>(短)同行` |
| 主推产品（航线） | 每封信正文的航线句；只用三字码 |
| 篇数 | `letters[]` 数量，默认 10；四个版本用同一套标题与文件名 |
| 长版是否同批出 | 长版走 `dev-letter-batch`，本 skill 不代写长版 |
| 阿拉伯市场（埃及/利比亚/约旦巴勒斯坦/卡塔尔/沙特阿拉伯） | 正文段以 `Salmoalikom` 开头 + 交付附发送建议（21:00、避开周五），见 `short_letter_rules.md` 第九节 |

## 输出规格（硬规则）

**目录结构与内部命名必须与 `xx自动化` 一模一样（2026-12-21 用户三次纠正，红线）**：外层文件夹名**必须带尾部「自动化」三个字**，和 `迪拜自动化` 完全同款；内部 core = 文件夹名去掉尾部「自动化」（保留 `(短)/(长)/(同行)/(直客)` 变体后缀），子目录 / docx 前缀 / 标题表都用这个完整 core，**不得只留国家名**，也不得把 docx 平铺在文件夹外层。

标准结构（变体文件夹）：

```
<base-dir>/巴西(短)直客自动化/                   ← 外层文件夹 = core + 自动化（和 xx自动化 同款）
├── 开发-巴西(短)直客/                           ← 子目录 = 开发- + core（core 去掉「自动化」）
│   ├── 巴西(短)直客开发1-FF_ <标题>.docx         ← docx 前缀 = core + 开发
│   └── ... （共 10 封）
└── 巴西(短)直客开发标题.xlsx                     ← 标题表 = core + 开发标题.xlsx（外层，与子目录同级）
```

- 推导规则：**外层文件夹名 = core + "自动化"**（如 `巴西(短)直客自动化`、`韩国(长)同行自动化`）；设 `core = 文件夹名去掉尾部「自动化」`（如 `巴西(短)直客`、`韩国(长)同行`），则 `prefix = core + "开发"`、`doc_folder = "开发-" + core`、`xlsx_name = prefix + "标题.xlsx"`、`sheet_title = prefix + "标题"`。标准 `xx自动化` 文件夹同理：`迪拜自动化`→core `迪拜`→`开发-迪拜`。
- 配置字段：`out_dir` = **带「自动化」的完整文件夹名**；`prefix` / `doc_folder` / `xlsx_name` / `sheet_title` 按上式由 `out_dir` 去掉「自动化」后推导，**禁止**外层漏「自动化」、**禁止**内部只写国家名（如 `开发-巴西`、`巴西开发标题.xlsx`）、**禁止** doc_folder 留空。
- 文件名：`<prefix><N>-FF_ <标题>.docx`，如 `巴西(短)直客开发1-FF_ xxx.docx`。
- 标题表 A 列 `<prefix><N>`，B 列 `FF: <标题>`；文件名 `FF_ ` 后文案 = 标题表 B 列冒号后文案，一一对应。
- 标题必须实质、吸引人：写具体航线/口岸/班期/价格/重量档；禁止 `A Brief Introduction`、`Field notes on X`、`An open question`、`at a glance` 之类空话。同批次内不重复；Windows 文件名禁 `:` `/`，用 ` - ` 或 `–` 代替。
- docx 复用 `assets/style_base.docx`（Arial 11pt / A4），只替换 `word/document.xml`；自动打 WORKBUDDY 生成标识。
- 校验：`generate_short.py` / `verify_short.py` 的 `check_structure()` 会核对 `doc_folder == 开发-<out_dir>`、`prefix == <out_dir>开发`、`xlsx/sheet == <out_dir>开发标题`，不符报 `BAD_STRUCTURE`，直接 FAIL。

## 铁律

- **一段式（含报价援助时例外，见下条）**：第一个非空段落必须是字面量 `Dear {{name}},`（ASCII 双花括号、小写 name、英文逗号，邮件合并域，不是正文内容）；其后**恰好一个**非空正文段，30–100 词（按空白分词，不含合并域）。多段、项目符号、小标题一律不要。
- **产品推荐与报价援助必须分段（2026-12-22 用户红线，长/短全部适用）**：正文里同时出现「推荐我们自己的产品」与「急需对方提供报价援助」时，**产品推荐独占一个正文段，报价援助另起一个正文段**，不得挤在同一段里。短版此时为 2 个正文段（第 2 段 = 完整产品线，第 3 段 = 报价援助 + CTA + `Here's Zeya...` 结尾句），`validation.short.max_paragraphs` 设 `3`，30–100 词按两个正文段合计计数；脚本以 `ASSISTANCE_NOT_SEPARATED` 硬拦。无报价援助时仍保持严格一段式。
- **阿拉伯市场问候与发送时机（红线，2026-12-21）**：目标市场为埃及 / 利比亚 / 约旦巴勒斯坦 / 卡塔尔 / 沙特阿拉伯时，**正文段以 `Salmoalikom` 开头**（愿平安降临于你），其后接航线等四要素；因短开发信只允许一个正文段，问候词**并入正文段首句，不另起段落、不顶掉 `Dear {{name}},` 合并域**，仍计入 30–100 词。这几个市场客户上班 15:00–23:30（客户当地时间），**建议 21:00 发送、周五不发送**，作为交付时的触达建议写明，不写进正文。详见 `references/short_letter_rules.md` 第九节。
- **正文只含四要素**：① 主推产品/航线 ② `JC ID: 158928` ③ 报价 CTA ④ `Here's Zeya from CHIMON (www.chimon.com.cn)`（网站在这一句里出现一次）。
- **收尾逻辑（2026-12-21 用户修正，红线）**：**禁止**「For the routing details, see www.chimon.com.cn」「Learn more at www...」「Website: www...」「Details at www...」这类把客户打发去网站的写法（`validation.banned` 已拦）。正确逻辑：请对方分享货物信息 → 我给出报价作参考 → 接一句个人介绍，例如 `For the routing details, please share some cargo with me and I'll give you a quotation for reference. Here's Zeya from CHIMON (www.chimon.com.cn).` 10 篇的 CTA 措辞要换，但结尾介绍句保持上述字面量。
- **不写**：2011、CHIMON 全称、SINOPEC/TEBA/CRRC、24/7、电话号码、邮箱、寒暄句、`Best regards`/日期/分隔线等额外署名块。`Here's Zeya from CHIMON (...)` 是正文最后一句，不是署名块，允许且必需（`HERE'S_ZEYA_MISSING` / `OLD_WEBSITE_CTA` 由脚本拦）。
- **直客 / 同行**：同一产品事实，换承载方式。直客版面向货主（"your cargo / your shipment"）；同行版面向货代同行（"your clients' cargo / for your rate card"）。不得把同一段正文只换称呼复用；每篇正文独立成句。
- **不虚构**：只写名录/价格表/用户当次确认的事实；不编航班号、班期、机型、协议；单点不放大成区域（CKG/XIY/YIN 是三个具体口岸，不写成 "all of China"）；不写 FS 的中国直飞。
- **三字码**：航线与口岸只用 IATA 三字码；`Beijing, Tianjin, Shanghai and Shenzhen` 公司背景句在本 skill 不用（正文不含公司背景）。
- **反同质化**：10 篇 10 主题 10 结构；篇间相似度 ≤0.72、共享段落占比 ≤0.35、独有段落 ≥1（合并域外的正文段）。标题不重复。硬指标由 `validation.diversity` 管，未配置直接报 `DIVERSITY_NOT_CONFIGURED`。
- **产品完整呈现（2026-12-21 用户明确纠正，长短/同行/直客全部适用）**：当次主推产品是「多始发 × 多目的」线路矩阵（如哈萨克斯坦 FS 从 URC/YIN/CKG/XIY 到 ALA/NQZ/SCO）时，**每封信的正文段都必须完整列出全部始发与全部目的**，不得每封只抽一个始发/目的组合；差异化只能靠开场句式、价值点、CTA、主题角度实现，不来自拆分产品线。若产品本身是单点，完整呈现该单点即可。写配置时把全部始发与目的都列进 `validation.required` 正则。
- **当次口径优先**：用户本轮明确给出的主推产品/价格/措辞与内置资料不一致时，先说明差异，再以当次要求写；只本次生效，不改内置资料、不推广到其它批次。

## 执行流程

1. 读名录、价格表口径、`short_letter_rules.md`、`facts_current.md`；核对主推航线是否在名录/当次确认范围内。**判断主推产品是单点还是多始发 × 多目的矩阵；矩阵时每封信正文都要完整列出全部始发与全部目的，不得各抽一个组合（见铁律「产品完整呈现」）。**
2. 写 UTF-8 JSON 配置到临时目录（不要写进客户/邮件目录）：以 `assets/config_example.json` 为骨架，`letters[]` 每篇 `{title, paragraphs: ["Dear {{name}},", "<30-100词正文>"]}`；**含报价援助时** `paragraphs` 用 `["Dear {{name}},", "<产品推荐段>", "<报价援助 + CTA + Here's Zeya 段>"]` 并把 `validation.short.max_paragraphs` 设 `3`。`validation.required` 列航线/网站/JC ID 的正则，`validation.diversity` 照例配置。
3. 先 dry-run：`python scripts/generate_short.py --config <cfg> --base-dir "<用户目录>" --dry-run`。长度、三要素、禁用词、署名、差异化全部在此拦截；**改正文，不要删规则、不要删事实**。
4. 正式生成：去掉 `--dry-run`。脚本复用 toolkit 写 docx 与标题表。
5. 回读校验：`python scripts/verify_short.py --config <cfg> --base-dir "<用户目录>"`，要求 `RESULT: PASS`（读回磁盘 docx 与标题表再做单批跨篇检查；脚本抛 Traceback 或无法解析一律按 FAIL）。
6. 交付：`present_files` 打开标题表与 2–3 篇代表信，汇报路径、篇数、三要素、航线口径、相似度/独有段落与三步校验结果。

## 复现 / 换目录

- `assets/preset_dubai_short.json`、`assets/preset_korea_short.json` 可直接用 `--base-dir` 换根目录重出；改直客/同行/长短时**换 `out_dir` 与正文口吻**，`out_dir` 必须带尾部「自动化」；再按 `out_dir` 去掉「自动化」后的 core 推导其余字段（如 `out_dir=巴西(短)直客自动化` → core `巴西(短)直客` → `prefix=巴西(短)直客开发`、`doc_folder=开发-巴西(短)直客`、`xlsx_name=巴西(短)直客开发标题.xlsx`），标题保持一致以便一一对应。
- 已有批次反向导入：`dev-letter-batch/scripts/import_existing_batch.py`，再补 `validation.required` 与 `validation.short`；导入后按标准结构核对 `doc_folder` 与 `prefix`，不符先改配置再生成。

## 资源

| 路径 | 内容 |
| --- | --- |
| `references/short_letter_rules.md` | 一段式长度、三要素、禁用词、署名红线、反同质化、直客/同行口径 |
| `references/facts_current.md` | 迪拜 / 韩国已确认航线事实、价格口径差异与用户当次确认记录 |
| `scripts/generate_short.py` | 配置驱动生成 CLI（`--base-dir` / `--out-dir` / `--dry-run`） |
| `scripts/verify_short.py` | 回读校验 CLI |
| `scripts/letter_toolkit.py` | 从 `dev-letter-batch` 复制的通用库（docx 构建 / 标题表 / 差异化） |
| `assets/style_base.docx` | 样式基准（Arial 11pt / A4） |
| `assets/config_example.json` | 2 篇示例配置，可直接 dry-run |
| `assets/preset_dubai_short.json` / `preset_korea_short.json` | 两套已验收口径的完整配置 |
