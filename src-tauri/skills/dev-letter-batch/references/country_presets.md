# 已验收的国家口径（可作为新市场模板）

两套均已交付并通过回读校验。新市场按同一骨架改「航线口径 / 语言 / 篇数 / 命名」即可，完整实现见 `examples/`。

> **全批次通用（2026-12-07）**：每封信第一段固定为字面量 `Dear {{name}},`，其后才排本地语问候（`Здравствуйте!` / `Estimado colega:` / `こんにちは。` / `안녕하세요!` / `尊敬的合作夥伴，您好！`）。`Dear Partner` 不再使用。校验码 `DEAR_NAME_MISSING` / `DEAR_NAME_VARIANT`。

## 一、越南（15 篇，10 母版 + 5 变体）

| 项 | 值 |
| --- | --- |
| `[country]` | Vietnam / Vietnam market |
| `[airline]` | CZ / VZ / OZ（完整自营航线模式，不是罗列航司代码） |
| 必含要素 | 中国⇄越南空运进出口双向；两条覆盖方式 Direct + Connecting；**CZ 窄体 SZX → SGN / HAN 直飞**；**VZ 每日头程 ex-CTU 经 BKK**；**OZ ex-CAN / SZX / PEK 经 ICN**，喂给 SGN / HAN + 越南全境 + 东南亚网络；旺季 priority space / better rates |
| 11 个硬代码 | CZ, SZX, SGN, HAN, VZ, CTU, BKK, OZ, ICN, CAN, PEK |
| 语言 | 全英文；保留 `Dear Partner,` |
| 命名 | `越南开发1…15-FF_ <标题>.docx`；目录 `越南自动化\开发-越南\`；标题表 `越南开发标题.xlsx` |
| 素材 | `越南发发联系人-邮件.xlsx` 邮箱域名 → 622 个企业域名；联网参考 PAM Cargo、GloTrans、SOTRANS 等，吸收 Form E、VNACCS/VCIS、计费重、门到门等表述 |
| 特殊 | 后处理 `to_codes()` 把 `Shenzhen (SZX)` / `SZX (Shenzhen)` 统一为 `SZX`；公司背景四城市保留 |
| 变体结构 | 编号列表、整段长信、Q&A、路由图、货类清单 |

## 二、哈萨克斯坦（10 篇，母版 10 篇，不做变体）

| 项 | 值 |
| --- | --- |
| `[country]` | Kazakhstan |
| `[airline]` | OZ / CZ / QR / **FS**（重点主推） |
| 必含要素 | China⇄Kazakhstan 进出口双向，**两条独立产品线**：① China → ALA by air：OZ 经 ICN ex-CAN / SZX / PEK 进 ALA 和 TAS；② ALA → Europe by truck（air-truck）：QR lane，SZX 提前一周集货，ALA 卡车到 AMS / LHR / LGG / FRA。商业含义：既能喂货进 ALA，也能在 ALA 交接欧洲段；**CTA = 找当地清关 + 卡派 partner** |
| CZ 口径（方案 A） | 只写 `CZ wide-body ex-SZX to SVO`，单独成句、明确 `not part of the ALA set-up`；**不写 `into the CIS`** |
| FS 口径（2026-12-01 精简） | **只写 2 句**：`FS (FlyArystan) is Kazakhstan's own low-cost carrier, a familiar local resource for domestic connections and belly-hold uplift out of ALA — not a China–ALA service of our own, since our China-origin cargo moves in via OZ / ICN.` + 一句指代 `That local handover is exactly the piece we would like to build with you.`。每篇独立加粗小标题。**禁止**再堆 AOC / IATA 设计代码年份 / FS 代码启用年份 / Skytrax 奖项 / A320 机队基地 / IATA 会员年份等百科信息（外部时效信息、喧宾夺主）；不写我司自营中国直飞 ALA，不编航班号/班期/机型承诺。段长上限见 `validation.redundancy.max_fs_chars`。详见 `anti_redundancy.md` |
| 15 个硬代码 | OZ, ICN, CAN, SZX, PEK, ALA, TAS, QR, AMS, LHR, LGG, FRA, CZ, SVO, FS |
| 禁用 | `Dear Partner`、`into the CIS`、`non-stop`、`direct flight`、`guaranteed space`、`allocated space agreements`、`dedicated route agreements`、`reliable route agreements`、`airline partners`、FS 百科词（AOC / Skytrax / IATA designator / Best Low-Cost Carrier）、编造航班号/班期、把 CZ 挂进 ALA 线 |
| 语言 | **开头 `Dear {{name}},` + 英语为主 + 俄语点缀（默认口径）**：俄语只留问候 `Здравствуйте!` / `Добрый день!` / `Здравствуйте, коллеги!`、一句简短自我介绍（名字 + `CHIMON International Logistics Co., Ltd` + 中国，**不写 2011 / 四城市**）、结尾短句（不带渠道名，保留 `ответим быстро`）；**删除英文 `This is Zeya from CHIMON…` 同义复述**，改由英文公司背景句承载 `2011` + `Beijing, Tianjin, Shanghai and Shenzhen`；航线、产品、FS、公司实力、CTA、联系方式全部英文；**无 Dear Partner**；Telegram 优先于 WhatsApp，再 email / phone，24/7 保留；**信末不加署名行**（不写 `Zeya | Cargo | CHIMON`，联系方式句即结尾） |
| 命名 | `哈萨克斯坦开发1…10-FF_ <标题>.docx`；目录 `哈萨克斯坦自动化\开发-哈萨克斯坦\`；标题表 `哈萨克斯坦开发标题.xlsx` |
| 素材 | `客户\其他\中亚\哈萨克斯坦\origin\WCA-中亚.xlsx` 的 45 个公司名（Globalink、M-Spedition 等）；联网吸收 EAC、HS 归类、groupage、货险、实时轨迹等表述，查不到的跳过 |
| 旺季归因 | 预锁/优先舱位 + SZX 提前一周集货 + OZ/ICN 中转，**不写** `guaranteed space…from major Chinese airports`，**不写** `allocated space agreements` 等名录里没有的协议。有卖点 bullet 的信（7、10）删掉独立总述句；其余信只留一句 `With uplift pre-booked ahead of peak season, we hold space and rates steady on both lanes when the market tightens.`，不复述产品段的一周集货 |
| 去重 | 每封信里「四城市 / 2011 / 旺季稳舱 / 一周集货 / 稳价 / 找 ALA 清关拖车伙伴 / 官网 / Telegram / WhatsApp」各只出现一次，**信末没有任何署名行**；俄语只做点缀，**不得再写英文自我介绍或英文结尾复述俄语**；`validation.redundancy` 管同一语言内重复，`validation.bilingual_unique` 管俄/英同义复述，详见 `anti_redundancy.md` |

## 三、母版 10 篇的实质信息（任何市场都只增不减）

- Zeya / CHIMON International Logistics Co., Ltd
- 成立于 2011 年
- 四个一线城市分支：`Beijing, Tianjin, Shanghai and Shenzhen`（用户明确要求保留全称写法）
- 财富 500 客户：SINOPEC / TEBA / CRRC
- end-to-end solutions for export/import cargo
- 官网 `www.chimon.com.cn`
- 24/7 联系方式
- 每篇母版的原始切入角度：① 航线介绍 ② 加一个比价伙伴 ③ 简要介绍 ④ 旺季舱位 ⑤ 服务概览 ⑥ 三层覆盖 ⑦ 稳舱/稳价/快确认 ⑧ 备选伙伴 ⑨ end-to-end ⑩ 一票货试价

## 四、扩展新市场的必填信息

用户只需给「输出根目录 + 目标市场 + 航线口径」。其余按默认值推断；若以下信息缺失，先按默认并在交付时说明，不要反复追问：

| 参数 | 默认 |
| --- | --- |
| 篇数 | 10（母版 10 篇）；用户要变体时按「10 + N」 |
| 命名前缀 | `<国家中文名>开发` |
| 目录 | `<输出根目录>/<国家中文名>自动化/开发-<国家中文名>/` |
| 标题表 | `<输出根目录>/<国家中文名>自动化/<国家中文名>开发标题.xlsx` |
| 语言 | **默认英文为主 + 少量本地语点缀**（问候 / 简短自我介绍 / 结尾短句）；**除非用户明确要求全篇小语种，否则不得整篇改成小语种**。已按特殊要求交付的全本地语批次保持原样 |
| 素材源 | 输出根目录下的联系人表 / WCA 表，取公司名或邮箱域名联网检索；查不到跳过 |
| 辅助表 | 不复制马来的「随机模板」「WCA去重全邮箱」 |

## 五、南美（10 篇，全西语，2026-12-01 验收）

| 项 | 值 |
| --- | --- |
| `[country]` | South America / Sudamérica |
| 航线 | ET 澳门 MFM 经 MAD 转南美，航次 D47，25 个口岸（BOG / EZE / GRU / SCL / LIM 等）；ET 鄂州 EHU 直飞 GRU、SCL；CZ 宽体 ex-SZX→MEX 仅作独立单点，明确不属南美网络 |
| 语言 | **全西语**：首行 `Dear {{name}},`，次行 `Estimado colega:` +   `soy Zeya, de CHIMON (China, desde 2011)` + 西语航线段 + 西语 CTA + `Saludos cordiales,` + `Zeya \| Cargo \| CHIMON`。四城市写 `Beijing, Tianjin, Shanghai y Shenzhen`；WhatsApp / 官网 / 24/7 保留通用写法 |
| 跨语言去重 | 不写英文介绍段、英文航线段、英文 CTA；`validation.bilingual_unique` 成对列出 `soy Zeya`↔`This is Zeya`、`vuelo D47`↔`flight D47`、`Sudamérica`↔`South America`、`temporada alta`↔`peak season`、`extremo a extremo`↔`end-to-end` 等 |
| 必含正则 | 语言中性：`South America|Sudamérica`、`peak season|temporada alta`、`end-to-end|extremo a extremo`、四城市 `and|y`；机场代码 ET / MFM / MAD / D47 / EHU / GRU / SCL / BOG / EZE / LIM 照常必含 |
| 命名 | `南美开发1…10-FF_ <标题>.docx`；目录 `南美自动化\开发-南美\`；标题表 `南美开发标题.xlsx`（标题沿用英文，便于与既有标题表体系一致） |
| 可复现配置 | `assets/preset_southamerica.json` |

> 跨语言「各写一遍」的旧口径（俄/英双语）已作废；已交付的旧批次如需统一，按 `anti_redundancy.md` 第六节重出。

## 六、非洲（10 篇，全英文，2026-12-07 交付）

| 项 | 值 |
| --- | --- |
| `[country]` | Africa |
| 航线 | **ET ex-TFU → ADD → 59 个非洲口岸**（价格表 `成都ET` sheet）；货机 + 客机两种运力；重量档 +45/+100/+300/+500/+1000KG（不写数字） |
| 必含要素 | Africa、`ET`、`TFU`、`ADD`；每篇列举 8~10 个口岸三字码且各篇不同；普货/托盘/温控等货物限制；目的端只到机场，清关派送由客户代理或客户指定伙伴 |
| 禁用 | `LOS`（价格表标注「单询」）、`all of Africa` / `Africa-wide` / `into Africa`、航班号（D2357/D1246 亦不写）、`OZ / CZ / KC / QR / 6E / VZ / FS`、价格与附加费、任何「我司在非洲有清关/仓配/办公室」的表述 |
| 语言 | **全英文**（非洲无单一本地语，按默认口径不做本地语点缀）；**首行固定 `Dear {{name}},`**（2026-12-07 红线，`Dear Partner` 已停用），其后直接进自我介绍 |
| 命名 | `非洲开发1…10-FF_ <标题>.docx`；目录 `非洲自动化\开发-非洲\`；标题表 `非洲开发标题.xlsx` |
| 10 篇主题 | 路由图 / 时效时间线 / 比价试价 / 运力 Q&A / 货类与计费重 / 单证资料 / 现状对比 / 单票场景 / 目的端交接 / 询价清单 |
| 可复现配置 | `assets/preset_africa.json` |
| 实测指标 | 篇间相似度 max 0.286（限 0.70）；共享段落 0；每篇独有段落 ≥3；跨国同序号 max 0.399（限 0.75）；标题模板跨国复用 0（**复用本身已允许**，`--max-title-reuse` 默认 99） |
| 未写入 | `KC 南美卡空联运` 里的 4 个非洲口岸（BKO/CKY/DSS/FIH）作备选路径，未写进本批；`新疆ET` sheet 因始发地自相矛盾未使用 |

## 七、阿拉伯市场：埃及 / 利比亚 / 约旦巴勒斯坦 / 卡塔尔 / 沙特阿拉伯（2026-12-21 用户新增）

| 项 | 值 |
| --- | --- |
| 适用国家 | 埃及、利比亚、约旦巴勒斯坦、卡塔尔、沙特阿拉伯（用户 2026-12-21 一次点名的五个阿拉伯市场） |
| 本地语问候 | `Salmoalikom`（愿平安降临于你，阿拉伯语 `السلام عليكم` 的音译写法），**排在 `Dear {{name}},` 之后第一行**；不得顶掉开头合并域（红线不变，`DEAR_NAME_MISSING` / `DEAR_NAME_VARIANT` 照常拦）。写法用用户指定的 `Salmoalikom`，不擅自改成 `As-salamu alaykum` / `السلام عليكم` 等变体，除非用户当次要求 |
| 语言 | 默认英文为主 + 阿拉伯语问候点缀：`Salmoalikom` 只承载问候，一句简短自我介绍可用阿拉伯语，航线/产品/公司实力/CTA/联系方式全部英文；同一事实不得英阿各写一遍。仅当用户明确要「全阿拉伯语」时才整篇本地化（届时 `Dear {{name}},` 仍保留第一行） |
| 客户上班时间 | 15:00–23:30（客户当地时间）。按此时窗口安排触达 |
| 建议发送时间 | **21:00（客户当地时间）**发送开发信，落在上班窗口内且接近黄金时段 |
| 周五规则 | **阿拉伯客户周五不上班，周五不发送开发信/触达**；排期时跳过周五 |
| 落点 | 发送时机是**触达建议**，写在交付说明/工作逻辑里告知用户，**不写进信件正文、不进 `validation.required` 正则**。若用户要的是可直接照抄的发送话术，另在交付说明里单列 |
| 去重 | `Salmoalikom` 每封只出现一次；`anti_redundancy.md` 的一事实一次、跨语言去重照常适用 |
