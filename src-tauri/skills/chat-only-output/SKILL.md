---
name: chat-only-output
description: Enforce chat-only delivery when the user explicitly asks not to change or generate files and wants results shown directly in the conversation. Trigger on phrases such as "不用改文件或生成文件", "直接在聊天窗口展示", "不要写/生成文件", "只在对话里给我", "chat only", "no files please", or any equivalent request to avoid file creation while still producing the full answer inline.
agent_created: true
---

# Chat Only Output

## Overview

This skill governs requests where the desired deliverable is the answer itself in the chat window, not a file. Apply it whenever the user says not to change or generate files, or asks to show the result directly in the conversation. The complete result goes into the reply; nothing is created, modified, or saved on disk.

## Core Rules

1. **Output the full result inline.** Put the entire answer in the chat reply, using Markdown, tables, code blocks, and section headings as needed. Do not shorten or replace the answer with a promise to deliver it later or elsewhere.
2. **Create no files.** Do not create, write, edit, rename, move, or delete files or directories. Do not use file-writing tools, file-generation tools, or any tool whose purpose is to save a deliverable locally.
3. **Generate no artifacts.** Do not produce .docx, .xlsx, .pptx, .pdf, .html files, images on disk, or other downloadable deliverables. Do not call file presentation tools or attach generated files. Inline chat visuals that render in the conversation are acceptable only when they add real value and require no saved file.
4. **Use no temporary files.** Do not write scratch scripts, intermediate data, or logs to disk. Perform all computation, analysis, and drafting within the conversation context.
5. **Read-only access to existing files is allowed** when the user supplies a file to analyze: inspect it without changing it. If the task genuinely cannot be completed without writing a file, state the limitation briefly and ask for permission before taking any file action.
6. **Never claim a file was produced.** Do not mention file paths or present files as deliverables when this skill is active.

## Examples

- User: "帮我分析这段文案，不用改文件或生成文件，直接在聊天窗口展示给我" → Reply with the complete analysis in the chat message; write nothing to disk.
- User: "把对比结果发我，不要生成 Excel" → Render the comparison as a Markdown table in the reply, with no workbook created.
- User: "只在对话里给我代码，别存文件" → Paste the full code in a fenced code block in the reply.
- User: "不要写文件，做一份图表" → Render an inline chart in the chat if useful; do not save an image or HTML file.

## Scope Notes

- This skill controls delivery format only; all other user requirements still apply in full.
- A request to create or edit a skill, or an explicit later instruction to save a file, overrides chat-only mode for that specific file operation. Confirm the switch implicitly by doing only the requested file action and keeping the rest of the answer inline.
