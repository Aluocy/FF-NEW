---
name: dev-letter-batch
description: 市场开发信批量生成（用户自定义称呼：开发信批量生成 / xx自动化）。当用户要按「开发邮件模版.docx」为某个海外市场批量生成开发信 Word、建立「某国自动化 / 开发-某国」目录与「某国开发标题.xlsx」标题表，或要求把已有开发信换目录重出、改口径、增删篇数、主推某航司时使用。适用于「生成越南/哈萨克斯坦开发信」「按模板做一批开发邮件」「FF_ 文件名与标题表对应」「归纳后文件夹由我指定」等场景。
agent_created: true
---

# 市场开发信批量生成（xx自动化）

## 用途

从 `开发邮件模版.docx` 的 10 篇母版出发，为指定海外市场批量生成**英文为主、本地语少量点缀**的开发信，并配套生成标题 Excel。**只有用户明确要求「全篇某小语种」时才做全本地语**（已交付的全西语/全韩语/全日语/全繁中批次按当时要求保留，不回退）。产出结构与已交付的 `越南自动化`、`哈萨克斯坦自动化` 一致。

**用户只需给出「输出根目录 + 目标市场 + 航线口径」**，其余按默认推断。输出根目录完全由用户选择，绝不硬编码工作区路径。

## 开工前必读

1. `references/self_operated_products.md` —— **我司自营产品名录，唯一航线事实来源**。每次生成前必须读；名录里没有的航线、口岸、机型、班期、包板协议一律不得写进客户材料。用户给的英文参考与名录冲突时，先指出冲突、给出替代写法、等确认再写。
2. `references/price_list_chm_szx.md` + `references/CHM-SZX 产品价格推广表.xlsx` —— **价格表原件与结构化解读**（2026-12-07 用户要求内置到技能）。与名录冲突处**以价格表为准**；价格数值默认不写进开发信，可写口岸三字码、始发地、路线、重量档位、时效窗口、交货安排、货物限制与单证要求。**但用户对当次任务给出的特定口径/价格优先于技能内置价格表（2026-12-07 用户明确）**：先说明表内旧值与差异，再按当次要求写；只在本次生效，不改写内置价格表，也不自动套用到其它批次。`单询` / `停飞中` / `irregular updates` 的点不得写成稳定班期或承诺舱位；除名录已照录的 D47 / D2357 / D1246 外一律不写航班号。
3. `references/country_presets.md` —— 越南 / 哈萨克斯坦两套已验收口径、母版 10 篇实质信息、新市场默认参数。
4. `references/workflow.md` —— 完整作业流程、配置字段、校验清单、故障处理。
5. `references/anti_redundancy.md` —— **去重与精简规则**（2026-12-01 用户验收反馈）：一封开发信里每个事实只说一次、FS 段 2 句上限、公司名统一、禁止编造协议。写任何正文前必须对照。
6. `references/anti_homogenization.md` —— **跨篇差异化规则**（2026-12-04 用户全量复核反馈，最高优先级）：100 篇曾被指出「都一样」；实质信息只增不减，但必须换承载方式，10 篇 10 主题 10 结构，跨篇相似度/共享段落/独有段落/跨国标题复用全部有硬校验。**写任何正文前必须对照，交付前必须跑 `check_diversity.py`。**

## 铁律

