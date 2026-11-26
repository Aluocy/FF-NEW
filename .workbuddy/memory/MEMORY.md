# CHIMON 开发信工作台 · 项目约定

- 项目路径：`D:/FF/email`，Tauri 2 + Vue 3 + Rust + SQLite，Windows 单机版。
- 用户要求：如果为了排查/验证打开浏览器新页面或标签页，必须及时关闭，不能让页面累积。
- 开发流程：用户要求「先给方案，确认后再改代码」；改动优先在开发模式本机验证，确认跑通前不要构建分发安装包。
- 核心流程：导入 Excel（B 列公司名、N 列源头文件，表头自动识别）→ 按公司归并 → Chrome 扩展查 JC/WCA 资料（名录页 + 详情页两个复用标签，查完即关）→ 调模型生成正文/标题 → 写回 SQLite → 导出 Excel。
- 生成信必备内容：参考内置 `resources/template.docx` 与 `resources/routes.txt`；需含自营航司/具体航线、合作客户 SINOPEC/TEBA/CRRC、官网 www.chimon.com.cn；禁止在结尾附加 `Best regards, / Zeya / CHIMON International Logistics` 签名块（开头自我介绍可保留）。
