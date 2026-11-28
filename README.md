# CHIMON 开发信工作台

Windows 单机版。Tauri 2、Vue 3、Rust、SQLite。各人用自己的 Excel、Chrome 登录和模型 Key。任务与工作簿底稿保存在当前 Windows 用户的本地目录。自动查资料与写信需要联网访问 JCtrans、WCA 和模型网关。无需内网服务器，也无需另装 SQLite、PostgreSQL、Docker 或 Python。

## 本机怎么启动

| 使用场景 | 启动方式 |
| --- | --- |
| 你在已有源码的电脑上日常使用 | 双击 `D:\FF\email\src-tauri\target\release\chimon-outreach.exe`，无需先安装。 |
| 你要修改源码并看效果 | 退出当前运行的工作台，在 `D:\FF\email` 运行 `npm.cmd run tauri -- dev`。首次或 `package-lock.json` 变动时先运行 `npm.cmd ci`。Tauri 会自己启动 Vite 并打开桌面窗口；单独运行 `npm.cmd run dev` 只能预览网页界面。 |
| 同事首次安装 | 运行 `D:\FF\email\releases\Chimon-Outreach-0.1.13-x64-setup.exe` 的分发副本，从开始菜单打开 Chimon Outreach。无需源码或开发工具。 |

同一 Windows 用户的开发版、直接运行版和安装版共用任务目录与 Key，同一时刻只能开一个桌面实例。切换版本或移动 EXE 后，请在实际使用的版本点一次「准备 Chrome 扩展」，更新 Chrome 本地连接指向的程序路径。

本机改动优先用开发模式验证。只需要一个 PowerShell 窗口，Tauri 会负责启动前端和 Rust 桌面程序。源码有更新时，旧的 `target\release` EXE 仍然是原来的版本。

```powershell
Set-Location -LiteralPath 'D:\FF\email'
npm.cmd run tauri -- dev
```

从旧 EXE 切换时先断开 Chrome 扩展、关闭旧窗口。开发窗口打开后，点「连接与设置 → 准备 Chrome 扩展」，打开 `chrome://extensions`，在已加载的 CHIMON 扩展卡片点「重新加载」，然后点扩展菜单里的「连接工作台」。目录和扩展 ID 不变，无需卸载或重新选目录。开发过程中仅修改前端时不用重新加载扩展；修改后台队列或扩展代码后，需要再次准备、重新加载并连接。当前版本需要 Chrome 扩展 0.1.13。

如果旧开发版曾报 `failed to remove file ...chimon-outreach.exe`，先在 CHIMON 扩展菜单点「断开」，确认旧工作台已退出，再运行开发命令。新开发版点「准备 Chrome 扩展」后，Chrome 会从本地数据目录运行独立的连接程序，避免锁住 Cargo 编译的 EXE。每个开发版本使用独立的连接程序副本，准备扩展时可以更新到新版本，即使旧程序仍在运行。重新加载扩展并连接后，Chrome 会启动新的连接程序。

## 首次配置和处理 Excel

1. 打开「连接与设置」，填入自己的模型网关 API Key，点击「保存 Key」和「测试连接」。程序固定使用 `https://api.liu-dada.com/v1`、Responses API、`gpt-6.1-sol`、`xhigh`。
2. 点「准备 Chrome 扩展」。程序会把内置扩展释放到 `%LOCALAPPDATA%\ChimonOutreach\chrome-extension` 并打开该目录。在 Chrome 地址栏输入 `chrome://extensions`，打开开发者模式，点「加载已解压的扩展」，选中这个目录。所选目录须直接包含 `manifest.json`，正确路径只含一层 `chrome-extension`。已经有 CHIMON 扩展卡片时，用卡片上的「重新加载」，不用再点「加载已解压的扩展」。完成后在扩展菜单确认版本和连接状态。
3. 在加载该扩展的 Chrome 用户中登录 JCtrans 和 WCA，再在扩展菜单点「连接工作台」。绿色状态表示工作台与扩展已连接。每位同事自行操作，你无需逐人授权。若公司 Chrome 策略禁止加载解压扩展，由管理这些设备的公司 IT 放行或安排正式分发；当前包没有上架 Chrome 网上应用店。
4. 导入 `.xlsx` 并选择工作表。可用「非洲客户表」预设（B 列公司名、N 列来源），也可自选公司名称、搜索来源、会员号、公司网站和表头行。检查预览后导入。邮件模板和自营航线可使用内置资料，也可选择 DOCX、UTF-8 TXT。
5. 先「试跑 20 家」，查看正文、标题、来源和待复核项，再「继续处理」。可随时暂停或导出 Excel。只导入、查看进度或导出已有草稿，无需连接扩展。程序只生成草稿并回填 Excel。

