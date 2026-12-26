# 货代开发工作台：第一次准备与以后每次打包

你会得到两个安装文件：Windows 的 `Workbench-版本-x64-Setup.exe`，以及安卓的 `Workbench-版本-Android-Quote.apk`。两者从同一批已验收的源码出包，但各自使用设备上的台账。安卓打开就是询盘报价，可在飞行模式中使用。

## 先认清三台设备和三个目录

| 在哪里 | 做什么 |
| --- | --- |
| 用来打包的 Windows 电脑，`D:\FF\email-test` | 修改源码、启动测试版、执行检查。测试数据在 `%LOCALAPPDATA%\ChimonOutreachTest`。 |
| 同一台打包电脑，`D:\FF\email` | 同步已确认的源码后才使用。正式安装包从这里生成。每一批要有新的版本号。 |
| 同一台打包电脑，`D:\install-inputs`（示例） | 用来存官方下载的 Python 和 PostgreSQL 压缩包、x64 CRT 文件。它不是源码目录。 |
| 同事办公电脑 | 双击 Windows 安装包。使用原来的 Windows 账号和安装位置。业务数据仍在 `%LOCALAPPDATA%\ChimonOutreach`。 |
| 安卓手机（Android 8.0 或以上，使用已更新的 Android System WebView） | 打开 APK 安装或更新。询盘、报价、历史和字体模板都在手机本机，可从「备份」导出。本版手机台账上限为 32 MB，包含图片与历史。安装和更新时，手机上不运行下面任何命令。 |

打开 PowerShell **7.2 或更新的 7.x**：按开始键，搜索「PowerShell 7」，然后打开它。除注明在其他目录或只用于安装检查的命令，下文都在打包电脑运行。`Set-Location` 是切换当前文件夹；`Get-Location` 可以检查当前在哪。每次新开一个窗口，先执行该步骤标明的 `Set-Location`。以 `#` 开头的是讲解，PowerShell 会忽略。看到报错就停在这一条，修好再继续。

## 每个技术在平台里做什么

| 技术 | 在这个平台的工作 | 谁要准备 |
| --- | --- | --- |
| Vue | 把询盘编辑器、开发信、连接设置、创作画布等界面拼成可交互的页面。安卓复用询盘报价的 Vue 界面。 | 打包电脑用 npm 下载。 |
| TypeScript、`vue-tsc` | 在构建前检查界面和数据类型。例如，把数字字段当作文本对象时会报错。 | 打包电脑用 npm 下载。 |
| Node.js、npm、`package-lock.json` | Node 执行前端工具；npm 安装依赖和启动项目命令；锁文件记录每个依赖的准确版本。Windows 上用 `npm.cmd`，避免 PowerShell 误选 `npm.ps1`。 | 打包电脑安装 Node.js；npm 跟随安装。 |
| Vite | 开发时在本机开网页供热更新；打包时压缩 Vue 代码并生成 HTML、JS、CSS。Windows 主界面、创作画布、安卓离线页面各有构建入口。 | 打包电脑用 npm 下载。 |
| Rust、Cargo、MSVC、Windows SDK | Rust 写 Windows 桌面的后端和创作服务；Cargo 下载 Rust 库、编译并生成 EXE；MSVC 和 Windows SDK 提供 Windows x64 链接器及系统库。 | 打包电脑安装 Rust 和 Visual Studio Build Tools。 |
| Tauri、WebView2 | Tauri 负责Windows 窗口、文件操作、前后端通信和打包；WebView2 在窗口里显示 Vue 页面。 | Tauri 随源码依赖准备；正式安装包附带 WebView2 离线安装组件。 |
| SQLite、PostgreSQL | SQLite 是 Windows 本机的数据文件，记录询盘、开发信和便签等；随应用启动。内置 PostgreSQL 由创作画布和本机邮件归档使用，Windows 运行时随安装包交付。 | 只需在打包电脑准备 PostgreSQL 二进制包；使用者无需另装数据库。安卓只写本机文件。 |
| Python、创作 API/Worker、FFmpeg/FFprobe | Python 承载 JC 和创作媒体辅助脚本；API 管制作任务与素材，Worker 执行任务；FFmpeg/FFprobe 用于视频探测、处理和导出，可在使用电脑的创作设置中指定。 | Python 和创作服务随 Windows 安装包；本流程不会自动分发 FFmpeg。 |
| HTTPS 模型 API、Windows 凭据管理器、浏览器扩展 | 模型服务在联网时处理生成或识别；开发信及询盘 Key 由 Windows 凭据管理器保存，创作模型配置由本地创作服务管理；扩展帮助 Windows 工作台查询已登录站点。模型 Key、客户资料和浏览器登录不进入安装包。 | 使用者按模块设置；这些配置不是打包依赖。 |
| NSIS、PowerShell、Git | NSIS 把 Windows EXE、运行时和资源做成一个安装程序；PowerShell 执行验收、准备和收齐产物；Git 记录源码版本，决定哪些变更进入正式包。 | NSIS 由 Tauri 准备；打包电脑安装 PowerShell 7 和 Git。 |
| JDK 17、Gradle、Android SDK、Android WebView、APK 签名 | JDK 编译安卓的 Java 代码；Gradle 调 Android SDK 把离线页面和 Java 装进 APK；系统 WebView 展示页面；签名证明新版与原安装是同一应用。 | 打包电脑安装 JDK、Gradle、SDK；手机安装 APK。 |

