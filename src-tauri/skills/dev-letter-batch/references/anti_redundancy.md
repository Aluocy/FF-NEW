# 开发信去重与精简规则（2026-12-01 用户验收反馈）

> 适用：所有市场、所有篇数的开发信。哈萨克斯坦批次因「三卖点 bullet + allocated space/peak season 总述 + FS 段结尾」来回重述被用户指出，本文件即该次反馈的固化结果。
> 原则：**一个事实在一封信里只说一次。** 跨语言（俄/英、西/英等）同样受约束：不得把同一信息在两种语言里各说一遍；同一语言内也不得换个说法再说一遍。

## 一、一封开发信里最容易重复的 7 个点（逐个卡死）

| # | 重复点 | 处理 |
| --- | --- | --- |
| 1 | 城市清单：`branches in four first-tier cities … Beijing, Tianjin, Shanghai and Shenzhen` 与后文 `branch offices in Beijing, Tianjin, Shanghai and Shenzhen` | **只留一处**，放在英文正式自我介绍段。母版切入段（第 2/4/8/9/10 篇原稿）里重复的 `Founded in 2011 … with branches in …` 整句删掉或改写成不带年份/城市的新信息。 |
| 2 | 俄语自我介绍 `Меня зовут Зея …` 与英文 `This is Zeya from CHIMON …` | **删除英文介绍段**，把 `2011` 与四城市并入俄语自我介绍（`основанной в 2011 году, с офисами в Beijing, Tianjin, Shanghai and Shenzhen`）；同义内容只留一次。 |
| 3 | 舱位稳定：三卖点 bullet（`Stable space` / `allocated space agreements` / `peak season`）与独立总述句 `Pre-booked uplift under allocated space agreements … keep space and rates steady even in peak season` | **有卖点 bullet 的信整段删掉总述句**；没有 bullet 的信只保留一句改写后的旺季归因（`With uplift pre-booked ahead of peak season, we hold space and rates steady …`），不再复述产品段的一周集货。 |
| 4 | 提前一周深圳集货：产品② `consolidated in SZX one week ahead` 与 `one-week-ahead consolidation in SZX` | 只在产品②写一次；`one-week-ahead consolidation` 这个说法**整句不再出现**。 |
| 5 | 价格：`keep pricing predictable` 与 `keep … rates steady` | 二选一。有 bullet 的信由 bullet 承担，删总述句即可。 |
| 6 | 在 ALA 找清关拖车伙伴：产品段 `actively looking for a local partner on clearance and trucking` 与 FS 段结尾 `looking for a partner in ALA for clearance and trucking` | **产品段保留一次**（`clearance` / `trucking` 两个必含词在这里落地），FS 段改成一句指代，例如 `That local handover is exactly the piece we would like to build with you.`，不得再出现 `looking for a partner` / `clearance and trucking`。 |
| 7 | 联系方式：俄语 `… в Telegram или WhatsApp` + 英文 `Telegram (preferred), WhatsApp …` | **删除英文联系行**；渠道名只在俄语联系行出现一次，Telegram 优先于 WhatsApp，保留 `24/7`；俄语结尾短句保留 `ответим быстро`，不带渠道名。 |

## 二、额外信息风险（不只是重复）

1. **FS 段不得写成百科。** 原稿堆了 AOC / IATA 设计代码年份 / FS 代码启用年份 / Skytrax 三连奖 / A320 机队基地 / 2026 加入 IATA，对开发信太长、喧宾夺主，且这些是外部检索来的时效信息，不在名录内。
   - 现行口径：**加粗小标题 + 2 句**，只留「FS 是哈方本地承运人资源（境内衔接 + ALA 腹舱）＋不是我司中国直飞 ALA＋借本地交接找 partner」。
   - 必备否定句：`not a China–ALA service of our own, since our China-origin cargo moves in via OZ / ICN`（名录红线 5）。
   - 结尾用指代句，不重复 `looking for a partner`。
   - 硬上限：`validation.redundancy.max_fs_chars = 420`（FS 段正文字符数）。
