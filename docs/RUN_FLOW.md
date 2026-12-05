# 运行选项和队列流程

适用版本为 email-test 0.1.16。公司队列按公司去重，一家公司可以对应多条 Excel 记录。表格的「首行」是该公司在整表第一次出现的行。当前批次使用该公司在起始行范围内最早的 Excel 行。两者在有重复公司时可以不同。

## 选择怎么开始

```mermaid
flowchart TD
  UI["开始位置和启动按钮<br/>App.vue · run / startScope"] --> START{"点击哪个按钮？"}
  START -->|继续上次运行| RESUME["恢复上次队列、来源、稿件设置和已处理进度<br/>main.rs · resume_job → db.rs · resume_run"]
  START -->|按筛选继续| REM["候选是上次尚未结束的公司<br/>包含上次暂未纳入的公司<br/>main.rs · filter_remaining_job → db.rs · filter_remaining"]
  START -->|重新从指定 Excel 行开始| ROW["从所填 Excel 行到表尾<br/>校验行号 · App.vue / db.rs"]
  START -->|从整表开始| ALL["从整表取候选公司"]
  START -->|试跑 20 家| TRIAL["最多取 20 家<br/>指定行或整表使用所选范围与来源<br/>在续跑选项下点试跑，使用上次范围与来源"]
  ROW --> NEW["按范围重新建队列<br/>main.rs · run_job → db.rs · run_scope"]
  ALL --> NEW
  TRIAL --> NEW
  NEW --> OLD{"还有上次未完成的公司？"}
  OLD -->|有| CONFIRM{"确认替换队列？<br/>App.vue · confirmScope"}
  CONFIRM -->|取消| KEEP["保留上次队列"]
  CONFIRM -->|确认| SELECT["应用图 2 的筛选条件"]
  OLD -->|无| SELECT
  REM --> SELECT
  SELECT -->|无可处理公司| KEEP
  SELECT -->|有可处理公司| RUN["启动匹配后的队列<br/>db.rs · activate"]
  RESUME --> RUN
```

- 原样续跑只领取上次已经纳入、仍未完成的公司。只剩「暂未纳入」时，用「筛选上次剩余队列」。已经结束的项仍计入本轮已处理数。 [App.vue · 开始位置](D:/FF/email-test/src/App.vue:427) · [db.rs · resume_run](D:/FF/email-test/src-tauri/src/db.rs:915)
- 「重新从指定 Excel 行开始」即使填回同一个行号，也按新条件重新建队列。确认替换影响队列和本轮进度。草稿和轮次由独立的记录保存。 [db.rs · run_scope](D:/FF/email-test/src-tauri/src/db.rs:1001)
- 起始行只限定新范围的候选公司。队列首项是第一个纳入且未结束的公司。「正在查找」和「正在生成」显示实际领取的队列行号。 [App.vue · 本轮进度](D:/FF/email-test/src/App.vue:416)

## 来源、已有稿件和手动跳过

```mermaid
flowchart TD
  C["开始范围内的一家公司<br/>剩余队列：仅未完成项<br/>新范围：指定行以后或整表"] --> SK{"手动标记跳过？<br/>db.rs · set_companies_skipped"}
  SK -->|是| OMIT["从处理队列和待重生成队列移除<br/>取消在途处理 · 导出时该公司稿件留空"]
  SK -->|否| SOURCE{"公司来源选项<br/>db.rs · filter_remaining / run_scope"}
  SOURCE -->|全部来源| DRAFT{"已有稿件选项"}
  SOURCE -->|包含 JC| JC{"公司是否含 JC？<br/>JC / JC,WCA"}
  SOURCE -->|包含 WCA| WCA{"公司是否含 WCA？<br/>WCA / JC,WCA"}
  JC -->|是| DRAFT
  WCA -->|是| DRAFT
  JC -->|否| OUT["剩余队列：暂未纳入，可换条件再处理<br/>新范围：排除在本次队列之外"]
  WCA -->|否| OUT
  DRAFT -->|跳过| COMPLETE{"正文和标题都已保存？"}
  DRAFT -->|重新生成| IN["纳入公司<br/>有旧稿则新稿成功后替换"]
  COMPLETE -->|是| OUT
  COMPLETE -->|否| MODE{"处理方式"}
  MODE -->|筛选剩余队列| IN
  MODE -->|正式建新队列| FULL["待处理、待生成、未查到及符合条件的待复核可入队<br/>导入稿件冲突且缺资料的公司留待人工确认"]
  MODE -->|试跑| SAMPLE["取前 20 家符合条件的公司<br/>待查找、待生成或已有资料的待复核"]
  FULL --> IN
  SAMPLE --> IN
```

- 双来源公司在「包含 JC」和「包含 WCA」中都可入队。需要打开网页时使用所选网站。选择「全部来源」时，按公司保存的来源顺序查询，双来源通常先 JC 后 WCA。已有公司资料可用于生成。 [db.rs · search](D:/FF/email-test/src-tauri/src/db.rs:1446) · [workbook.rs · sources](D:/FF/email-test/src-tauri/src/workbook.rs:46)
- 「重新生成」也会处理范围内未出稿的公司。筛选剩余队列时，该选项只纳入尚未结束的公司中的已有稿件。试跑采用「跳过」并沿用来源，筛选剩余队列的入口只提供正式继续。 [App.vue · 运行按钮](D:/FF/email-test/src/App.vue:473) · [db.rs · 建队 SQL](D:/FF/email-test/src-tauri/src/db.rs:1037)
- 「取消跳过」解除公司标记。要处理先前已移出的公司，可重新从指定行或整表建队列，也可将公司单独加入重生成。 [App.vue · markSelectedCompanies](D:/FF/email-test/src/App.vue:102) · [db.rs · set_companies_skipped](D:/FF/email-test/src-tauri/src/db.rs:1274)

