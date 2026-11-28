# 测试与发布

`D:\FF\email-test` 用于开发和验收，`D:\FF\email` 用于生产。两个目录的 `origin` 指向同一个 GitHub 仓库，当前生产分支名为 `master`，测试分支名为 `codex/test`。

## 启动测试版

日常直接双击 `D:\FF\email-test\src-tauri\target\release\chimon-outreach.exe`。改代码时在 PowerShell 中进入测试目录。首次开发或依赖锁文件变动时，先运行 `npm.cmd ci`。

```powershell
Set-Location -LiteralPath 'D:\FF\email-test'
npm.cmd run dev:test
```

确认窗口标题显示「测试版」。它使用端口 `1421`，在自己的 `src-tauri\target` 下编译。需要一个可直接打开的测试 EXE 时，在测试目录运行 `npm.cmd run build:test`，成品位于测试目录的 `src-tauri\target\release\chimon-outreach.exe`。

首次配置时，在测试版点「连接与设置 → 准备 Chrome 扩展」，再用单独的 Chrome 配置打开 `chrome://extensions`，加载 `%LOCALAPPDATA%\ChimonOutreachTest\chrome-extension`。扩展卡片显示「CHIMON 开发信工作台（测试版）」。点扩展中的「连接工作台」，按需在这个 Chrome 配置登录 JCtrans 或 WCA，并在测试工作台填测试 Key。以后扩展有新改动时，重新准备、重新加载测试扩展，然后重新连接即可。

生产数据在 `%LOCALAPPDATA%\ChimonOutreach`，测试数据在 `%LOCALAPPDATA%\ChimonOutreachTest`。两边各自保存导入的 Excel 底稿、任务、资料、正文、标题、历史轮次和续跑进度。测试版初始是空的。可以在两版分别导入同一个原始 Excel，导出时各自选输出文件。复测已有任务的升级时，用生产数据库的一致性备份和配套的 `workbooks` 副本。

## 创建和推送分支

在测试目录运行下面的命令，以 `codex/test` 为起点创建一个新功能分支，`codex/writing-filter` 是示例名。

```powershell
Set-Location -LiteralPath 'D:\FF\email-test'
git switch codex/test
git switch -c codex/writing-filter
git branch --show-current
git remote -v
```

修改完成后先用 `git status` 和 `git diff` 检查文件，用 `git add` 添加本次改动，再用 `git commit -m '描述改动'` 保存。需要把这条功能分支传到共享仓库时运行 `git push -u origin codex/writing-filter`。要在 GitHub 上备份已建好的测试分支，运行 `git push -u origin codex/test`。`-u` 会记住本地分支对应哪条远程分支。

## 给验收版本加标签

在你刚验收通过的代码所在目录，运行 `git log -1 --oneline` 查看提交号。把下面的 `abcdef1` 换成实际验收的提交号，把 `v0.1.14` 换成这次正式发布的版本号。

```powershell
git tag -a v0.1.14 abcdef1 -m 'Chimon Outreach v0.1.14'
git show --no-patch v0.1.14
# 需要把这个标签同步到 GitHub 时运行
git push origin v0.1.14
```

如果验收提交还只在本地，可以先推送包含它的分支。正式版从标签指向的确切提交构建，使用标准生产配置的 `npm.cmd run tauri -- build --bundles nsis`。先跟用户确认本次要发布的提交。测试分支已有更新时，仍可检出标签对应的提交来构建。

正式切换前让生产继续跑，提前准备新正式包和实际在用的旧版本。切换时，在旧版暂停并等搜索和生成收尾，断开生产 Chrome 扩展并退出旧版，再备份生产数据目录里的 `jobs.sqlite3`、存在的 `jobs.sqlite3-wal` 和 `workbooks`。启动新正式版，核对原任务、历史稿和 Excel 导出，准备并重新加载生产扩展，然后继续原队列。新版涉及数据库迁移时，在测试数据副本上先演练升级和恢复。
