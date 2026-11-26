# CHIMON 开发信工作台 · 新开发者手册

这个项目把 Excel 里的客户行归并成公司，从 JCtrans / WCA 查找公司资料，结合 CHIMON 的参考资料生成英文开发信，最后将正文和标题回填到一份新的 Excel。它是 Windows 单机应用，每位用户使用自己的 Excel、Chrome 登录和模型 API Key。

## 先把应用跑起来

在 PowerShell 中运行：

```powershell
Set-Location -LiteralPath 'D:\FF\email'
npm.cmd run tauri -- dev
```

Tauri 会同时启动 Vite 和 Rust 桌面端。单独运行 `npm.cmd run dev` 只显示页面，不能调用读取 Excel、数据库和模型的 Tauri 命令。源码或 Chrome 桥接有更新时，退出旧工作台，在开发版点「准备 Chrome 扩展」；到 Chrome 扩展页重新加载现有 CHIMON 扩展，再点「连接工作台」。模型 Key 在工作台设置里填写，Windows 凭据管理器保管。开发迭代用上述命令，NSIS 在验收后单独构建。

## 先认清三条路径

```mermaid
flowchart LR
  Excel[原始或已回填的 Excel] --> WB[workbook.rs 读取和另存]
  UI[App.vue 工作台] -->|Tauri invoke| Rust[main.rs 命令和写信调度]
  Rust --> DB[(db.rs / SQLite)]
  WB <--> DB
  DB <--> Bridge[bridge.rs 本机连接]
  Bridge <-->|Chrome Native Messaging| Chrome[worker.js / lookup.js]
  Chrome --> Sites[登录后的 JCtrans / WCA]
  Rust <-->|生成草稿| Model[model.rs / 模型网关]
  WB --> Output[带两列开发信的 Excel]
```

| 先读哪个文件 | 负责什么 | 建议跟踪的入口 |
| --- | --- | --- |
| [src/main.ts](../src/main.ts) 和 [src/App.vue](../src/App.vue) | 挂载 Vue、选择工作簿、筛选与分页、触发任务、显示状态 | `refresh`、`create`、`run`、`enqueueCompanies`、`download` |
| [src/style.css](../src/style.css) | 深色主题、按钮、工具栏、分页和详情抽屉 | `.btn`、`.toolbar-field`、`.company-paging` |
| [src-tauri/src/main.rs](../src-tauri/src/main.rs) | Tauri 命令、模型任务调度、应用启动与 Chrome 本机进程入口 | `main`、`run_job`、`enqueue_regeneration`、`process` |
| [src-tauri/src/db.rs](../src-tauri/src/db.rs) | 数据表、队列、状态转换、重启恢复、导出结果选择 | `initialize`、`run`、`search`、`found`、`take_generation`、`finish_generation`、`refresh` |
| [src-tauri/src/workbook.rs](../src-tauri/src/workbook.rs) | Excel 列映射、数据预览、读取表格、保留工作簿结构并回填 | `preview`、`read`、`export` |
| [src-tauri/src/bridge.rs](../src-tauri/src/bridge.rs) 和 [extension/worker.js](../extension/worker.js) | 给 Chrome 注册本机连接程序；轮询查找任务、续租、回报结果、关闭临时页 | `install`、`message`、`serve`、`process` |
| [extension/lookup.js](../extension/lookup.js) | 提交网页搜索表单、读取候选和详情、判断同名匹配或网页拦截 | `searchTerms`、`choose`、`profilePage`、`verifyProfile` |
| [src-tauri/src/model.rs](../src-tauri/src/model.rs) 和 [resources](../resources) | 模型配置、内置模板和航线、提示词、结构化响应和质量检查 | `draft`、`DRAFT_RULES`、`strip_signature`、`validate_modules` |

## 1. 导入 Excel：一家公司和多条原始行是两回事

