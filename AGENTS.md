# CHIMON 开发信工作台

- 按用户约定，功能修改和复测优先在 `D:\FF\email-test` 的 `test` 或基于它的功能分支进行。
- 用户要求打开工作台时，直接打开 `D:\FF\email-test\src-tauri\target\release\chimon-outreach.exe` 测试版。用 `npm.cmd run dev:test` 开发调试，用 `npm.cmd run build:test` 更新独立测试 EXE。测试使用 `%LOCALAPPDATA%\ChimonOutreachTest` 和测试 Chrome 扩展。
- 生产工作目录是 `D:\FF\email`。用户确认要发布的版本后，再按验收提交准备生产更新。
- 测试数据准备、导入、导出和 Chrome 扩展注册均使用测试环境。流程见 [测试与发布](docs/TEST_AND_RELEASE.md)。

- 日常开发和验收使用 `npm.cmd run dev:test`。只有用户明确确认了待验收的版本并要求打包时，才运行 `build:test` 或其他打包命令。

- 按用户最新约定，修改先仅在 Windows 测试版开发和复测。等用户明确同意同步后，再更新日用开发版、手机网页、手机 App 和微信小程序，并分别验证。共享数据规则集中在服务端；对桌面独有操作给手机端明确的处理方式。参见 [移动端测试与发布](docs/MOBILE_TEST.md)。