2. **公司名与署名统一。** 全文只用 `CHIMON International Logistics Co., Ltd` 一种写法；俄语段也带 `Co., Ltd`，不得一处带一处不带。俄语 `Зея` / 英文 `Zeya` 保持对应。俄语自称统一用中性 `Приятно познакомиться.`，避免性别词形错误（原稿 `Рад знакомству`）。**信末不写署名行**：正文最后一段是联系方式句，不得再追加 `Zeya | Cargo | CHIMON`、`Saludos cordiales,` / `Best regards,` 这类单独成段的结尾寒暄语，或任何署名/职位/公司/日期/分隔线（`validation` 报 `SIGNATURE_NOT_ALLOWED:` / `SIGNATURE_NOT_ALLOWED:closing_salutation`）。
3. **不得编造协议类表述（名录红线 3）。** 原稿的 `allocated space agreements`（包板/包舱协议）、`dedicated route agreements` / `reliable route agreements`（专线协议）、`our airline partners include OZ, CZ, QR and FS`（与航司的合作关系，且把 FS 列进去触红线 5）都已清除。
   - 旺季归因只能落在名录允许的真实安排上：预锁 / 优先舱位（`pre-booked` / `priority uplift`）、OZ 经 ICN 中转、SZX 提前一周集货、卡空联运。
   - 以上词组已加入 `validation.banned`，出现即 `BANNED`。
4. **网址只出现一次。** `www.chimon.com.cn` 放在公司实力段；各篇 CTA 里 `You can find out more about us at www.chimon.com.cn` / `Check more info through www.chimon.com.cn` 删掉或改写。

## 三、默认结构：英文为主 + 本地语点缀

> **2026-12-07 补充**：所有信第一段固定为字面量 `Dear {{name}},`（ASCII 双花括号、小写 `name`、英文逗号），供下游替换收件人名；`Dear Partner` / `[Name]` / `{Name}` / `{{Name}}` 一律不接受。本地语问候排在它之后。校验码 `DEAR_NAME_MISSING` / `DEAR_NAME_VARIANT`。

```
开头第一段（固定）：Dear {{name}},
本地语问候（1 行，空行分隔）
本地语简短自我介绍（1 行：名字 + CHIMON International Logistics Co., Ltd + 中国；不写 2011 / 四城市）
英文公司背景句（1 行：CHIMON International Logistics Co., Ltd was founded in 2011, with branches in Beijing, Tianjin, Shanghai and Shenzhen.）
—— 不再写第二句 "This is Zeya from CHIMON…"
母版切入角度（各篇不同，不得重复年份/城市/卖点）
产品线（① OZ 经 ICN → ALA / TAS；② QR 卡空联运，SZX 提前一周集货 → AMS / LHR / LGG / FRA；CZ SVO 单独一句）
CTA 一次：在 ALA 找 local partner on clearance and trucking
[仅无 bullet 的信] 一句旺季归因
# FS 小标题 + 2 句
公司实力（SINOPEC / TEBA / CRRC / end-to-end / 官网）
各篇补充段（单证 / 追踪 / 条款 / 货类，各篇不同）
各篇 CTA（英文）
本地语结尾短句（不含渠道名，带 ответим быстро / 对应本地语）
英文联系方式（Telegram 优先 → WhatsApp → email → phone，24/7）
（信到此结束 —— 不写署名、不写 Zeya | Cargo | CHIMON、不写分隔线）
```

「只增不减」铁律仍然成立：Zeya / CHIMON、2011、四城市、SINOPEC / TEBA / CRRC、end-to-end、官网、24/7 每篇都要有，只是**各只说一次**，默认全部落在英文段落（本地语只做点缀）。

## 四、可执行校验

`scripts/letter_toolkit.py` 的 `check_text()` 读取 `validation.redundancy`：

- `phrases` + `max_occurrences`：逐篇统计关键短语出现次数，超过上限报 `REDUNDANT:<短语> x<n>`。
- `max_fs_chars`：定位含 `FS (FlyArystan)` 的段落，限制 FS 段正文长度，超限报 `FS_SECTION_TOO_LONG`。
- `validation.banned` 新增的协议/百科词表：出现即 `BANNED`。

`generate_letters.py --dry-run` 与 `verify_letters.py` 都会调用 `check_text`，因此**生成前和回读后都会拦重复**。新市场配置建议复制 `assets/preset_kazakhstan.json` 的 `validation.redundancy` 一节，按本市场卖点调整 `phrases`。

## 五、改写前后对照（哈萨克斯坦第 1 篇）