前端先调用 `inspect` 读工作表名称，随后用 `inspect_columns` 按选定工作表和列映射预览。非洲预设为 B 列公司、N 列来源，会员号和公司网站是辅助识别信息。自定义模式可改列和表头行。确认后，`import_file` 读取选定的邮件模板、自营航线文件或内置版本，把它们与工作簿一同交给 `db::import`。

导入将原表复制到本机快照，按规范化后的公司名归并。同一家公司如果有三条邮箱，SQLite 中是一条 `companies` 和三条 `rows`。重复导入同一份工作簿、工作表、列设置和参考资料会复用任务。原表已含完整正文和标题时可以沿用；同公司存在不同完整稿则待复核。

| 表 | 一行代表什么 |
| --- | --- |
| `jobs` | 一份导入任务，包括快照、参考资料、列配置和本轮进度 |
| `companies` | 一家公司，包括已有正文、标题、来源、已核实资料与当前状态 |
| `rows` | 原表的一条 Excel 行和对应公司 |
| `run_items` | 当前批次中一家公司，保存顺序及是否处理完 |
| `regeneration_queue` | 明确勾选、尚未提升到当前批次的公司 |
| `queue_settings` | 此电脑的并发上限 |

## 2. 启动、试跑和起始行

Vue 的 `run()` 调用 Rust 的 `run_job`。后端验证已保存 Key，再在一次 SQLite 事务中选出公司，写入 `run_items`。普通运行跳过已有完整正文和标题的公司；已经找到资料但生成失败的公司可直接重写。明确未找到的公司需要主动重新查询，避免每次续跑反复查同一条。

起始行指的是 Excel 原始行号，和公司页面的页码无关。如果同一家同时出现于 Excel 第 4 行和第 9 行，从第 8 行起跑时，它会按第 9 行入队，成功后两条原始行共享结果。

试跑在建队时最多放入 **20 家不同的公司**。某家公司查到资料但尚未写完、换站补查，或遇登录暂停，都不增加本轮已处理数。生成成功、两站查完没有匹配，或者最终待复核，各算这家公司处理完一次。「继续试跑」恢复原批次。到 20/20 时，后台停止领取任务；待重生成的公司仍在等待，用户可以手动点「运行排队项」。

## 3. 并发和查资料

并发默认 1，允许 1–5。SQLite 先查看当前批次前 N 家尚未完成的公司，再核对已占用名额；搜网页或写邮件都占一个名额。设置为 3 时，可以是一家查网页、两家写信，也可以是三家都用已有资料写信。调低时，已经开始的任务可以完成，新任务等到空出名额再领取。两种领取动作都在事务内检查、写入状态和租约，避免重复分配。

Chrome 每次领取一家公司，最多复用一个名录页和一个详情页。按来源先 JC 后 WCA；前一个站点未确认、有未读取的风险提示或无结果时，使用任务允许的另一个站点。扩展先填网页表单并等结果；WCA 表单未提交或提交后未读到结果时，使用同一个 Chrome 用户打开带联盟筛选的名录结果 URL。WCA 明确显示 Members not found 时按空结果处理；名录指向 ELITE 的详情可在相同流程中读取。同一站连续三家公司始终遇到技术异常时暂停，登录、验证码和访问限制则当场暂停。

公司名查询无法确定时先试表内会员号，再试去后缀或保留关键词。多个近似候选通过详情中的邮箱/电话逐个核对，模糊搜索也可用会员号或官网核对；多家都有相同证据时保留待复核。联系方式按表头从已保存的 Excel 快照读取，经本机连接供扩展核对，不写进公司资料和模型输入。JC 非会员或风险页如有可核实的公司身份及简介或服务，可进入生成；工作台保留风险提示，空警告不作为公司事实。

扩展经 `bridge.rs` 连接同一个 SQLite。Tauri 程序同时有桌面和本机桥接两种入口；桥接模式接收和发送带长度前缀的 JSON。版本不对或本机桥接没更新时，去实际使用的工作台重新准备扩展。SQLite 内部的运行状态 `guarded_running` 也使旧版桥接不会误领新批次。