- **目录自选**：`<用户指定根目录>/<国家>自动化/开发-<国家>/` 放 Word，同层放 `<国家>开发标题.xlsx`；不同任务可换不同根目录。
- **变体文件夹必须和 `xx自动化` 一模一样（2026-12-21 用户红线，三次纠正）**：当同一市场拆成 `(长)直客 / (长)同行`（或 `(短)` 系列交给 `dev-letter-short`）时，**外层文件夹名必须带尾部「自动化」三个字**（如 `巴西(短)直客自动化`），和标准 `迪拜自动化` 完全同款；内部 `core = 文件夹名去掉尾部「自动化」`（保留 `(长)/(短)/(同行)/(直客)` 后缀），子目录 / docx 前缀 / 标题表用完整 core。则 `开发-<core>/`（10 封 docx）+ 外层 `<core>开发标题.xlsx`；docx 前缀 `<core>开发<N>`、标题表 A 列 `<core>开发<N>`、sheet 名 `<core>开发标题`。例：`巴西(短)直客自动化/` → `开发-巴西(短)直客/` + `巴西(短)直客开发1-FF_ ...` + `巴西(短)直客开发标题.xlsx`。**不得**外层漏「自动化」（`巴西(短)直客`）、**不得**内部只留国家名（如 `开发-巴西`、`巴西开发标题.xlsx`）、**不得**把 docx 平铺在文件夹外层。标准 `xx自动化` 同理：`迪拜自动化`→core `迪拜`→`开发-迪拜`。
- **只增不减**：母版实质信息（Zeya / CHIMON、2011、北京/天津/上海/深圳、SINOPEC / TEBA / CRRC、end-to-end、官网、24/7）每篇都要有；`[country]` / `[airline]` 必须替换。
- **纯三字代码**：航线与口岸只用 IATA 三字码，不写 `Incheon (ICN)` 之类；唯一例外是公司背景句 `Beijing, Tianjin, Shanghai and Shenzhen` 保留全称。
- **不虚构**：不编航班号、班期、机型承诺、合作协议；不把单点放大成区域（如 `深圳CZ-SVO` ≠ `into the CIS`）；不写名录里没有的直飞。
- **当次特定要求优先（2026-12-07）**：用户在本轮对话里明确给出的主推产品、价格数值或措辞，与内置名录/价格表默认值不一致时，先指出差异，再**以当次要求为准**写客户材料；只在本次任务生效，不改技能内置资料、不推广到其它批次。
- **开头固定 `Dear {{name}},`（红线，2026-12-07）**：每封信的**第一段必须**是字面量 `Dear {{name}},` —— ASCII 双花括号、小写 `name`、结尾英文逗号，供下游合并工具替换收件人名。不得用 `Dear Partner`、`[Name]`、`{Name}`、`{{Name}}`、`Dear Sir/Madam` 替代；`{{name}}` 在正文中只出现这一次。本地语问候（`Здравствуйте!` / `Estimado colega:` / `こんにちは。` 等）一律排在这一行之后。校验报 `DEAR_NAME_MISSING:` / `DEAR_NAME_VARIANT`，`generate_letters.py` 与 `verify_letters.py` 都会拦。
- **阿拉伯市场问候与发送时机（红线，2026-12-21）**：目标市场为埃及 / 利比亚 / 约旦巴勒斯坦 / 卡塔尔 / 沙特阿拉伯时，本地语问候用 `Salmoalikom`（愿平安降临于你），**排在 `Dear {{name}},` 之后的第一行**，绝不顶掉合并域；其余正文仍英文为主。这几个市场的客户上班时间为 15:00–23:30（客户当地时间），**建议 21:00 发送开发信**；**周五不上班，不安排发送**。发送时机作为交付时给用户的触达建议写明，不写进信件正文。详细口径见 `references/country_presets.md` 第七节。
- **标题现拟**：依每封信内容新拟，文件名 `{prefix}{N}-FF_ <标题>.docx`，标题表 B 列 `FF: <标题>`（下划线换冒号）。**同一批次内标题不得重复**；**不同国家之间允许沿用同一套标题模板**（用户 2026-12-07 明确「跨国复用没问题」，不必为跨国去重改标题）。但同序号的跨国两封信**正文**不得是「同一封信换国名」。
- **跨篇差异化是交付红线（2026-12-04）**：实质信息只增不减，但**不允许同一段模板文字出现在多篇**；10 篇 10 主题 + 10 结构，每篇至少 3 段仅本篇出现且承载真实增量信息；跨国同序号不得是同一封换国名。硬指标由 `validation.diversity` 管：篇间相似度 ≤0.70、共享段落字符占比 ≤0.35、独有段落 ≥3；未配置 diversity 直接报 `DIVERSITY_NOT_CONFIGURED`。规则与反例见 `references/anti_homogenization.md`。
- **产品推荐与报价援助必须分段（2026-12-22 用户红线，长/短、同行/直客全部适用）**：正文里同时出现「推荐我们自己的产品」与「需要报价援助」时，两者**必须各占独立段落**，不得合并在同一段。长版把报价援助单独成段（放在航线/产品段之后、实力或联系段之前）；短版见 `dev-letter-short` 的两段正文例外。标题若带报价援助诉求，也要在 FF 文案中体现。
- **产品完整呈现（2026-12-21 用户明确纠正，长短/同行/直客全部适用）**：当次主推产品是「多始发 × 多目的」线路矩阵（如哈萨克斯坦 FS 从 URC/YIN/CKG/XIY 到 ALA/NQZ/SCO）时，**每封信都必须完整列出全部始发与全部目的**，不得每封只抽一个始发/目的组合。跨篇差异化靠主题、结构、承载句式、增量细节实现；航线切入的差别只来自**表述角度**，**不来自拆分产品线**。若产品本身是单点，完整呈现该单点即可，不自行扩写。写配置时把全部始发与目的都列进 `validation.required` 正则，防止生成时漏列。
- 马来的两个辅助表（随机模板、WCA去重全邮箱）**不复制**。
- **语言默认英文为主，本地语只做点缀**：除非用户明确说「全篇小语种/全西语/全俄语」等，否则不得把整封信改成小语种；默认只放本地语问候、一句简短自我介绍、结尾短句，航线/产品/公司/CTA/联系方式全部英文。已按特殊要求交付的全本地语批次保持原样。**本地语问候不得顶掉开头的 `Dear {{name}},`**，只能排在它后面。
- **一事实一次，跨语言也不重复**：城市清单、成立年份、旺季稳舱、一周集货、稳价措辞、找 ALA 清关拖车伙伴、联系方式渠道，每样在一封信里只出现一次；**同一事实不得在两种语言里各写一遍**。去重方向由主语言决定：默认英文为主时删本地语复述、留英文；用户已指定全本地语批次时删英文复述、留非英语。`validation.required` 用正则兼容语言变体，`validation.bilingual_unique` 报 `BILINGUAL_DUP:`，`validation.redundancy` 继续管同一语言内重复；规则详见 `references/anti_redundancy.md`。
- **FS 只作本地资源、段长 2 句**：不得堆 AOC / IATA / Skytrax / 机队基地等百科信息，不得写我司中国直飞 ALA；不得写 `allocated space agreements`、`dedicated route agreements`、`airline partners` 等名录里没有的协议（红线 3）。
- **公司名统一，正文末尾绝对不写署名行**：全文只用 `CHIMON International Logistics Co., Ltd`，本地语点缀段同样带 `Co., Ltd`；`Зея` ↔ `Zeya` 对应。**信末最后一段必须是联系方式句（email / WhatsApp / phone / 24/7 那一句），其后直接结束，不得追加 `Zeya | Cargo | CHIMON`、`Zeya`、`Best regards, Zeya`、`Zeya / CHIMON` 等任何署名、职位、公司名、日期或分隔线**（2026-12-03 用户明确要求，属红线：`SIGNATURE_NOT_ALLOWED`）。名字只在开头的自我介绍（如 `soy Zeya, de CHIMON`）里出现，信末不再重复。**结尾寒暄语也算署名块**：`Saludos cordiales,` / `Atenciosamente,` / `Best regards,` / `此致` 之类单独成段的收尾语同样不许写，校验报 `SIGNATURE_NOT_ALLOWED:closing_salutation`（2026-12-07 新增）。

