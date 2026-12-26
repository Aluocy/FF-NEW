# 作图与视频 · Windows 工作台集成

本目录保留从旧映序画布迁入的前端、Rust API 和 Worker、生产模块及媒体处理。工作台桌面入口在 ../src/CreativeDesk.vue，生命周期和备份在 ../src-tauri/src/creative.rs。旧独立部署的 Conda、Redis、开发脚本和数据不属于此包。

从工作台仓库根目录用 PowerShell 7 运行 ./tools/Stage-CreativeRuntime.ps1。制作画布由 Rust API 通过随机本机端口提供；API 和 Worker 共享工作台内置的创作 PostgreSQL。Python 媒体处理通过进程输入和输出工作，自己安装的 FFmpeg 可按路径选择。

用户操作、备份、迁移和升级见 [作图与视频](../docs/CREATIVE_STUDIO.md)。模型参数见 [模型接入](../docs/CREATIVE_MODELS.md)。验收可从工作台根目录运行 node tests/creative-desktop-smoke.mjs，再用隔离 Windows 环境实测安装和桌面窗口。
