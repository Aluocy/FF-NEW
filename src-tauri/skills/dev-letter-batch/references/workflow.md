# 开发信批量生成：完整作业流程

## 0. 铁律（每次开工前默读）

1. **输出根目录由用户指定。** 绝不硬编码 `C:\Users\2\Desktop\zeya\邮件`。用户说「放在 D 盘某目录」就把那个目录作为 `base_dir`，其下才建 `<国家>自动化\`。
2. **航线事实只认 `references/self_operated_products.md`。** 用户给的英文参考与该名录冲突时，先指出冲突、给替代写法、等确认。用户在**当次对话**明确给出的特定口径/价格若与内置名录或价格表不一致，先说明差异，再按当次要求执行（2026-12-07 用户明确：当次特定要求优先）；只在本次任务生效，不改内置资料、不推广到其它批次。
3. **母版 10 篇的实质信息只增不减**；`[country]` / `[airline]` 必须替换，其他措辞可微调。
4. **凡能用 IATA 三字代码的地方只用代码**，唯一例外是公司背景四城市的英文全称。
5. **标题依每封信实际内容新拟**，不沿用马来/越南/哈萨克斯坦同序号标题；去掉国名后也不得与别国重复。
6. **跨篇差异化优先于单篇合规**（2026-12-04 用户复核）：10 篇必须 10 主题 + 10 结构，每篇至少 3 段独有且承载真实增量信息；**不得为了降相似度删掉任何母版实质信息**，只能换句式、换位置、换组织方式。详见 `references/anti_homogenization.md`。
7. **三步关卡缺一不可**：`--dry-run` → `verify_letters.py` → `check_diversity.py`（多国批次）。单篇 `PASS` 不能代表整批合格。

## 1. 输入解析

用户最少只需给：**输出根目录 + 目标市场 + 航线口径**。按 `references/country_presets.md` 第四节补默认值，不要反复追问。

| 用户说法 | 解析 |
| --- | --- |
| 「放在 `...\邮件`」/「归纳后文件夹」/「输出目录」 | `base_dir` |
| 「放在别处，换个目录」 | 换 `base_dir`，其他口径不变 |
| 「只做 10 篇」「再多 5 篇」 | `letters` 数量 |
| 「俄语优先」「开头要 Dear {{name}},」 | `language` 配置 + 每篇第一段（固定） |
| 「主推 FS」 | 见名录红线 5 |

若用户给的是已有批次想换目录重出：用 `scripts/import_existing_batch.py` 反向导入，或直接复用 `assets/preset_*.json`。

## 2. 准备素材（只读）

1. 读 `assets/master_template.docx`（或用户指定的母版）：用 `generate_letters.py --show-master` 输出 10 篇原文，确认切入角度与占位符位置。
2. 读 `assets/style_base.docx`：这是从马来成品提取的 Arial 11pt / A4 样式包，生成时只替换 `word/document.xml`，样式不丢。用户若指定别的样式文件，用 config 的 `style_doc` 覆盖。
3. 找联系人素材：目标市场目录下的 `*.xlsx`（发发联系人表 / WCA 表）。有公司名列就用公司名，只有邮箱就从域名推断；联网检索同行空运业务介绍，吸收**通用行业表述**（清关、原产地证、计费重、门到门、旺季预锁舱位、货类），查不到的公司跳过。素材只作增量，不替代名录事实。
4. 参考目录结构：`<base_dir>/马来自动化/开发-马来/`。辅助表（随机模板、WCA去重全邮箱）**不复制**。

## 3. 内容编排规则

- 每封信按母版对应篇的切入角度写，10 篇分别是：航线介绍 / 加比价伙伴 / 简要介绍 / 旺季舱位 / 服务概览 / 分层覆盖 / 稳舱稳价快确认 / 备选伙伴 / end-to-end / 一票货试价。**切入角度 ≠ 差异化**：10 篇还必须有 10 个独立主题（路由图 / 时效节奏 / 比价试价 / 旺季舱位 / 单证资料 / 货类与计费重 / 追踪与异常 / 全链条 / 目的端交接 / 询价清单）和 10 种结构（书信 / 编号清单 / Q&A / 路由图 / 货类清单 / 时间线 / 对比 / 场景 / FAQ / 短笺）。
- **换承载方式，不删实质信息**：同一事实（2011、四城市、SINOPEC / TEBA / CRRC、end-to-end、官网、24/7、航线要素）每篇都要有，但句式、段落位置、上下文各不相同；禁止把公司背景段、产品段、实力段、联系方式段原样复制进多篇。真实增量信息只写通用业务内容（单证、追踪、货类、计费重、Incoterms、目的端交接、询价字段），不得新增名录外的航线 / 口岸 / 班期 / 机型 / 协议。
- 每篇至少 3 段「仅本篇出现」的段落；只换问候语和 CTA 不算差异化。详见 `references/anti_homogenization.md`。
- 用户要变体时追加 N 篇，结构可换成编号列表、整段长信、Q&A、路由图、货类清单，但实质要素不能少。
- **每篇第一段固定为 `Dear {{name}},`**（字面量，ASCII 双花括号、小写 `name`、英文逗号），本地语问候排在其后；不得用 `Dear Partner` / `[Name]` / `{Name}` / `{{Name}}`。校验报 `DEAR_NAME_MISSING` / `DEAR_NAME_VARIANT`。
- 段落标记：`""` 空行；`"• "` 项目符号（缩进）；`"# "` 加粗小标题；其余为普通正文。
- 必含的母版实质信息：Zeya / CHIMON、2011、四个一线城市、SINOPEC / TEBA / CRRC、end-to-end、官网、24/7 联系方式。
- 航线口径按目标市场配置（见 `country_presets.md`）。每封信都必须写全该产品线的所有要素，并在 config 的 `validation.required` 里逐项列成正则。
- 语言：**默认英文为主 + 少量本地语点缀**（问候、一句简短自我介绍、结尾短句）；**除非用户明确要求「全篇小语种」，否则不得整篇改成小语种**。已按特殊要求交付的全西语/全韩语/全日语/全繁中批次保持原样。俄语区按哈萨克斯坦口径：俄语只做点缀，正文英文，Telegram 排在 WhatsApp 前；开头第一段固定 `Dear {{name}},`，`Dear Partner` 不再使用。任何双语组合都不得把同一事实在两种语言里各写一遍：默认英文为主时删本地语复述、留英文；全本地语批次则删英文复述、留非英语。`validation.required` 写成兼容语言变体的正则，`validation.bilingual_unique` 成对拦截。详见 `references/anti_redundancy.md` 第六节。
- 标题与文件名：`{prefix}{N}-FF_ <标题>.docx`；标题内不得含 `_` 或 `:`（脚本会拒绝）。
- **写正文前对照 `references/anti_redundancy.md`**：一个事实只说一次。默认英文为主时：本地语只做问候/简短自我介绍/结尾短句，**不再写第二句英文自我介绍**，公司背景句承担 `2011` + 四城市；旺季稳舱、一周集货、稳价措辞在产品段 / 卖点 bullet 里各只出现一次；找 ALA 清关拖车伙伴只在产品段一次、FS 段用指代句；官网只在公司实力段；Telegram / WhatsApp 只在英文联系方式行一次，俄语结尾短句不带渠道名。
- **FS 段固定为加粗小标题 + 2 句**，只讲本地承运人资源 + 借本地交接找 partner，不写 AOC / IATA / Skytrax / 机队 / 我司中国直飞 ALA；不写任何名录里没有的包板、专线或航司合作协议。
- **公司名全文统一** `CHIMON International Logistics Co., Ltd`（本地语点缀段同样带 `Co., Ltd`），`Зея` ↔ `Zeya` 对应。
- **信末不加任何署名/后缀（红线）**：`letters[].paragraphs` 的最后一段必须是联系方式句（`Please feel free to contact me by email, WhatsApp or phone — our team is available around the clock (24/7).` 或 Telegram 优先变体），写完就结束。**不得追加** `Zeya | Cargo | CHIMON`、单独的 `Zeya`、`Best regards, Zeya`、`Zeya / CHIMON`、职位行、公司名行、日期或分隔线。**结尾寒暄语（`Saludos cordiales,` / `Atenciosamente,` / `Best regards,` / `此致` 等）也属署名块**，单独成段同样不许写。校验会报 `SIGNATURE_NOT_ALLOWED:` / `SIGNATURE_NOT_ALLOWED:closing_salutation`；`clean_letters()` 与 `strip_signature()` 会直接把这类段落删掉。名字只出现在开头自我介绍里。

## 4. 写配置

以 `assets/config_example.json` 为骨架，或复制 `assets/preset_vietnam.json` / `assets/preset_kazakhstan.json` 改内容。

关键字段：

| 字段 | 说明 |
| --- | --- |
| `base_dir` | **必填**，用户选定的输出根目录；可被 `--base-dir` 覆盖 |
| `country_cn` / `prefix` / `out_dir` / `doc_folder` / `xlsx_name` | 命名与目录，留空则按 `country_cn` 推断 |
| `style_doc` / `template_doc` | 留空则用 skill 自带 assets |
| `language.russian` / `telegram_first` | 语言与渠道顺序校验 |
| `code_cleanup.enabled` / `keep_phrases` | 把 `Shenzhen (SZX)`、`SZX (Shenzhen)` 统一成 `SZX`；保护公司背景句 |
| `validation.required` | 正则数组，逐封信必含（三字代码、市场名、卖点、公司信息） |
| `validation.banned` | 正则数组，出现即失败（占位符、无依据的直飞口气、错误区域表述） |
| `validation.full_names` | 禁止出现的全称词表（配合 `keep_phrases` 排除公司背景句） |
| `validation.extra_regex_fail` | 额外红线，如编造航班号、把 CZ 挂进 ALA 线 |
| `validation.redundancy` | 去重校验：`phrases`（关键短语表）+ `max_occurrences`（默认 1）+ `max_fs_chars`（FS 段正文字符上限）。逐篇统计，超限报 `REDUNDANT:` / `FS_SECTION_TOO_LONG:` |
| `validation.bilingual_unique` | 跨语言去重：`[{"keep": "<非英语正则>", "drop": "<英语正则>"}, ...]`；两种正则同时命中同一封信即报 `BILINGUAL_DUP:`。用于防止「西语介绍 + 英文介绍」「本地语 CTA + 英文 CTA」这类同义复述 |
| `validation.diversity` | **新批次必填**：`max_similarity`（默认 0.70）/ `max_shared_ratio`（默认 0.35）/ `min_unique_paragraphs`（默认 3）/ `shared_threshold`（默认 0.8）。缺此配置报 `DIVERSITY_NOT_CONFIGURED`；历史批次复现可写 `enabled:false` 并注明理由。详见 `references/anti_homogenization.md` |
| `letters[]` | `{title, paragraphs[]}` |

## 5. 生成与校验

```bash
cd <skill>/scripts