Key 存在 **Windows 凭据管理器 → Windows 凭据 → 普通凭据**，条目名为 `sub2api_openai.Chimon Outreach`。工作台通过 Windows 接口按条目存取，没有项目内的 Key 文件。新电脑或新的 Windows 用户在设置里重新填写。

## 任务、断点和结果

- 按所选公司列归并，合并同公司各行的来源。非洲客户表预设使用 B 列公司名、N 列来源。只有 JC 或 WCA 时查指定站；双来源或无标记时先 JC 后 WCA；找到一处可靠匹配即停。
- JC 和 WCA 先按公司名走站内表单，再用表内会员号或关键词补查。WCA 搜索沿用网页默认设置，不操作联盟筛选。点击搜索失败或提交后未读到结果时，可用同一份网页表单条件重试；同时支持读取 WCA 名录指向的 ELITE 详情。
- 同公司共享正文和标题，按原行序回填。无匹配留空；同名、网页异常和资料不完整保留为待复核，可打开公司详情手动补录网页上的公司简介和服务范围。
- 关闭工作台会暂停任务，浏览器停止查找并回收扩展开的临时页。已保存的草稿保留，重开后可继续。关闭扩展的小菜单或最小化工作台不影响运行。
- 「暂停」停止领取下一家公司，当前正在处理的可以保存结果。「结束运行」取消尚未保存的处理，保留已完成的稿件，下次仍能继续。试跑后如需重查，先点「重新查询失败项」，再点「试跑 20 家」，无需重新导入 Excel。
- 有多个候选时逐个打开详情，对照原 Excel 的邮箱和电话；模糊候选也可以用相同会员号或官网核对。JC 风险提示页仍有可核实的公司简介或服务时会生成，并在详情标注风险。每家最多使用一个名录页和一个详情页，处理完关闭。登录、验证码和访问限制会明确暂停。
- 「继续处理」领取剩余公司；已生成的邮件保留。已核实资料但上次邮件未通过校验的公司，直接用已存公司资料再生成。
- 新生成的开发信会按模板检查发件人、中国分支、客户 SINOPEC / TEBA / CRRC、官网、相关自营航司和询价邀请。个性化段落、航线选择和行文可按公司调整。
- 整表进度按公司统计，包括已生成、未查到和待复核；本轮进度显示本次范围、已尝试家数和未出新稿家数。
- 「起始 Excel 行」按原表的实际行号筛选。留空时范围为整表；暂停或退出后续跑保留范围。同名公司只生成一次，即使它也出现在起始行之前，仍按公司回填所有相同行。
- 并发可选 1–5 家，网页查找与模型生成共用名额，Chrome 每次仍只查一家。列表支持每页 10 / 25 / 50 / 100 家与直接跳页。
- 「重跑待复核并继续」先尝试没有完整稿的待复核公司，再接原范围内的待处理公司。
- 工作台的「异常暂停」可开关网页查询暂停保护，并设置同一站连续异常多少家后触发（1–999，默认开启且为 3 家）。设置保存在本机，运行中也可更改并重新计数。关闭后，普通查询错误仍按备用来源和待复核流程处理；登录、验证码及访问限制仍会暂停。已暂停的任务需手动继续。
- 可跨页勾选多家公司重新生成。继续试跑保留原批次，到 20 家即停，已排队重生成可手动启动。
- 「全部重新生成本轮」从整表第一家公司开始；公司详情里的「重新生成这家公司」只处理这一家。已有可用资料就复用，没资料再查 JC/WCA。旧稿可继续查看或导出，直到新正文与标题通过校验并一起保存。
- 新稿保留开头自我介绍、模板必备模块及相关航线，以询价邀请收尾，去掉 Best regards 等署名落款。
- 正文、标题一起写入 SQLite。中断后重开同一任务点继续，已完成和明确未找到的公司不重做；上次查到的资料可接着用于生成。重复导入相同原表、工作表、列设置及参考资料会打开现有任务。
- 单独带来上次导出的 Excel 时，可重新导入来复用已完整填写的正文和标题。同公司已有多组不同正文和标题时进入待复核。这个方式不会恢复查到的资料或完整队列状态。
- 导出会另存新工作簿，保留源表。由你另存的导出文件建议单独备份。