## 输入解析

| 用户给的 | 落到哪 |
| --- | --- |
| 输出根目录 / 归纳后文件夹 / 「放在某目录」 | `base_dir`（或 CLI `--base-dir`），必填，不得猜测 |
| 目标市场 + `[country]` 值 | `country_cn`、`letters` 里的市场名 |
| `[airline]` 替换参考 / 主推航司 | `letters` 航线段落 + `validation.required` |
| 篇数、是否要变体 | `letters` 数量（默认 10） |
| 语言要求（俄语点缀、去掉 Dear Partner、Telegram 优先） | `language` |
| 阿拉伯市场（埃及/利比亚/约旦巴勒斯坦/卡塔尔/沙特阿拉伯） | `language` 阿拉伯语点缀 + 交付附发送建议（21:00、避开周五），见 `country_presets.md` 第七节 |
| 现有联系人表 / WCA 表 | 联网检索公司名或邮箱域名，吸收行业表述；查不到跳过 |

用户没说清楚的部分按 `country_presets.md` 第四节默认，不要反复追问。

## 执行流程

1. **读资料（只读）**：读名录、母版 10 篇（`generate_letters.py --show-master`）、参考目录结构；从目标市场联系人表提取公司名/域名并联网检索同行空运业务介绍。
2. **定口径**：与市场对应的产品线要素清单、禁用词、语言、篇数、命名前缀；对照名录核一遍每条航线。有冲突先向用户说明。**判断主推产品是单点还是多始发 × 多目的矩阵；矩阵时每封信都必须完整列出全部始发与全部目的，不得各抽一个组合（见铁律「产品完整呈现」）。**
3. **写配置**：以 `assets/config_example.json` 为骨架写 UTF-8 JSON；`letters[]` 每篇 `{title, paragraphs[]}`，段落标记 `""` 空行 / `"• "` 项目符号 / `"# "` 加粗小标题。`validation.required` 逐项列成正则。
4. **先 dry-run**：`python scripts/generate_letters.py --config <cfg> --base-dir "<用户目录>" --dry-run`。缺要素、禁用词、`REDUNDANT:` / `FS_SECTION_TOO_LONG:` / `TOO_SIMILAR:` / `SHARED_PARAS:` / `UNIQUE_PARAS:` 都会在这里拦截；**改正文，不要删规则，也不要删实质信息**。
5. **正式生成**：去掉 `--dry-run`。脚本复用 `assets/style_base.docx`（Arial 11pt / A4，只替换 `word/document.xml`）写 docx、写标题表、自动打 `WORKBUDDY` 生成标识。
6. **回读校验**：`python scripts/verify_letters.py --config <cfg> --base-dir "<用户目录>"`，要求 `RESULT: PASS`；它会回读磁盘上的 docx **和标题表**再做一次单批跨篇检查。逐项核对 workflow 第 6 节清单。**校验脚本抛 `Traceback`、输出无法解析或非零退出，一律按 FAIL 处理，禁止当作「已通过」汇报**——此时 docx/标题表其实根本没被检查。xlsx 读写已内置标准库兜底，缺 `openpyxl` 不影响生成与校验。
7. **多国全批次校验**：`python scripts/check_diversity.py --preset-dir <配置目录> --base-dir "<用户目录>"`，要求 `RESULT: PASS`；检查跨国标题模板复用与同序号相似度。**单国 SKILL 步骤 6 通过不等于整批合格**。
8. **交付**：用 `present_files` 打开标题表与 2~3 篇代表信件，汇报路径、篇数、口径、素材来源、**篇间相似度 / 共享段落占比 / 独有段落数**与三步校验结果。