# 先看母版 10 篇（只读）
python generate_letters.py --config ../assets/config_example.json --show-master

# 只校验内容，不写文件
python generate_letters.py --config <config.json> --base-dir "<用户目录>" --dry-run

# 正式生成
python generate_letters.py --config <config.json> --base-dir "<用户目录>"

# 回读校验（含单批跨篇检查）
python verify_letters.py --config <config.json> --base-dir "<用户目录>"

# 多国批次：跨国标题模板复用 + 同序号相似度（必跑）
python check_diversity.py --preset-dir ../assets/preset_europe --base-dir "<用户目录>"
```

生成脚本会：创建 `<base_dir>/<out_dir>/<doc_folder>/` → 逐篇写 docx → 写标题表（A 列 `prefix+N`，B 列 `FF: <标题>`，`_` 换成 `:`）→ 自动调用 `aigc_label.py --platform WORKBUDDY` 打标识 → 打印 manifest JSON。

标题表若已存在且内容一致，脚本跳过写入，避免预览面板占用导致失败，也保住已写入的生成标识；内容变化时才重写（被占用则提示关闭后重试）。

## 6. 交付前校验清单

- [ ] `verify_letters.py` 输出 `RESULT: PASS`，N 篇全 OK
- [ ] docx 数量 = `letters` 数量；每篇 ZIP 完整、Arial 11pt
- [ ] 无 `[country]` / `[airline]` 残留，无禁用词
- [ ] 无 `BILINGUAL_DUP:`：同一事实未在两种语言各写一遍；重复处已保留非英语、删除英语复述
- [ ] 三字代码齐全、无「全称＋括号」写法；公司背景四城市保留**且只出现一次**（西语用 `y` 连接）
- [ ] 无 `REDUNDANT:` / `FS_SECTION_TOO_LONG:`；逐封核对 7 个重复点（城市清单、俄英介绍、稳舱总述、一周集货、稳价、找 ALA 伙伴、联系方式）与 FS 段 2 句上限
- [ ] 公司名统一 `CHIMON International Logistics Co., Ltd`；无 `allocated space agreements` / `dedicated route agreements` / `airline partners` / FS 百科词
- [ ] 文件名 ↔ 标题表 A/B 逐行对应
- [ ] 标题表 2 列、N 行、已打生成标识
- [ ] 所有航线要素都能在 `self_operated_products.md` 找到依据；没有虚构航班号/班期/机型/协议
- [ ] **跨篇差异化**：`validation.diversity` 已配置且启用；无 `TOO_SIMILAR:` / `SHARED_PARAS:` / `UNIQUE_PARAS:` / `TITLE_DUP:` / `DIVERSITY_NOT_CONFIGURED`
- [ ] **多国批次**：`check_diversity.py` 输出 `RESULT: PASS`；无 `TITLE_TEMPLATE_REUSE:` / `CROSS_INDEX_TOO_SIMILAR:`；已记录篇间相似度与共享段落占比
- [ ] 每篇至少 3 段仅本篇出现且承载真实增量信息；10 篇主题与结构互不重复；实质信息一项没少
- [ ] **阿拉伯市场**（埃及/利比亚/约旦巴勒斯坦/卡塔尔/沙特阿拉伯）：`Salmoalikom` 排在 `Dear {{name}},` 之后首行、未顶掉合并域；交付说明里写明建议 21:00（客户当地时间）发送、周五不发送（见 `country_presets.md` 第七节）
- [ ] 用 `present_files` 打开标题表 + 2~3 篇代表性信件，汇报路径、篇数、口径、相似度数字与三步校验结果

## 7. 常见问题

| 现象 | 处理 |
| --- | --- |
| 标题表写入 `PermissionError` | 它正开在预览面板。关闭面板重跑；内容未变时脚本会自动跳过 |
| `style_doc not found` | 用 skill 自带 `assets/style_base.docx`，或让用户给一份目标格式的 docx |
| `openpyxl` 缺失 | **无需处理**：`letter_toolkit.py` 的 xlsx 读写已改为标准库 `zipfile` + `ElementTree` 优先，openpyxl 只在可用时用于完整样式。无第三方依赖也能生成与回读校验；`pip install openpyxl` 仅是可选增强 |
| 回读校验脚本抛 `Traceback` / 输出无法解析成 JSON | **一律视为 FAIL**，绝不能当作「校验通过」报给用户。常见原因是运行环境换了 Python、第三方库消失；先跑一次单个国家的 `verify_letters.py` 看完整堆栈，修好依赖或改用标准库路径后再全量重跑。校验崩溃时标题表/格式其实根本没被检查 |
| 校验报 `FACT_MISSING` | 补正文，不要删 `validation.required` 里的规则 |
| 校验报 `REDUNDANT:<短语> x<n>` | 同一封信里该事实被说了多次：删掉后文的重述句或改成指代，不要删 `validation.redundancy.phrases` 规则 |
| 校验报 `FS_SECTION_TOO_LONG` | FS 段又写成百科了，压回 2 句（本地资源 + 指代句），见 `anti_redundancy.md` |
| 用户反馈「内容冗余 / 翻来覆去」 | 先按 `anti_redundancy.md` 一事实一次逐项扫，再对 `preset_*.json` 改写并重生成；改完把新注意点补回该文件和校验配置 |
| 用户反馈「开发信都一样 / 敷衍」 | **不是删实质信息**，而是按 `anti_homogenization.md` 换承载方式：10 篇 10 主题 10 结构、每篇 ≥3 段独有且带真实增量信息、跨国重拟标题；补 `validation.diversity` 后重跑 dry-run / verify / check_diversity 三步，并向用户汇报相似度数字 |
| 校验报 `TOO_SIMILAR:` / `SHARED_PARAS:` / `UNIQUE_PARAS:` | 整批同质化：改写模板段、增加主题专属段落、换结构，**不要调大阈值、不要关校验**。同理 `TITLE_TEMPLATE_REUSE:` 要逐国重拟标题 |
| 校验报 `BILINGUAL_DUP:<正则>` | 同一事实在非英语和英语里都出现了：删掉英语复述段落/句子，把英语独有的信息（如 2011、四城市、货物信息要求）合并进非英语段落，不要删 `validation.bilingual_unique` 规则；同时确认 `validation.required` 已写成兼容语言变体的正则 |
| 用户给的英文参考与名录冲突 | 停下来说明冲突，按名录给替代写法，确认后再写（哈萨克斯坦 `into the CIS` 事件） |
| 想把一个已交付批次换个目录重出 | `python import_existing_batch.py ...` 反向导入，或直接用 `assets/preset_*.json` + 新 `--base-dir` |

## 8. 已验收实例

`examples/` 下是 2026-11-25 两套原始实现（越南 15 篇、哈萨克斯坦 10 篇），含各自的生成与校验脚本，可作为写法参考。它们**硬编码了当时的输出目录**，仅作参考；实际运行请用参数化的 `generate_letters.py` / `verify_letters.py`。