## 模板、写信规则与多轮开发信

任务页的「预览 / 更换模板」可选择自己的 DOCX，并查看提取正文。「写信规则」可自定义发件人、公司和分支介绍、航线偏好、合作客户、官网、询价信息及署名。各模块可取消必写，留空署名则不添加。第一次开跑前，保存的配置用于本轮；开跑后本轮配置固定，后续保存的修改用于下一轮。模型提示和输出校验都使用本轮配置。

- **全部重新生成本轮**：处理全部公司，通过校验的新稿替换该公司的本轮稿；失败保留本轮原稿并记录原因。
- **全部重新生成本轮失败的**：只排入该轮上次失败的公司，包括未查到和待复核。未处理的公司可用「继续处理」。
- **全部重新生成下一轮**：增加 V2、V3 等轮号，并允许填写名称和本轮补充要求。旧轮稿件保留。程序参考这家公司已有的稿件，要求换切入点和标题，检测到重复正文或标题时会补试一次。

「查看轮次」只改变正在看的列表。公司详情可查看、复制和删除单版历史稿，或清空该公司的历史稿。「历史管理」可删除单轮或清空本任务全部历史轮；当前轮保留，删除后不复用编号。导出可选指定轮次，缺稿两列留空；也可导出每家公司的最新可用稿，可能来自不同轮。原 Excel 和两列结构保留。

SQLite 中，writing_settings 保存任务当前轮号和待用配置，draft_rounds 保存各轮的模板、规则和补充要求，company_drafts 按任务、轮号、公司保存标题、正文、状态及失败原因；companies 仍存当前队列进度和当前稿。升级时现有稿件归入 V1。历史资料随 jobs.sqlite3 一起备份。

## 备份和恢复

SQLite 随程序编译，无需安装数据库软件或启动数据库服务。按 `Win + R` 输入 `%LOCALAPPDATA%\ChimonOutreach` 可打开数据目录，它和安装目录是两个位置。

