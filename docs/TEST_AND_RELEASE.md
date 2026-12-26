# 测试与发布

`D:\FF\email-test` 用于开发和验收，`D:\FF\email` 用于生产。两个目录的 `origin` 指向同一个 GitHub 仓库，当前生产分支名为 `master`，测试分支名为 `test`。

正式 Windows 安装包与安卓离线询盘 APK 的完整命令见[打包手册](BUILD_WORKBENCH.md)。

## 启动测试版

1.0 的安装器、后台开发启动以及跨电脑迁移流程见 [Windows 交付手册](WINDOWS_HANDOFF_1_0.md)。

日常直接双击 `D:\FF\email-test\src-tauri\target\release\chimon-outreach.exe`。改代码时在 PowerShell 中进入测试目录。首次开发或依赖锁文件变动时，先运行 `npm.cmd ci`。

```powershell
Set-Location -LiteralPath 'D:\FF\email-test'
npm.cmd run dev:test
```

确认窗口标题显示「测试版」。它使用端口 `1421`，在自己的 `src-tauri\target` 下编译。需要一个可直接打开的测试 EXE 时，在测试目录运行 `npm.cmd run build:test`，成品位于测试目录的 `src-tauri\target\release\chimon-outreach.exe`。

首次配置时，在测试版点「连接与设置 → 准备 Chrome 扩展」。在页面复制扩展目录，再用单独的 Chrome 配置打开 `chrome://extensions`，加载 `%LOCALAPPDATA%\ChimonOutreachTest\chrome-extension`。扩展卡片显示「CHIMON 开发信工作台（测试版）」。点扩展中的「连接工作台」，按需在这个 Chrome 配置登录 JCtrans 或 WCA，并在测试工作台填测试 Key。以后扩展有新改动时，重新准备、重新加载测试扩展，然后重新连接即可。

生产数据在 `%LOCALAPPDATA%\ChimonOutreach`，测试数据在 `%LOCALAPPDATA%\ChimonOutreachTest`。两边各自保存导入的 Excel 底稿、任务、资料、正文、标题、历史轮次和续跑进度。测试版初始是空的。可以在两版分别导入同一个原始 Excel，导出时各自选输出文件。复测已有任务的升级时，用生产数据库的一致性备份和配套的 `workbooks` 副本。

双启动助手 `Open-TestAndDev.ps1` 默认打开独立测试 EXE 和日用开发版。加 `-TestSource` 时，两边都用原来的 Tauri 源码启动：测试版在 1421 运行 `npm run dev -- --port 1421`，日用开发版在 1420 运行 `npm run dev`。两版各用自己的数据目录。独立测试 EXE 和测试源码版共用运行锁，应分别打开。

## Git 入门

Git 管代码。`origin` 是 GitHub 仓库地址的简称。测试和生产的 Windows 数据目录各自保存 Excel、草稿和进度。Git 命令在相应的源码目录执行。

| 命令 | 用途 |
| --- | --- |
| `git status --short --branch` | 显示所在分支和还没提交的文件。 |
| `git switch test` | 将当前目录切到本地已有的测试分支。`git switch -c 名称` 从当前位置创建并切到新分支。 |
| `git diff` | 查看未暂存的改动。 |
| `git add 路径` | 选定要放进下一次提交的文件。新文件也要选。 |
| `git commit -m '说明'` | 把已选文件存成一条本地记录。`git log -1 --oneline` 查看最新记录的编号。 |
| `git push` | 把本地提交发到 GitHub 已关联的分支。首次上传用 `git push -u origin 分支名`。 |
| `git fetch origin` | 更新电脑上对 GitHub 分支的记录，可以查看对方更新了什么。 |

## 更新测试版并上传

1. 在 PowerShell 进入 `D:\FF\email-test` 并运行 `git switch test`。如果 Git 提示切换会覆盖本地改动，先检查这些改动的归属。
2. 修改代码，用 `npm.cmd run dev:test` 调试，或用 `npm.cmd run build:test` 构建可双击的测试程序。打开测试版验证。
3. 用 `git status --short --branch` 和 `git diff` 检查改动。使用 `git add` 逐项选文件，运行 `git diff --cached` 核对将要提交的内容，然后用 `git commit -m '说明改动'` 保存。
4. 第一次运行 `git push -u origin test`。之后在同一分支运行 `git push` 即可。打开 GitHub 仓库页面，在左上角分支下拉框选 `test`，进入提交记录就能看到它。

要另开一条功能分支，先回到 `test`，再运行 `git switch -c feature-name`。首次上传的分支名也换成 `feature-name`。

## 验收后更新生产代码

生产目录 `D:\FF\email` 当前有未提交文件。可以另用一个干净目录准备生产版本，让原目录继续用于当前工作。先把验收通过的测试提交传到 GitHub，然后在 PowerShell 运行以下命令。将 `abc1234` 换成你在测试版验证过的提交号。

```powershell
git clone git@github.com:Aluocy/FF-NEW.git D:\FF\email-release-build
Set-Location -LiteralPath 'D:\FF\email-release-build'
git switch master
git fetch origin
git merge --ff-only abc1234
npm.cmd ci
```

`--ff-only` 要求验收提交已经包含生产分支上的代码，发现两条分支各自有新提交时会停住。遇到这种情况，先把生产分支的新变更合入测试、复测，再选定生产提交。正式包验证后运行 `git push origin master`，GitHub 的生产分支就会更新。电脑正在使用的程序仍需按下面的步骤切换。

## 版本标签可选

测试进度、普通修复和未发布的代码都可以提交和推送。正式版想留一个好记的名字时，才给验收提交加标签。下面以 `v0.1.15` 为例。

```powershell
git tag -a v0.1.15 abc1234 -m 'Chimon Outreach v0.1.15'
git show --no-patch v0.1.15
git push origin v0.1.15
```

`git show --no-patch` 显示标签所指向的提交号和提交说明，方便在发布前与验收记录核对。标签单独上传。以后可以按这个标签查到尤其需要复现的正式代码。

## 在本机切换生产版本

生产照常处理时提前构建正式包。切换时，在旧版暂停并等搜索和生成收尾，断开生产 Chrome 扩展并退出旧版，再备份生产目录里的 `jobs.sqlite3`、存在的 `jobs.sqlite3-wal` 和 `workbooks`。启动新正式版，核对原任务、历史稿和 Excel 导出，准备并重新加载生产扩展，然后继续原队列。新版涉及数据库迁移时，在测试数据副本上先演练升级和恢复。