## 查找、生成与停止

```mermaid
flowchart TD
  Q["领取未结束、未暂缓、未手动跳过的队列项<br/>db.rs · WINDOW / active_run_work"] --> P{"公司资料已就绪？"}
  P -->|是| G["待生成 → 生成中<br/>db.rs · take_generation<br/>main.rs · process → model.rs · draft"]
  P -->|需要查找| W["待查找 → 搜索中<br/>db.rs · search → bridge.rs · message<br/>extension/worker.js · process"]
  W -->|核对到资料| G
  W -->|无匹配或待核对，有下一允许来源| W
  W -->|无匹配或待核对，无后备来源| F["记为未查到或待复核<br/>有旧稿的公司可保留原稿<br/>db.rs · found / complete"]
  W -->|登录、限流或连续技术异常达到阈值| PAUSE["取消尚未完成的处理，保留队列<br/>未找到资料 → 待查找<br/>已有资料 → 待生成<br/>db.rs · interrupt_run"]
  G -->|生成成功| OK["保存正文、标题与当前轮结果<br/>db.rs · finish_generation / complete"]
  G -->|生成失败，可继续其他公司| F2["记失败，若有旧稿则保留<br/>db.rs · finish_generation / complete"]
  G -->|模型错误需要暂停| PAUSE
  Q -->|点暂停或结束运行| PAUSE
  PAUSE --> CANCEL["旧回调失效，关闭本轮查找标签<br/>bridge.rs · message / extension/worker.js · cancel"]
  OK --> NEXT{"还有未完成且已纳入的公司？<br/>db.rs · refresh"}
  F --> NEXT
  F2 --> NEXT
  NEXT -->|有| Q
  NEXT -->|无，尚有暂未纳入项| WAIT["显示已暂停，可筛选上次剩余队列"]
  NEXT -->|无| DONE["当前范围结束<br/>符合条件的等待项可接续重生成"]
```

- 并发选项为 1–5 家，合计查找与生成的在处理公司。Chrome 同时只查一家。显示「待生成」时公司资料已经保存，程序尚未领取生成任务。 [db.rs · WINDOW](D:/FF/email-test/src-tauri/src/db.rs:1432) · [db.rs · COMPANY_FIELDS](D:/FF/email-test/src-tauri/src/db.rs:697)
- 「异常暂停」开启时按网站统计连续技术异常，默认连续 3 家。关闭该功能后，站点明确要求登录、验证或限制访问时仍会暂停。 [db.rs · found](D:/FF/email-test/src-tauri/src/db.rs:1541) · [extension/lookup.js · pageGate](D:/FF/email-test/extension/lookup.js:236)
- 点「暂停」显示已暂停，点「结束运行」显示已结束。两者都停止领取并取消尚未完成的工作，保留已完成结果。Chrome 在收到取消回执后关闭自动查找标签。 [db.rs · interrupt](D:/FF/email-test/src-tauri/src/db.rs:801) · [bridge.rs · message](D:/FF/email-test/src-tauri/src/bridge.rs:117)

## 单独的重跑和重生成入口

| 入口 | 处理范围和后续行为 | 后端 |
| --- | --- | --- |
| 重新查询失败项 | 将缺资料的未查到、可重查的待复核公司设置为待查找。若有重置项，会清除旧批次，之后选开始位置和来源再运行。 | [retry_lookups](D:/FF/email-test/src-tauri/src/db.rs:825) |
| 重跑待复核并继续 | 重建批次，先跑整表中可重跑且无完整稿件的待复核公司，再跑原起始范围里的待查找和待生成公司。该入口使用全部来源。 | [retry_review_and_continue](D:/FF/email-test/src-tauri/src/db.rs:1086) |
| 单家公司重新排队 | 变更该公司的待处理状态。若公司已在上次批次中结束，可用新范围将它重新纳入。 | [retry](D:/FF/email-test/src-tauri/src/db.rs:1334) |
| 补录公司资料 | 校验并保存公司资料，状态变为待生成。 | [manual](D:/FF/email-test/src-tauri/src/db.rs:1347) |
| 重新生成这家公司、重新生成选中项 | 放入重生成队列。空闲且无剩余项时可立即启动。普通的全部来源批次处理完后可接着启动，试跑、单来源批次或仅重跑失败结束后可手动启动排队项。 | [enqueue_regeneration](D:/FF/email-test/src-tauri/src/db.rs:1211) · [refresh](D:/FF/email-test/src-tauri/src/db.rs:734) |
| 运行排队项、先运行排队项 | 执行排队的公司，使用全部来源。先运行排队项会替换上次的普通运行队列。 | [run_queued](D:/FF/email-test/src-tauri/src/db.rs:1249) |
| 全部重新生成本轮 | 整表范围，全部来源，同一轮保存新稿。 | [run_round](D:/FF/email-test/src-tauri/src/db.rs:1139) |
| 全部重新生成本轮失败的 | 只选当前轮记录为失败的公司，使用全部来源。 | [run_round](D:/FF/email-test/src-tauri/src/db.rs:1139) |
| 全部重新生成下一轮 | 新开轮次并用整表范围、全部来源建队。较早的稿件可从历史轮次查看。 | [rounds.rs · start_next](D:/FF/email-test/src-tauri/src/db/rounds.rs:231) |

这几个独立入口也排除手动跳过的公司。「全部公司／待处理／已生成／未查到／待复核／已跳过」、公司名搜索和翻页只改变当前看到的列表。实际建队列用开始位置、来源、已有稿件设置或所点重跑入口。 [App.vue · 列表和工具栏](D:/FF/email-test/src/App.vue:492) · [db.rs · detail_round](D:/FF/email-test/src-tauri/src/db.rs:596)