| 备份内容 | 用途 |
| --- | --- |
| `jobs.sqlite3` | 保存任务、导入时的参考资料、公司与 Excel 行的对应关系、已查资料、生成的正文标题及断点。 |
| `workbooks\` | 保存导入时的原工作簿快照，导出时用来保留工作簿的原有结构。没有这个目录，任务还可能看得见，但无法导出。 |
| `jobs.sqlite3-wal`，如退出后仍存在 | 和同一份 `jobs.sqlite3` 一起备份及恢复；可能含有尚未合入主文件的已提交记录。`jobs.sqlite3-shm` 会由程序重新建立。 |

1. **原电脑**：暂停任务，在 Chrome 扩展菜单点「断开连接」，退出桌面工作台。将上表中的文件与文件夹复制到同一个备份目录。
2. **目标电脑**：安装 **0.1.1 或更新版**。如果这台电脑已经有任务，关闭工作台并断开扩展，先把目标原有的 `%LOCALAPPDATA%\ChimonOutreach` 文件夹改名留存，例如 `ChimonOutreach-before-restore`。恢复时使用空目录，避免旧数据库或日志与备份混在一起；恢复不会合并两份任务。
3. 按 `Win + R` 输入 `%LOCALAPPDATA%`。创建或打开 `ChimonOutreach`，把备份内容直接粘贴进去。最后应是 `%LOCALAPPDATA%\ChimonOutreach\jobs.sqlite3` 和 `%LOCALAPPDATA%\ChimonOutreach\workbooks\`，中间不要再套一层 `ChimonOutreach`。
4. 用新版打开旧任务，试导出一次即可检查备份。要继续查资料和生成时，在目标电脑重新填 Key、准备扩展并登录站点。`chrome-extension`、`chrome-host.json`、`desktop.lock` 无需从老电脑复制。

0.1.0 曾把旧电脑上的完整路径写入任务。0.1.1 改为从当前电脑的数据目录读取工作簿，并兼容 0.1.0 的旧任务库。因此换电脑或 Windows 用户后也可以按上述方式继续和导出。

## 开发和打包命令

有更新时，先提供开发模式的本机启动与复测步骤。等用户在本机确认跑通并明确要求后再构建安装包。

在 `D:\FF\email` 下运行。构建环境需要 Node.js、Rust MSVC、Windows SDK、Visual Studio C++ Build Tools 与 WebView2 Runtime。普通用户运行时通常由 Windows 提供 WebView2；无需 Node.js 或 Rust。

| 命令 | 用途 |
| --- | --- |
| `npm.cmd ci` | 严格按 `package-lock.json` 安装前端依赖和 Tauri CLI，会重建 `node_modules`。 |
| `npm.cmd test` | 在 Node 中离线测试 Chrome 扩展的公司匹配和搜索链接，不需要登录真实站点。 |
| `cargo test --locked --manifest-path src-tauri/Cargo.toml` | 按 Rust 锁文件编译并运行后端测试。当前样表回归只有设置 `CHIMON_TEST_XLSX` 才会实际执行。 |
| `npm.cmd run tauri -- build --bundles nsis` | 编译 Vue 前端和 Rust 程序，生成可分发的 Windows NSIS 安装包。`--` 把后面的选项传给 Tauri。 |

例如，本机要运行非洲样表的 Excel 导入、断点、恢复和导出回归：

```powershell
Set-Location -LiteralPath 'D:\FF\email'
$env:CHIMON_TEST_XLSX = 'D:\FF\非洲\非洲客户去重.xlsx'
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

