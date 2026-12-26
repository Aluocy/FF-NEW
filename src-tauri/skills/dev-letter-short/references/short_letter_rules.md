# 短开发信硬规则（一段式；含报价援助时两段正文）

## 1. 结构：合并域 + 正文段

- 第 1 个非空段落 = 字面量 `Dear {{name}},`。ASCII 双花括号、小写 `name`、英文逗号。这是邮件合并域，**不是正文内容**，不参与 30–100 词计数。
- 第 2 个非空段落 = 正文段，30–100 词（按空白分词）。
- **默认严格一段式**：不允许第 3 个非空段落；不允许项目符号、小标题、空行堆叠。
- **报价援助例外（2026-12-22 用户红线，长/短全部适用）**：正文同时含「推荐我们自己的产品」与「急需报价援助」时，必须**分段**——第 2 段只放完整产品线推荐，第 3 段放报价援助 + CTA + `Here's Zeya from CHIMON (www.chimon.com.cn)` 结尾句；`validation.short.max_paragraphs = 3`，30–100 词按两段正文合计计数；谢绝把援助句塞进产品段。校验码 `ASSISTANCE_NOT_SEPARATED`。
- 校验码：`DEAR_NAME_MISSING` / `DEAR_NAME_VARIANT` / `TOO_FEW_WORDS` / `TOO_MANY_WORDS` / `TOO_MANY_PARAGRAPHS` / `ASSISTANCE_NOT_SEPARATED`。

## 2. 正文四要素（只写这四样）

| 要素 | 固定写法 | 说明 |
| --- | --- | --- |
| 主推产品 / 航线 | 只用 IATA 三字码 + 二字航司码 | 例 `FS to KC or FZ into DXB`、`WE into ICN on D2, D3, D5 and D6` |
| 公司 JC ID | `JC ID: 158928` | 全文只出现一次；来自用户签名 `JC TRANS ID: 158928` |
| 报价 CTA | 请对方分享货物信息 → 我给报价作参考 | 每篇措辞不同，但必须含 `quotation`；不得让客户「去网站看资料」 |
| 个人介绍收尾 | `Here's Zeya from CHIMON (www.chimon.com.cn)` | **字面量、必须原样出现、必须放在正文最后一句**；网站在这一句里出现一次 |

**收尾逻辑（2026-12-21 用户修正，红线）**：
- ❌ `For the routing details, see www.chimon.com.cn` / `Routing details at www.chimon.com.cn` / `Learn more at www...` / `Website: www...` / `Details at www...` / `Visit www...` / `More at www...` 全部禁止（`OLD_WEBSITE_CTA` + `validation.banned`）。
- ✅ 逻辑：`For the routing details, please share some cargo with me and I'll give you a quotation for reference. Here's Zeya from CHIMON (www.chimon.com.cn).` 前面可加 `JC ID: 158928.`。
- 10 篇的 CTA 前半句要换说法（避免 `TOO_SIMILAR`），但 `Here's Zeya from CHIMON (www.chimon.com.cn)` 这句保持一致。

**不得出现**（`BANNED:` 校验）：
- 额外署名/落款：`Best regards`、`Sincerely`、`Kind regards`、`CHIMON International Logistics`、日期、分隔线。上面的 Zeya 介绍句是正文最后一句，不算署名块。
- 公司背景：`founded in 2011`、`Beijing, Tianjin, Shanghai and Shenzhen`、`SINOPEC`、`TEBA`、`CRRC`、`24/7`。
- 联系方式：电话、WhatsApp、邮箱地址（网站本身允许）。
- 无依据话术：guaranteed、 cheapest、 unlimited、we exclusively operate 等。
- 模板空话标题：`A Brief Introduction`、`Field notes on`、`An open question`、`at a glance`、`without the sales pitch`。

## 3. 航线事实红线（继承 dev-letter-batch）

- 唯一事实源：`dev-letter-batch/references/self_operated_products.md` + `price_list_chm_szx.md`；当次用户明确口径优先。
- 单点不放大成区域：`CKG / XIY / YIN` 就是三个具体口岸，不写成 `all of China`。
- 不写名录里没有的直飞、航班号、机型承诺、包板/包舱协议；`irregular updates` / `单询` 的点不写成稳定班期。
- `FS` = FlyArystan，只作目的端本地承运人资源，不宣称我司中国直飞 ALA。
- 口岸只用三字码；公司背景句本 skill 不用。

## 4. 直客 / 同行同产品换写法

| 版本 | 受众 | 口吻 |
| --- | --- | --- |
| `(短)直客` | 货主 / 发货人 | `your cargo`、`your shipment`、`for your next booking` |
| `(短)同行` | 货代同行 / 代理 | `your clients' cargo`、`for your rate card`、`a second option for your portfolio` |

同一产品事实在四个版本里都要出现，但**承载句子不同**：不得把同一段正文只替换称呼/国名复用。校验 `TOO_SIMILAR` / `SHARED_PARAS` 会拦。

## 5. 反同质化（10 篇 10 主题 10 结构）

