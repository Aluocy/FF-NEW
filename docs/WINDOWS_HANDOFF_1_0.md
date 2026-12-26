# 货代开发工作台 1.0：安装、更新和迁移

这是 Windows x64 测试渠道的构建方案。安装名和版本为「货代开发工作台 1.0」/ 1.0.0，应用 ID 仍是 com.chimon.outreach.test，仍使用现有测试数据目录。切换显示名称不切换数据目录。安装包由 Tauri 的 NSIS 构建流程生成；如果机器已有 WebView2，就使用该运行时，否则安装包携带离线 WebView2 安装程序。JC 本地 CSV、断点和 Excel 处理使用安装包内的 Python，不需要接收方安装开发环境。模型调用、网站登录及部分浏览器功能仍需要网络和对应配置。

技术栈：Vue 3、TypeScript、Vite、Tauri 2、Rust、Windows WebView2、SQLite、NSIS。Excel 由 Rust 或内置 Python 读写；JC 原版采集脚本是另外一套项目，不随工作台代装、不迁移站点登录。

## 自己构建安装包

1. 在构建电脑安装 Node.js/npm、Rust MSVC、Visual Studio Build Tools 的 C++ 桌面开发工具及 Windows SDK。目标工作电脑不需要这些工具。
2. 从 Python 官网下载官方 **Windows embeddable package (64-bit)** ZIP，使用仍受维护的 Python 3.10 或更高版本；核对网站提供的签名或摘要。不要把项目目录、第三方虚拟环境或网页下载的不明解释器当成这个 ZIP。
3. 在 Windows PowerShell 进入项目目录。首次安装依赖用 npm.cmd ci。日常验收可用让前端任务在后台运行的启动脚本：

~~~powershell
Set-Location 'D:\FF\email-test'
npm.cmd ci
.\tools\Start-TestWorkbench.ps1 -Dev
~~~

开发助手在后台启动 Node，窗口仍按正常方式显示，日志写到 src-tauri\target\dev-test-logs。终端随即可以继续用；复制请在工作台窗口按 Ctrl+C。直接运行安装版或现有测试 EXE也不会经过 npm 批处理。若手工在前台跑 npm.cmd run dev:test，Windows 批处理的 Ctrl+C 提示仍属于终端行为。

4. 准备 PostgreSQL 18 的 Windows x64 二进制 ZIP，核对发布渠道提供的摘要。如 ZIP 未包含 VC 运行库，另准备 Microsoft 的可再分发 x64 CRT 目录。验收并确认该版本后生成安装包：

~~~powershell
$bundleInputs = @{
  PythonZip = 'D:\install-inputs\python-embed-amd64.zip'
  PostgresZip = 'D:\install-inputs\postgresql-18-windows-x64-binaries.zip'
  PostgresSha256 = '<从可信发布渠道核对的 ZIP SHA-256>'
  VcRuntimeDir = 'D:\install-inputs\Microsoft.VC143.CRT'
}
.\tools\Build-TestInstaller.ps1 @bundleInputs
~~~

构建需要访问 Tauri 下载地址获取尚未缓存的 NSIS 和官方 WebView2 离线安装组件；构建一次完成后，安装可离线进行。产物位于 src-tauri\target\x86_64-pc-windows-msvc\release\bundle\nsis。新安装程序如果未签名，Windows 可能显示发行者提示。发布前在干净 Windows x64 虚拟机上验收：无 Python、无开发环境、离线安装、启动、重新安装后记录仍在；再配置各业务连接。不要使用普通生产配置代替本文的两个测试配置。

## 同一台电脑更新

1. 先停开发信队列，断开浏览器扩展连接，按正常方式关闭工作台。
2. 使用下节 Export 生成一份业务备份。保留原测试 EXE 或上一版安装包。确认 ZIP 已写到数据目录之外。
3. 安装同一测试渠道的新安装包后直接启动。测试版会继续读取 %LOCALAPPDATA%\ChimonOutreachTest，由程序升级数据库表；**不需要**把备份 ZIP 导入正在使用的数据目录。
4. 核对询盘总数、可打开的一票含图询盘及历史版本、开发信任务和 Excel 底稿、便签、JC 资料夹。需要回滚时先关程序，保留升级后的资料目录，再恢复第 2 步的备份及旧程序；不要拿旧程序直接写入已经升级的数据库。

## 从旧工作电脑迁到新工作电脑

用迁移补丁里的 Move-WorkbenchData.ps1。它通过 Windows PowerShell 5.1 运行，不需要安装 Python。Test 对应 %LOCALAPPDATA%\ChimonOutreachTest；Daily 对应 %LOCALAPPDATA%\ChimonOutreach。默认 Test。1.0 测试安装器对应 Test，不能把 Daily 备份偷偷导入 Test，也不会合并两个工作电脑都已有的业务档案。

在旧电脑停止队列，断开扩展并退出工作台。在存放迁移脚本的目录执行：

~~~powershell
.\Move-WorkbenchData.ps1 -Mode Export -Channel Test -Archive 'E:\货代工作台业务备份.zip'
~~~

在新电脑安装同一渠道的工作台，当安装向导询问时先不要启动应用。打开迁移脚本所在文件夹执行：

~~~powershell
.\Move-WorkbenchData.ps1 -Mode Import -Channel Test -Archive 'E:\货代工作台业务备份.zip'
~~~

如果目标已经启动过，脚本会拒绝覆盖现有数据目录。先退出应用；需要将迁移档案用于该电脑时，先导出或手动把原目录改名留作备份，再用 Import。脚本先在同一磁盘的临时目录逐一核对文件长度和 SHA-256，最后才提交到尚不存在的目标目录；损坏包、错误渠道和正在写入的旧数据库不会覆盖任何业务档案。

迁移 ZIP 包括询盘、审核／历史版本、开发信、Excel 底稿、便签、询盘恢复副本、JC 本地资料及不含密钥的模型配置。已有 WAL／回滚日志会配对保存；JC 改过目录时导出实际使用的资料，导入放进新机默认资料目录。清理邮箱使用 PostgreSQL，需在栏目内单独导出和导入邮件备份，见 [清理邮箱](MAIL_CLEANUP.md)。原版 JC 采集工程、单独导出的 Excel/HTML、Windows 凭据、浏览器 Cookies、扩展注册和 WebView2 用户配置不在 ZIP 中。新机需重新登录、填入各模型 Key、准备所用浏览器扩展；必要时重新选择原版 JC 项目及界面偏好。保管业务 ZIP，按企业授权的方式传输。

安装和迁移结束后，先复查几条历史询盘、Excel 底稿及待办，再继续跑生产业务。详见 DESKTOP_DATA.md。