安装包生成在 `src-tauri\target\release\bundle\nsis`，整理给同事的副本放在 `releases\`。当前安装包未签名，公司推广时可使用公司代码签名证书。正式分发 Chrome 扩展时，要让扩展 ID 与本机连接允许的 ID 一致。

## 代码怎么读

新开发者可从 [开发者手册](docs/DEVELOPER_GUIDE.md) 开始，按导入、队列、Chrome、模型和导出的顺序跟着入口读。

推荐顺着一条真实操作读：**导入 Excel → 按公司排队 → Chrome 查简介和服务 → 调模型 → SQLite 存草稿 → 回填 Excel**。

| 位置 | 职责与入口 |
| --- | --- |
| [`src/main.ts`](src/main.ts)、[`src/App.vue`](src/App.vue)、[`src/style.css`](src/style.css) | Vue 入口、窗口及交互、深色主题。`App.vue` 用 `invoke()` 调用 Rust；`pick()` 选文件，`create()` 导入，`run()` 启动任务，`download()` 导出。 |
| [`src-tauri/src/main.rs`](src-tauri/src/main.rs) | Tauri 注册桌面命令，管理单实例与后台生成循环。`import_file()` 读取内置或自选模板和航线，再交给数据库模块；`process()` 从队列取已查到资料的公司，调用模型并保存。Chrome 连接进来时，同一个 EXE 也可只处理本地消息。 |
| [`src-tauri/src/db.rs`](src-tauri/src/db.rs) | 按公司分组和管理队列。`jobs` 表存任务，`companies` 存公司状态、资料及草稿，`rows` 关联原行。`search()` 选下一家和站点，`found()` 接收查询结果，`recover()` 恢复被中断的状态，`export()` 按原行映射准备回填。工作租约与版本号避免迟到的查询结果覆盖新的任务状态。 |
| [`src-tauri/src/workbook.rs`](src-tauri/src/workbook.rs) | 用 Calamine 读 `.xlsx` 的 B 列、N 列和已有草稿列。导出时基于快照改目标工作表及相关表格范围，把正文和标题当文本写进去，保留原行序及其他工作表。 |
| [`src-tauri/src/model.rs`](src-tauri/src/model.rs) | 保存和读取 Key，组装公司简介、服务范围、模板、航线和标题参考，调用模型后校验返回的正文与标题。 |
| [`src-tauri/src/bridge.rs`](src-tauri/src/bridge.rs) | 「准备 Chrome 扩展」把扩展写到本地并为当前 Windows 用户注册 Native Messaging 本地连接。扩展通过 Chrome 给本机程序领任务、交回资料，不经过内网服务器。 |
| [`extension/manifest.json`](extension/manifest.json)、[`extension/worker.js`](extension/worker.js)、[`extension/lookup.js`](extension/lookup.js)、`extension/popup.*` | 扩展清单和权限、浏览器后台调度、匹配公司和提取详情、连接状态与控制按钮。应用的 JC/WCA 会话由 Chrome 自己维护。 |
| [`resources/`](resources/) | 内置 `template.docx` 邮件参考、`routes.txt` 自营航线、`subjects.txt` 标题示例。 |
| [`tests/browser.test.mjs`](tests/browser.test.mjs)、[`src-tauri/tauri.conf.json`](src-tauri/tauri.conf.json)、[`src-tauri/capabilities/main.json`](src-tauri/capabilities/main.json) | 扩展离线测试、窗口与 NSIS 打包配置、窗口可调用的 Tauri 权限。`package.json`、`Cargo.toml` 和对应锁文件管理依赖。 |

## 和旧 JC 采集工具的区别

`D:\FF\email` 是开发信桌面程序。`D:\FF\JC` 是独立的 JCtrans 采集项目，两套代码、进度和 Chrome 扩展各自独立。

- 在你的电脑上，旧项目优先双击 `D:\FF\JC\portable\开始使用.cmd`。菜单选 **3** 检查环境，选 **1** 小批测试。顶层「测试两家公司.cmd」「采集全部公司.cmd」也会进入 `portable\bootstrap.ps1`，分别启动测试和正式采集。
- 启动器准备 `portable\.runtime\` 里的独立 Windows Python。首次没有对应归档时，会尝试下载并验证官方嵌入式运行时；日常使用不需要安装系统 Python、Conda 或用 pip 装包。
- 旧工具正式采集使用自己的有效 JC 会话。已有会话可继续使用；需要重新配置时按旧项目说明加载 `D:\FF\JC\portable\session-helper`，使用菜单 **5** 导入。它与工作台的扩展不能互换。
- 旧项目阅读入口：`bootstrap.ps1` 处理菜单和运行环境，`jctrans_collect.py` 是采集主流程，`resume_checkpoint.py` 存断点，`risk_guard.py` 处理异常状态，`xlsx_export.py` 写结果。这里的文件指 `D:\FF\JC\portable` 下的版本。「整理本地资料.cmd」及 `offline_manager.py` 是另一个只整理已有本地资料的入口。
