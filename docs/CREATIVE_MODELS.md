# 作图与视频：接入自己的模型

各栏未配置时默认沿用开发信的服务地址。每栏分别保存自己的 API Key；已有的地址和 Key 会保留。连接测试使用模型查询接口核对所选模型和该栏 Key。生图、视频、配音的生成选项只在实际生成时使用。

主窗口进入「连接与设置 → 模型连接」，展开要用的模型。每项都按「服务地址与 Key → 保存 Key → 刷新模型列表或手填模型 ID → 保存模型 → 测试连接」操作。测试按钮会说明还缺哪一步；仍可在视频画布管理创作专用选项。作品和素材保存在本机，提交联网生成时只发送这次任务使用的提示词和选中的素材。

| 用途 | 配置 |
| --- | --- |
| 文本、编剧与分镜 | Base URL、模型 ID、API Key；按供应商要求选择 Responses 或 Chat Completions。使用参考图时选择支持视觉输入的模型。 |
| 作图 | 模型 ID、Base URL、API Key。文生图使用 /images/generations；参考图、重绘和扩图使用 /images/edits。服务须支持对应接口，并返回 PNG 的 data[0].b64_json 或可直接下载的 PNG 地址。遮罩透明的部分为编辑区。 |
| 视频 | 模型和异步任务适配。按供应商实际协议配置提交、查询、任务 ID、状态与成品路径；当前适配以 Bearer Key 认证。 |
| 配音 | 使用本机 Windows 语音，或填写支持该 TTS 适配的服务地址、模型、声音和 Key。 |

保存后界面只提示 Key 是否已保存。更换供应商时应输入该供应商的 Key，重新试一次生成。迁移会保留原来已经配置的创作模型。开发信、询盘填充、文字扫描和创作画布的配置相互独立。

创作备份 ZIP 包含数据库里的模型配置及 Key，按企业凭据的方式存放。只导入自己或可信同事从旧工作台导出的备份。

### 配置异步视频接口

根据你的服务商文档填写 JSON，以下为结构示例，地址和响应字段需要改成实际值：

~~~json
{
  "submitPath": "/video/create",
  "statusPath": "/video/tasks/{id}",
  "idPath": "data.id",
  "statePath": "data.status",
  "urlPath": "data.result.url",
  "successStates": [
    "succeeded"
  ],
  "failureStates": [
    "failed",
    "cancelled"
  ],
  "body": {
    "model": "{{model}}",
    "prompt": "{{prompt}}",
    "duration": "{{duration}}",
    "first_frame": "{{imageDataUrl}}"
  }
}
~~~

适配会把路径附在服务地址之后；响应路径用点号访问嵌套字段。使用首帧时必须在请求体保留 {{imageDataUrl}}，否则工作台会拒绝悄悄忽略参考图。示例不会发送请求；保存后可在视频画布用一镜做小额测试。

返回 [作图与视频指南](CREATIVE_STUDIO.md)。
