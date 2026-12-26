# 反同质化、防封号与释义列规则

## 一、八个变化维度（每次批量生成都要跨维度错开）

| 维度 | 怎么变 | 例子 |
| --- | --- | --- |
| 1. 开场句式 | 问候+名字 / 近况问句 / 老客户重新接手 / 第三方引荐 / 直接切入市场 | `Hi {name}, hope you're well.` / `Hi {name} — quick one about KUL.` / `Hi {name}, I've just taken over this lane.` |
| 2. 自我介绍切入点 | 新接手业务 / 专注某航线 / 长期做中国出港 / 刚接手某市场 | 不要每条都用 `This is Zeya from CHIMON` |
| 3. 航线切入 | 直接列全矩阵口岸 / 讲中转路径 / 讲时效 / 讲本地衔接 / 讲货物限制；**不得靠抽取不同航线点做差异** | 单点：`VZ ex-CTU via BKK into KUL`；多始发×多目的：`FS from URC, YIN, CKG, XIY into ALA, NQZ, SCO`（每条都列全，换的是句式与切入角度） |
| 4. 价值点 | 比价 / 时效 / 清关伙伴 / 稳定舱位 / 小批量试单 | 一条只挑一个价值点展开 |
| 5. CTA 动作 | 发运价对比 / 确认用途 / 问月量 / 约 5 分钟电话 / 发口岸清单 | CTA 句式不能每条相同 |
| 6. emoji | 0 或 1 个，位置可变 | N≥4 时至少 2 条不放 emoji |
| 7. 篇幅 | 4–6 行长短交错 | 避免每条都 5 行同样长度 |
| 8. 句式 | 陈述 / 疑问 / 条件句 / 短句罗列 | `If...` / `Would...?` / `Quick note:` |

## 二、硬阈值（脚本会检查）

- 每条 `message` 必须含字面量 `{name}`；禁止 `[Name]`、`[Nombre]`、`{{name}}`、`{Name}`、`【名字】` 或本地语译法。
- 去掉 `{name}` 后，前 6 个词完全相同的文案不得超过 1 条 —— **每条开场都要不同**。
- 除固定署名 `Zeya | Cargo | CHIMON` 与固定西语自我介绍 `soy Zeya, de CHIMON (China, desde 2011)` 外，同一完整句子不得跨条重复。
- CTA 句式（倒数第二行的主干）相同的条数 ≤ 2。
- emoji ≤ 1 个/条；叹号 ≤ 1 个/条；无全大写单词（航司二字码、IATA 三字码、公司缩写除外）。
- 不含 URL、`www.`、`wa.me`；不含群发口吻词与无依据的紧急/限量词（见第三节）。
- N 条正文互不重复。
- **产品完整呈现**：多始发 × 多目的的产品矩阵，每条都必须完整列出全部始发与全部目的，不得每条只抽一个组合；差异化只来自表述角度，不来自拆分产品线（2026-12-21 用户明确纠正，见 SKILL.md 铁律）。
- 一条 3–4 行、80–180 字符（上限 220）；不写署名、不写 em dash（脚本硬拦）。

## 三、防封号清单

**不写进文案：**

- 任何链接：官网、wa.me、短链、图片链接。
- 群发口吻：`Dear all` / `Hi team` / `To whom it may concern` / `各位好` / `Mass outreach`。
- 无依据诱导：`act now` / `last chance` / `limited slots` / `best price guaranteed` / `cheapest in China`。名录里没有「包板/协议/旺季舱位保证」，不得写。
- 关键词堆砌：`air freight` 一条里出现超过 2 次；`reliable / professional / competitive` 连续堆叠。
- 全大写句子、连续叹号、每条都放同一个 emoji、每条都以同一句开头 —— WhatsApp 风控会看首句重复与批量痕迹。
- 把 `{name}` 原样群发出去：必须发送前替换。

**给用户的发送建议（不写进文案列）：** 首条不带链接；不同客户错开开场；短时间内不要群发完全相同的文本；对方未回复前不要连发第二条。

## 四、身份与署名（固定，不算同质化）

- 本人 **Zeya**，公司 **CHIMON**；**WhatsApp 文案不写任何署名/签名块**：禁 `Zeya | Cargo | CHIMON`、`Zeya / CHIMON`、`Best regards`、职位行、公司名行、分隔线；名字只在开头自我介绍出现一次。
- **不用破折号 / em dash**（`—`、`–`、`——`）。WhatsApp 里几乎没人这么打字；改用逗号、句号或换行分句。
- 西语开头固定 `soy Zeya, de CHIMON (China, desde 2011)`；英文/其他语言可写 `I'm Zeya from CHIMON` 或本地语对应句。
- 公司背景句英文 `Beijing, Tianjin, Shanghai and Shenzhen`；西语把 `and` 改为 `y`：`Beijing, Tianjin, Shanghai y Shenzhen`。四地全称保留，不缩写。
- 成立年份 2011 每条只出现一次；全用本地语时不要再用英文复述同一事实。

## 五、释义列写法

- **B 中文释义**：按文案逐句对应，保留语气；`{name}` 注明「客户姓名占位符，发送前由自动化工具替换」。
- **C 逐词释义**：每行 `词/短语 = 中文（语法或用法的简短说明）`；航司二字码、IATA 三字码给出全称与角色（承运人 / 中转点 / 目的口岸）。
- **D 语法详解**：4–6 条编号要点，覆盖句型、动词变位、介词、本地化口吻，以及一条「为什么不踩名录红线」。
- 即使「全用 X 语」，B/C/D 仍用中文。

## 六、正反例

**反例（不要这样）**：五条全部 `Hi {name}, this is Zeya from CHIMON...` 开头，CTA 都是 `Please let me know if interested.`，每条放 🙂 —— 首句和 CTA 完全同质，容易被判定群发。

**正例（这样错开）**：

1. `Hi {name}, I've just taken over the Malaysia lane.` → CTA：`Worth a quick rate check?`（无 emoji）
2. `Quick note, {name}. VZ ex-CTU via BKK into KUL is steady this month.` → CTA：`Shall I send the port list?`
3. `Hi {name}, hope you're well. We've been moving air cargo from China since 2011.` → CTA：`Can I ask your monthly volume? 🙂`
4. `{name} — if you're still buying ex-SZX, CZ has narrow-body service to KUL.` → CTA：`Want me to check a rate for you?`

四条开场、自我介绍切入、航线切入、CTA 全不同，emoji 只出现在一条。