## 首次打包才做：装工具、准备运行时和安卓签名

同一台打包电脑只需要安装工具一次。Windows 需要 Node.js 24、Git、PowerShell 7、Rust stable MSVC、Visual Studio Build Tools 的「使用 C++ 的桌面开发」和 Windows SDK。安卓需要 JDK 17、Gradle 8.9、Android SDK Platform 35、Build-Tools 35.0.0 和 Platform-Tools（真机验证才需 ADB）。SDK 可从 Android Studio 的 SDK Manager 安装；使用命令行前，把 JDK、Gradle 的 `bin` 加到用户的 Path，并把 `JAVA_HOME`、`ANDROID_HOME` 指向实际安装目录。安装后重新打开 PowerShell 7。

| 在任意目录运行 | 它做什么 | 什么时候跑 |
| --- | --- | --- |
| `$PSVersionTable.PSVersion` | 确认当前窗口是 PowerShell 7.2 或更新的 7.x。 | 第一次或换了终端。 |
| `node --version`、`npm.cmd --version`、`git --version` | 确认构建工具和源码工具能被找到。 | 第一次或更新工具后。 |
| `rustc --version`、`cargo --version` | 确认 Rust 本体和 Cargo 能被找到。 | 第一次或更新 Rust 后。 |
| `rustup target add x86_64-pc-windows-msvc` | 给当前 Rust 工具链补齐 Windows x64 目标。 | 每台电脑/每套 Rust 工具链一次。 |
| `java -version`、`gradle.bat --version` | 确认 Java 主版本是 17、Gradle 是 8.9，两者使用同一套 JDK。 | 第一次或更新工具后。 |
| `Get-ChildItem -LiteralPath "$env:ANDROID_HOME\build-tools\35.0.0"` | 检查发布脚本需要的 `aapt.exe`、`apksigner.bat` 是否已安装。 | 第一次或换 SDK 目录。 |

Windows 还需要准备三个输入：官方 Python Windows x86-64 embeddable ZIP、PostgreSQL 18.x Windows x64 二进制 ZIP，以及 Visual Studio 的 x64 可再分发 CRT 文件夹（例如 `Microsoft.VC143.CRT`）。先核对下载来源及 PostgreSQL ZIP 的 SHA-256，再把下面的示例文件名换成你手上的真实文件名和摘要。运行时分别放到**当前源码目录**的 `src-tauri\target\release-inputs`。正式目录没准备过，或清理了 `target`、更换运行时版本，才需要重跑。测试目录用 `Set-Location -LiteralPath 'D:\FF\email-test'` 替换第一条即可，只需为要打安装包的目录准备。

~~~powershell
Set-Location -LiteralPath 'D:\FF\email'
# 把这里的三个路径换成你实际保存的文件和目录：
$inputs = @{
  PythonZip = 'D:\install-inputs\python-embed-amd64.zip'
  PostgresZip = 'D:\install-inputs\postgresql-18-windows-x64-binaries.zip'
  PostgresSha256 = '替换成核对过的 64 位十六进制摘要'
  VcRuntimeDir = 'D:\install-inputs\Microsoft.VC143.CRT'
}
# 查看本地文件的哈希，与可信来源的摘要核对：
Get-FileHash -Algorithm SHA256 -LiteralPath $inputs.PostgresZip
# 核验并准备 Python 和 PostgreSQL 文件，到了这一步还不会打包：
.\tools\Build-TestInstaller.ps1 -StageOnly @inputs
~~~

安卓正式发布首次才需要创建一个签名文件。`keytool.exe` 随 JDK 17 安装。可以在下面命令中选择一个已有的安全目录保存；手工输入密码，不把密码写进命令、文档或提交。已有签名文件时跳过生成步骤，后续每次发布都用同一个。

~~~powershell
keytool.exe -genkeypair -alias chimon-quote -keyalg RSA -keysize 3072 -validity 10000 -storetype PKCS12 -keystore 'D:\install-inputs\chimon-quote-release.p12'
~~~

把签名文件和密码保存在受控位置并做安全备份；文件丢失或换用另一签名后，Android 将拒绝覆盖已经装好的正式 APK。