- 每篇聚焦一个不同角度：航线全貌 / 价格档位 / 中转交接 / 班期 / 口岸差异 / 散货 / 起吨重量 / 时效 / 目的端衔接 / 报价所需信息。
- 实质信息只增不减，但承载方式必须换。
- 硬指标：`validation.diversity` 必配；篇间相似度 ≤0.72、共享段落占比 ≤0.35、独有段落 ≥1；标题不重复（`TITLE_DUP`）。
- 同序号跨版本（短直客 / 短同行）正文不得是同一封换词；标题允许一致以便一一对应。
- **产品完整呈现（2026-12-21 用户明确纠正，长短/同行/直客全部适用）**：主推产品是多始发 × 多目的矩阵（如 FS 从 URC/YIN/CKG/XIY 到 ALA/NQZ/SCO）时，**每封信正文都必须完整列出全部始发与全部目的**，不得靠「这封抽 URC→ALA、那封抽 XIY→NQZ」凑差异化；单段词数不够时精简措辞而非砍掉口岸。差异化只来自开场句式、价值点、CTA、主题角度，不来自拆分产品线。单点产品完整呈现该单点即可。

## 6. 标题规则

- 实质、吸引人、具体：写三字码、口岸、航司、价格、重量档、天数。
- 同批不重复；`FF_ ` 后文案与标题表 B 列完全一致。
- Windows 文件名禁 `:` 和 `/`，用 ` - ` 或 `–` 替代；禁止空格开头结尾。

## 7. 目录结构与内部命名（红线，2026-12-21）

**外层文件夹名必须带尾部「自动化」三个字，和 `xx自动化` 一模一样；内部 core = 文件夹名去掉「自动化」，子目录 / docx 前缀 / 标题表用完整 core（含 `(短)/(长)/(同行)/(直客)` 后缀），不得只留国家名，也不得把 docx 平铺在文件夹外层。**

```
<base-dir>/巴西(短)直客自动化/                 ← 外层文件夹 = core + 自动化（和 xx自动化 同款）
├── 开发-巴西(短)直客/                         ← 子目录 = 开发- + core（去掉「自动化」）
│   └── 巴西(短)直客开发<N>-FF_ <标题>.docx     ← docx 前缀 = core + 开发
└── 巴西(短)直客开发标题.xlsx                   ← 标题表 = core + 开发标题.xlsx（外层）
```

- 推导：设 `core = 文件夹名去掉尾部「自动化」`（`巴西(短)直客自动化`→`巴西(短)直客`、`迪拜自动化`→`迪拜`），则 `prefix = core + 开发`、`doc_folder = 开发- + core`、`xlsx_name / sheet_title = core + 开发标题`；标题表 A 列 `<prefix><N>`、B 列 `FF: <标题>`。外层文件夹名 = `core + 自动化`。
- **禁** 外层漏「自动化」（`巴西(短)直客`）、**禁**内部只写国家名（如 `开发-巴西`、`巴西开发标题.xlsx`）、**禁** doc_folder 留空、**禁** docx 平铺外层。
- `generate_short.py` / `verify_short.py` 的 `check_structure()` 会拦截，违规报 `BAD_PREFIX` / `BAD_STRUCTURE`。

## 9. 阿拉伯市场：埃及 / 利比亚 / 约旦巴勒斯坦 / 卡塔尔 / 沙特阿拉伯（2026-12-21 用户新增）

| 项 | 值 |
| --- | --- |
| 适用国家 | 埃及、利比亚、约旦巴勒斯坦、卡塔尔、沙特阿拉伯 |
| 问候语 | 正文段以 `Salmoalikom`（愿平安降临于你，`السلام عليكم` 音译）开头，用户指定写法，不擅自改成 `As-salamu alaykum` 等变体。**并入唯一正文段首句**，不另起第 3 段（`TOO_MANY_PARAGRAPHS` 照常拦），不顶掉 `Dear {{name}},` 合并域（`DEAR_NAME_MISSING` 照常拦） |
| 词数 | `Salmoalikom` 计入正文 30–100 词；四要素仍在，总词数别超限 |
| 校验配置 | 阿拉伯市场批次的 `validation.required` 增加 `Salmoalikom` 正则；其余四要素、禁用词、网站 CTA 规则不变 |
| 客户上班时间 | 15:00–23:30（客户当地时间） |
| 建议发送时间 | 21:00（客户当地时间），落在上班窗口内 |
| 周五 | 阿拉伯客户周五不上班，周五不发送/不排期 |
| 落点 | 上述发送时机是**交付时给用户的触达建议**，不写进正文、不进 `validation.required`；仅 `Salmoalikom` 作为正文问候进 `required` |

## 8. 校验配置骨架

```json
"validation": {
  "required": ["\\bDXB\\b", "\\b4\\.23\\s*USD/KGS\\b", "www\\.chimon\\.com\\.cn", "JC ID: 158928", "Here's Zeya from CHIMON \\(www\\.chimon\\.com\\.cn\\)", "\\bquotation\\b"],
  "banned": ["Best regards", "founded in 2011", "SINOPEC", "\\b24/7\\b", "A Brief Introduction", "see www\\.chimon\\.com\\.cn", "Website: www", "Learn more at www", "Details at www"],
  "min_paragraphs": 2,
  "short": {"min_words": 30, "max_words": 100, "max_paragraphs": 2},
  "diversity": {"enabled": true, "max_similarity": 0.72, "max_shared_ratio": 0.35, "min_unique_paragraphs": 1, "shared_threshold": 0.8}
}
```