## 复现 / 换目录 / 复用

- 已交付批次换个根目录重出：直接用 `assets/preset_vietnam.json`（15 篇）或 `assets/preset_kazakhstan.json`（10 篇），换 `--base-dir` 即可；已验证 25 篇逐段一致。
- 把任意已生成批次反向导入为配置：`python scripts/import_existing_batch.py --doc-dir ... --xlsx ... --prefix ... --country-cn ... --output ...`，再补 `validation.required`。
- `examples/` 是两套已验收的原始实现（含各自校验脚本），只作写法参考，其中路径是当时硬编码的。

## 资源

| 路径 | 内容 |
| --- | --- |
| `references/self_operated_products.md` | **自营产品名录原文 + 结构化索引 + 红线规则 + SVO/CIS 等释义** |
| `references/price_list_chm_szx.md` | **价格表结构化解读**（非洲 ET / 欧洲 KC / 南美 / 印度 / 澳洲 / FS / OZ 速查 + 不可写红线） |
| `references/CHM-SZX 产品价格推广表.xlsx` | **价格表原件**（13 个 sheet，2026-12-07 内置；核对原始数字时打开） |
| `references/country_presets.md` | 越南 / 哈萨克斯坦已验收口径、母版实质信息、新市场默认参数 |
| `references/workflow.md` | 完整流程、配置字段表、校验清单、故障处理 |
| `references/anti_redundancy.md` | 去重精简规则、7 个重复点对照、信息风险、跨语言去重与单一本地语骨架、校验配置 |
| `scripts/letter_toolkit.py` | 通用库：母版解析、docx 构建、三字码清洗、标题表、AIGC 打标、校验 |
| `scripts/generate_letters.py` | 配置驱动生成 CLI（`--base-dir` / `--out-dir` / `--dry-run` / `--show-master`） |
| `scripts/verify_letters.py` | 回读校验 CLI（含单批跨篇检查） |
| `scripts/check_diversity.py` | 多国全批次差异化校验 CLI（跨国标题复用 / 同序号相似度 / 各国共享段落） |
| `references/anti_homogenization.md` | **跨篇差异化规则**（2026-12-04 用户复核）：硬指标、反例、误区 |
| `scripts/import_existing_batch.py` | 已有批次 → 配置 |
| `assets/style_base.docx` | 样式基准（Arial 11pt / A4） |
| `assets/master_template.docx` | 开发邮件母版（10 篇） |
| `assets/config_example.json` | 配置示例（2 篇，可直接 dry-run） |
| `assets/preset_vietnam.json` / `assets/preset_kazakhstan.json` | 两套可直接复现的完整配置 |
| `assets/preset_africa.json` | 非洲 10 篇（ET ex-TFU → ADD → 59 口岸，2026-12-07 交付） |
| `assets/preset_southamerica.json` / `assets/preset_europe/` | 南美 10 篇 / 欧洲 10 国各 10 篇 |
| `examples/` | 两套已验收的原始生成与校验脚本 |
