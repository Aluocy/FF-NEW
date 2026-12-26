# 清理邮箱：Windows 邮件归档

打开工作台左栏「清理邮箱」。首次打开默认初始化平台自带的 PostgreSQL，数据库名是 email_db。点「导入 EML 文件」可多选；点「导入文件夹」会扫描子文件夹。每次由你选择文件，之前已导入的邮件会保留。归档不会连接你的邮箱或删除原信；附件只显示文件名。

平台按 Message-ID 和原始邮件内容去重，改名或移动后重导不会产生副本。成功的邮件分批保存，导入中断后可以重新选择原文件夹。单个文件超过 128 MiB、转换后的正文超过 200 万字符或不能识别邮件头时，会计入失败。可搜索主题、来往地址、正文和附件名。

| 电脑的情况 | 怎么用 |
| --- | --- |
| 新电脑，没装 PostgreSQL | 使用完整安装包。直接打开「清理邮箱」导入，数据库和解析组件随平台安装。 |
| 本机已有 PostgreSQL，想独立从头开始 | 保持「使用平台内置 PostgreSQL」。它与原实例并存，仅监听本机，启动时自动选空闲端口。 |
| 本机已有 PostgreSQL，想复用它，但没有邮件库 | 在「数据库设置」选「连接已有 PostgreSQL」。填主机、实际端口（通常是 5432）、库名和账号。用有建库权限的账号点「数据库还不存在？」创建空库，之后建议用有邮件表访问权限的专用账号。 |
| 本机有旧脚本的邮件库 | 连接原库后，平台在单独的 chimon_mail 架构建表。点「备份与迁移 → 导入当前数据库的旧邮件表」，把 public.email_list 复制到新归档，保留旧表。 |
| 两台电脑要看同一份库 | 两台工作台都连接同一个可访问的 PostgreSQL 主机。远程连接校验证书和服务器主机名；私有 CA 可在「数据库设置」选择证书，服务器由管理员授权访问。 |
| 新电脑独立用，同时想带走历史数据 | 在旧机导出 .backup，复制到新电脑。新机先打开归档并选定目标库，再点「备份与迁移 → 从 PostgreSQL 备份导入」。如果想从零开始，可以直接跳过此步骤。 |

切换连接不会自动搬动数据。数据库密码保存在当前 Windows 用户的凭据管理器中。用于测试连接的密码不会自动保存。已有库中能读取平台表但不能写入的账号可浏览归档。

## 从旧电脑带走邮件数据

1. 在旧电脑暂停运行旧脚本，打开 PowerShell。确认 pg_dump.exe 已经在 PATH；如果找不到，去 PostgreSQL 安装目录的 bin 文件夹找，用 PowerShell 的 & 加引号调用完整路径。端口、账号如有不同，替换命令里的值。

       $folder = Join-Path $env:USERPROFILE 'pg-email-transfer'
       New-Item -ItemType Directory -Path $folder -Force | Out-Null
       $file = Join-Path $folder 'email_db.backup'
       if (Test-Path -LiteralPath $file) { throw '同名备份已存在，请改名后再导出。' }
       pg_dump.exe -h localhost -p 5432 -U postgres -d email_db -Fc -f $file
       if ($LASTEXITCODE -ne 0) { throw '导出失败，请勿复制这次生成的文件。' }
       Get-Item -LiteralPath $file | Select-Object FullName, Length

2. 在旧电脑按 Win + R，输入 %USERPROFILE%\pg-email-transfer 并回车。在这个目录里找到刚生成的 email_db.backup，复制到新电脑。放在你找得到的位置即可，不用解压。如果旧电脑已经在用本平台，也可以点「导出邮件备份」。
3. 在新电脑打开「清理邮箱」，准备好目标 PostgreSQL 库，点「备份与迁移 → 从 PostgreSQL 备份导入」。选择刚复制的文件。平台读取 public.email_list 或平台邮件表的数据，先读入本机临时库，再合并到当前归档。不会覆盖整个目标库。
4. 对照导入的新增和重复数量，抽查主题和正文。数据库备份没有原始 EML 和附件内容。没有 Message-ID 的旧记录无法可靠地同手头的原始 EML 对上，可优先选其中一种导入方式。

## 开发和安装包验收

- 用 npm.cmd run dev:test 启动 Windows 开发测试版。开发版可使用 PATH 中的 PostgreSQL 和 Python，默认会在测试数据目录里初始化独立 PostgreSQL 实例。测试版的数据位于 %LOCALAPPDATA%\ChimonOutreachTest\mail-archive。数据库文件在 postgres\cluster；换机时用「导出邮件备份」，不要复制运行中的物理数据库文件。
- 完整安装包使用正式发行的 PostgreSQL 18 Windows x64 二进制 ZIP 及校验值，和现有 Python 嵌入包一起打包。若 ZIP 没带 Microsoft VC 运行库，用 -VcRuntimeDir 指定 Microsoft 的可再分发 x64 CRT 目录。不要把已安装 PostgreSQL 的 data 或密码文件加入安装包。
- 新机器验收：用普通 Windows 用户安装完整包，断网且没有 Python 或 PostgreSQL；打开「清理邮箱」，导入 EML 并在另一个目录重导；重开平台检查归档保留。再测试已有实例连接与旧库迁移。未打包的单独 EXE 不包含运行时目录。