## 以后每次：先验收，再从正式目录同时打两个包

**1. 在测试目录打开和验收。** 第一次在测试目录或换了依赖锁文件，先跑 `npm.cmd ci`。本机现有依赖未变，可跳过。测试通过后记录验收提交和范围，再同步到正式目录；具体同步规则见源码里的 `TEST_AND_RELEASE.md`。目录里若有正在改的东西，先识别它们的归属，不能把整个目录连同数据一起覆盖。

测试用 `npm.cmd run dev:test`，需要独立运行时用 `npm.cmd run build:test`。同步后只从 `D:\FF\email` 交付一个 Windows 正式安装包；测试 EXE 和安卓调试 APK 都留在测试环境。

~~~powershell
Set-Location -LiteralPath 'D:\FF\email-test'
# 仅首次、依赖变化或 node_modules 被删时执行。按锁文件重装前端依赖：
npm.cmd ci
# 跑平台的本地自动检查：
npm.cmd test
# 启动独立测试数据的 Windows 窗口；使用完后关窗口，终端可按 Ctrl+C：
npm.cmd run dev:test
~~~

**2. 在正式目录设置统一版本号。** 用编辑器打开 `D:\FF\email\src-tauri\tauri.daily.release.conf.json`，把 `version` 改成大于上次交付的一组数字，例如已经交付 1.0.3 后，下一次可用 1.0.4。保留现有应用标识 `com.chimon.outreach`、产品名和安装模式。安卓也使用这个版本；例如 1.0.4 对应安装用的内部编号 1000004。

**3. 执行 Windows 构建。** 进入正式目录，先检查当前目录和版本号。第一、二条也可以在新开 PowerShell 后重跑。`npm.cmd ci` 在正式发布时建议每次跑，让构建以锁文件为准；技术上在同一个目录、依赖锁文件和 Node 版本未变、`node_modules` 完整时，可以复用。

~~~powershell
Set-Location -LiteralPath 'D:\FF\email'
$version = (Get-Content -LiteralPath '.\src-tauri\tauri.daily.release.conf.json' -Raw | ConvertFrom-Json).version
Write-Host "本次版本：$version"
npm.cmd ci
npm.cmd test
.\tools\Stage-CreativeRuntime.ps1
npm.cmd run tauri -- build --target x86_64-pc-windows-msvc --config src-tauri/tauri.daily.release.conf.json --bundles nsis
~~~

| 命令 | 为什么要做 | 之后是否重复 |
| --- | --- | --- |
| `Get-Content ... \| ConvertFrom-Json` | 读取正式配置里的版本号，存到当前窗口的 `$version`，避免安卓和 Windows 版本写岔。 | 每次出包，或重新开 PowerShell 后。 |
| `Write-Host ...` | 打印刚读到的版本方便核对。 | 每次发布前核对。 |
| `npm.cmd ci` | 按锁文件装前端工具，正常只改 `node_modules`。 | 推荐每次正式发包运行；开发时按需安装。 |
| `npm.cmd test` | 检查正式目录的源码也通过自动测试。 | 每次。 |
| `Stage-CreativeRuntime.ps1` | 编译创作画布、创作 API 和 Worker，整理进本次 Windows 包的资源目录。 | 每次，避免把上一版的创作服务误装进去。 |
| `npm.cmd run tauri -- build ...` | `--` 把后面的参数交给 Tauri；`build` 编译平台，`--target` 选 Windows x64，`--config` 加载正式配置，`--bundles nsis` 生成 EXE 安装器。 | 每次。 |

Windows 产物先放在 `D:\FF\email\src-tauri\target\x86_64-pc-windows-msvc\release\bundle\nsis`。第一次 Tauri 可能要下载安装工具、WebView2 等构建材料。如果这台电脑曾经强制 Cargo 离线，才需要在当前 PowerShell 运行 `$env:CARGO_NET_OFFLINE = 'false'`；这是给当前命令窗口的设置，正常无需每次运行。

**4. 在同一个正式目录构建安卓 APK。** 签名文件路径、别名和两个密码传给 Gradle。下面密码输入时不显示。密码变量只在打包的 PowerShell 会话有效，构建后立即清掉密码变量。脚本会先检查 TypeScript，用 Vite 制作离线页面，再调用 Gradle 编译并签名。

~~~powershell
$env:CHIMON_ANDROID_KEYSTORE = 'D:\install-inputs\chimon-quote-release.p12'
$env:CHIMON_ANDROID_KEY_ALIAS = 'chimon-quote'
$env:CHIMON_ANDROID_STORE_PASSWORD = Read-Host '签名文件密码' -MaskInput
$env:CHIMON_ANDROID_KEY_PASSWORD = Read-Host '签名别名密码（若创建时没有另设，就用文件密码）' -MaskInput
try {
  .\tools\Build-AndroidQuote.ps1 -Version $version
} finally {
  Remove-Item Env:CHIMON_ANDROID_STORE_PASSWORD,Env:CHIMON_ANDROID_KEY_PASSWORD -ErrorAction SilentlyContinue
}
~~~