| 项 | 改前 | 改后 |
| --- | --- | --- |
| 城市清单 | 英文介绍段 + 第 3 段又一遍（部分篇） | 只在英文公司背景句（`Beijing, Tianjin, Shanghai and Shenzhen`） |
| `allocated space agreements` | 每篇 1~3 次 | 0（且禁用） |
| `one-week-ahead consolidation in SZX` | 产品② + 总述句 | 0（只在产品②写 `consolidated in SZX one week ahead`） |
| 找清关拖车伙伴 | 产品段 + FS 段结尾 | 产品段 1 次，FS 段指代 |
| Telegram / WhatsApp | 俄语 + 英文共 2 次 | 英文联系行 1 次（Telegram 优先） |
| 英/俄介绍 | 俄语 `Меня зовут Зея…` + 英文 `This is Zeya…` | 只留俄语简短介绍；英文改为公司背景句承载 2011 / 四城市，不再复述 Zeya |
| 英/俄 CTA | 英文 CTA + 俄语 `Будем рады…` | 英文 CTA 保留具体请求，俄语只留不带渠道名的短结尾，联系方式只在英文行 |
| FS 段 | 2 段、含 AOC / Skytrax / 机队 / IATA 年份 | 2 句，约 310 字符 |
| 公司名写法 | `CHIMON International Logistics` / `… Co., Ltd` 混用 | 统一 `CHIMON International Logistics Co., Ltd` |

## 六、跨语言语义重复：按主语言删复述（2026-12-01 用户二次反馈，最高优先级）

此前「双语（俄/英）各一遍是允许的」口径**作废**。同一事实在任何两种语言组合（西/英、日/英、韩/英、繁中/英、俄/英）里都只能写一次。**默认主语言是英文、本地语只做点缀；只有用户明确要求「全篇小语种」时，主语言才改为该小语种。**

| 项 | 规则 |
| --- | --- |
| 重复判定 | 不是逐字相同，而是**词义相同**：`soy Zeya, de CHIMON (China, desde 2011)` 与 `This is Zeya from CHIMON …, founded in 2011…` 是重复；`저는 … Zeya입니다` 与 `This is Zeya from CHIMON…` 是重复；西语航线段与英文航线段是重复。 |
| 删除方向 | **按主语言决定**：默认英文为主时，删掉本地语中复述英文的段落/句子，本地语只留问候、简短自我介绍、结尾短句；仅当用户明确要求全篇小语种时，才保留非英语版本、删英语复述。 |
| 唯一承载 | 母版实质信息（Zeya / CHIMON、2011、四城市、SINOPEC / TEBA / CRRC、end-to-end、官网、24/7）仍每篇必须有，但只能出现一次，且可以全部落在非英语段落。 |
| 四城市 | 西语写 `Beijing, Tianjin, Shanghai y Shenzhen`（全称不变，`and` → `y`）；俄语沿用 `Beijing, Tianjin, Shanghai and Shenzhen`；日/韩/繁中写各自语言中的全称。`code_cleanup.keep_phrases` 与 `validation.full_names` 要排除这些写法。 |
| 必含正则 | `validation.required` 用正则兼容语言变体，例如 `South America|Sudamérica`、`peak season|temporada alta`、`end-to-end|extremo a extremo`、四城市 `and|y`；**不要强制英文原串**，否则删除英文复述后会误报 `FACT_MISSING`。 |
| 自动拦截 | `validation.bilingual_unique` 为成对规则 `{"keep": "<非英语正则>", "drop": "<英语正则>"}`；`check_text()` 同时命中即报 `BILINGUAL_DUP:`，`--dry-run` 与 `verify_letters.py` 都会拦。 |
| 联系方式 CTA | 默认英文为主时：本地语只留不带渠道名的短结尾（如 `Будем рады сотрудничеству — ответим быстро.`），具体请求与 Telegram / WhatsApp / email / phone 只在英文 CTA + 英文联系行出现一次；全本地语批次则把请求并入本地语 CTA、删英文 CTA。 |

**已修正实例**：南美 10 篇（西/英 → 全西语）；韩国 10 篇、日本 10 篇（韩/英、日/英 → 本地语承担介绍与 CTA）；中国台湾批次全繁中。以上三批是按当时明确要求做的全本地语特例，保留原样。哈萨克斯坦 10 篇按最新默认口径改为**英语为主 + 俄语点缀**：俄语只留问候/简短自我介绍/结尾短句，删除英文自我介绍同义复述，2011 + 四城市改由英文公司背景句承载，产品/FS/CTA/联系方式全部英文。