## 4. 写邮件、重生成和数据保护

`main.rs::process` 领取资料可用的公司，每家公司调用 `model::draft`。提示词结合收件公司资料、模板、自营航司和真实航线；检查开头发件人介绍、分支、合作商家、官网以及询价所需信息。末尾只留询价邀请，常见落款在保存前去除。未通过检查可要求模型修正一次。应用只生成草稿，没有发送邮件的步骤。

单家公司详情和跨页勾选使用同一条重新生成队列。空闲时提交会直接启动；普通批次或当前重生成批次还没结束时，等当前批次完成再启动下一批。普通批次暂停或结束后，可点「先运行排队项」。之后点「继续处理」，系统按原起始行重新选取未完成的普通项。等待项按提交顺序排列，同一批勾选按原表行号排序，重复提交不会产生重复的等待项。整表重新生成会覆盖等待范围，因为每家公司本就包含在整表批次中。

重新生成时仍可看见和导出旧稿，两列会在新稿通过检查后在同一事务里更新。查不到资料或模型未能生成合格稿件时，旧稿仍保留。手动补录资料把公司置为待生成，不会直接启动模型。

「重跑待复核并继续」由 `retry_review_and_continue` 建立两段队列：先重跑没有完整稿件的待复核项（有资料则直接写，没资料则重新查），再处理原起始行范围内的待查或待生成项。两段之间有领取限制，即使有空闲并发名额也等待前段结束。导入稿件存在冲突的公司由用户单独决定。

## 5. 暂停、结束、重启与导出

- **暂停**：停止领取新公司。已经开始的查找或生成可以正常回写。继续时从当前批次剩余项开始。
- **结束运行**：取消当前未保存的尝试，保留已经写入 SQLite 的结果和待办队列。每次领取都增加 `revision`，取消也会改变它；延迟返回的旧结果因此不会覆盖新状态。租约到期则允许重新领取。
- **重启**：`recover()` 把运行中的批次置为暂停，把中断的工作退回待查或待生成，保留已完成项及等待重生成的队列。
- **导出**：`export_job` 按 `rows` 找到对应公司正文和标题，用快照另存 Excel。已有输出列时更新这两列，没有就追加；源文件保留。有多条邮箱行的一家公司会把结果写到每条对应行。

## 6. 列表如何工作，遇到问题去哪里查

筛选、搜索、页码和每页条数传给 `job_detail`，数据库用相同的条件计算总数和当前页；数据变化导致当前页超过末页时，自动回到可用的最后一页。勾选用公司 ID 保存，换页和筛选不丢选择，切换工作簿清空界面选择。提交起，待重生成项保存到数据库。列表和详情约每 1.8 秒更新一次；详情单独查询，所以公司离开当前筛选后仍能看到最新状态。

如果运行停住，先看工作台本轮进度和暂停原因：网页待登录或待扩展连接查桥接与网页；资料已就绪但模型没出稿，看模型 Key、连接或公司详情里的验证错误；有旧稿的重生成失败，可以在详情看到「已保留原稿」。开发复现时从界面的点击入口跟到对应 Tauri 命令，然后看数据库是否领取了预期 `run_items`，比先改前端状态更容易定位问题。

常用验证命令：

```powershell
npm.cmd run build
npm.cmd test
$env:CHIMON_TEST_XLSX='D:\FF\非洲\非洲客户去重.xlsx'
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

前端构建检查 Vue 类型和资源；Node 测试模拟扩展连接、候选匹配、风险提示和标签页清理。Rust 测试覆盖列映射、起始行、旧稿保护、续跑、20 家硬上限和批量队列。设置样表路径时还会跑真实格式的导入和导出回归。这些测试使用临时目录和模拟结果，不访问已登录的 Chrome 或付费模型。