这段**每次**安卓正式打包都运行，使用首发时的签名文件。成功后得到 `D:\FF\email\mobile\android-offline\app\build\outputs\apk\release\app-release.apk`。只需要测试手机、且已有同意打包的版本时，可在 `D:\FF\email-test` 用 `.\tools\Build-AndroidQuote.ps1 -Version 1.0.4 -DebugApk` 生成测试 APK；它显示「测试」，与正式版各自保存数据，不用于同事正式升级。

**5. 整理正式交付文件并校验。** 如果这次只发布 Windows，在正式目录运行 `./tools/Publish-DailyInstaller.ps1 -Version $version -WindowsOnly`。如果两端都已成功构建，运行：

~~~powershell
.\tools\Publish-DailyInstaller.ps1 -Version $version -AndroidApk '.\mobile\android-offline\app\build\outputs\apk\release\app-release.apk'
~~~

这条**每次**运行。它检查 EXE 的资源、APK 的签名、应用标识和版本是否匹配，在 `D:\FF\email\releases\workbench-版本号` 中收齐 Windows EXE、Android APK、指南、Windows 迁移 ZIP 和 `SHA256SUMS.txt`。这条命令只整理本地文件，不上传。不同版本文件夹是打包电脑上的交付档案；可以存档最近一版和预定回退的一版，旧的安装文件在新版本验收后可挪到归档盘。保留最近一次安卓交付目录里的签名指纹，发布脚本下次会用它确认签名没变。

## 更新时如何只有一个版本，并且数据还在

| 设备 | 同机升版方式 | 先留的备份、装完怎样检查 |
| --- | --- | --- |
| Windows | 同一 Windows 用户、同一产品标识、原安装路径。出现旧版维护选项时，选「卸载旧版后安装」，让旧版安装器移走原有程序文件；卸载对话框的「删除应用数据」保持不勾。也可以正常覆盖同一路径，不能另选一个文件夹做第二份日用版。 | 先按 [Windows 安装说明](WINDOWS_DAILY_1_0.md) 关闭工作台并备份。询盘、开发信、邮件归档、创作素材分开放；用旧数据打开检查。开始菜单和「已安装的应用」只保留一个正式入口。 |
| Android | 用同一签名、同一应用标识、更高版本号的 APK，直接点「更新」或「安装」。不要先卸载，不要清除应用存储。安卓系统会替换应用文件，保留它的私有台账。 | 在旧版「备份」导出 JSON 到手机 App 目录以外。更新后打开旧询盘，检查文字、图、报价、模板和历史，再新建一条并重开检查。换机或重装后只能把备份恢复到空台账，不会把两个已有台账合并。 |

Windows 的 EXE、安卓的 APK 下载文件是安装材料。装完并验证后，可删除下载目录里的旧安装文件。应用内的业务历史是用户主动保存的内容；升级时不自动删历史。安卓的卸载或「清除存储空间」会删掉手机私有台账，换机前尤其要先导出备份。

安装前可在下载文件所在目录打开 PowerShell，运行 `Get-FileHash -Algorithm SHA256 -LiteralPath '.\Workbench-1.0.4-x64-Setup.exe'` 或把文件名换成 APK，和交付的 `SHA256SUMS.txt` 比对。每次收到新的安装文件都可核对；它只读取文件，不执行安装。

实际交付前，在干净 Windows（包含一个中文、带空格的安装路径）安装并打开生图与视频的连接设置，再用真实的上一版准备一条询盘，覆盖升级并确认询盘仍可打开。安卓首发时，在真机检查离线保存、退出重开、报价历史和备份。后续更新时，直接在装有已发布旧版和现有记录的手机上覆盖安装，再检查询盘、报价、历史以及新增保存。

安卓验收也可用 USB。手机在设置中打开「USB 调试」、连上打包电脑并允许调试；在打包电脑 PowerShell 进入本次的 `releases\workbench-版本号` 文件夹。下面三条分别列出手机、保留应用数据并安装新版、读取手机实际安装的版本；每次验收时可跑，普通用户在手机上点安装即可。

~~~powershell
& "$env:ANDROID_HOME\platform-tools\adb.exe" devices
& "$env:ANDROID_HOME\platform-tools\adb.exe" install -r '.\Workbench-1.0.4-Android-Quote.apk'
& "$env:ANDROID_HOME\platform-tools\adb.exe" shell dumpsys package com.chimon.outreach.quoteoffline | Select-String 'versionName|versionCode'
~~~
