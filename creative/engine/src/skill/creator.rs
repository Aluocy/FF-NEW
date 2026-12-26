use crate::model::{ModelMessage, ModelRole};
use crate::skill::{SkillToolDefinition, ToolCall, ToolResult};
use anchor::Result;
use anchor::json::Value;

pub const AGENTIC_SKILL_MAX_STEPS: usize = 10;
pub const AGENTIC_SKILL_MAX_CALLS_PER_STEP: usize = 2;
pub const AGENTIC_SKILL_NO_CALL_MAX_RETRIES: usize = 2;
pub const AGENTIC_SKILL_SCRIPT_TEST_MAX_FAILURES_PER_SCRIPT: usize = 2;

#[allow(async_fn_in_trait)]
pub trait AgenticSkillCreationRuntime {
    async fn select_tool_call_text(&mut self, messages: Vec<ModelMessage>) -> Result<String>;

    async fn execute_tool_call(&mut self, call: ToolCall) -> Result<ToolResult>;

    fn prepare_tool_call(&mut self, call: ToolCall) -> ToolCall {
        call
    }

    fn push_progress_text(&mut self, _text: &str) -> Result<()> {
        Ok(())
    }
}

pub fn build_agentic_skill_loop_system_prompt(
    skill_key: &str,
    tools: &[SkillToolDefinition],
) -> String {
    format!(
        "你正在执行 Agentic Skill 创建流程。当前 Skill 是 `{}`。\n\n{}\n\
每一轮只决定下一批工具调用，不要回答用户问题。\n\
必须按闭环推进：初始化 Skill 目录 -> 写 SKILL.md/scripts/references/assets -> 测试脚本 -> 根据错误修复并重测 -> 校验 -> 注册。\n\
如果脚本测试失败，必须根据 stdout/stderr 修改文件并重测；同一个脚本最多允许失败 {} 次，达到上限后停止创建并返回真实失败原因。\n\
HTTP API 类 Skill 的脚本创建流程必须使用 `generate-http-script`，不要用 `write-skill-file` 手写 `scripts/*.py`；生成后再写 `SKILL.md` 和 `references/api-research.md`，然后只测试一次代表性参数。\n\
非 HTTP 的文件处理、Excel、文档、图片或数据分析类 Skill，必须先用 `write-skill-file` 写入 `SKILL.md` 和至少一个 `scripts/*.py`/`scripts/*.js` 脚本，再调用 `test-skill-script`；只写 `requirements.txt` 不算完成 Skill 文件编写。\n\
只有 validate-skill 成功，且关键脚本 test-skill-script 成功后，才能调用 register-skill。\n\
如果当前正在创建依赖外部 API 的 Skill，在写文件前必须先结合联网搜索、API 文档或公开接口信息确认 API 是否真实可用、参数怎么写、返回格式怎样、错误码是什么；如果信息不够，先把待验证点写进 Skill，而不是擅自改写执行逻辑。\n\
如果所有必要步骤已完成、无法继续，或已经成功注册，输出严格 JSON：{{\"tool_calls\":[]}}。\n\
否则只输出严格 JSON：{{\"tool_calls\":[{{\"tool_name\":\"工具标识\",\"arguments\":{{}}}}]}}。\n\
tool_name 必须从可用工具标识中选择；每轮最多调用 {} 个工具。",
        skill_key,
        crate::skill::format_tools_for_context(tools),
        AGENTIC_SKILL_SCRIPT_TEST_MAX_FAILURES_PER_SCRIPT,
        AGENTIC_SKILL_MAX_CALLS_PER_STEP
    )
}

pub async fn run_agentic_skill_loop<R: AgenticSkillCreationRuntime>(
    runtime: &mut R,
    skill_key: &str,
    tools: &[SkillToolDefinition],
    messages: &[ModelMessage],
    user_query: &str,
) -> Result<Vec<ToolResult>> {
    if tools.is_empty() || user_query.trim().is_empty() {
        return Ok(Vec::new());
    }

    let enabled_tool_keys = tools
        .iter()
        .filter(|tool| tool.enabled)
        .map(|tool| tool.tool_key.as_str())
        .collect::<Vec<_>>();
    if enabled_tool_keys.is_empty() {
        return Ok(Vec::new());
    }

    let mut loop_messages = messages.to_vec();
    loop_messages.push(ModelMessage::text(
        ModelRole::System,
        build_agentic_skill_loop_system_prompt(skill_key, tools),
    ));

    let mut results = Vec::new();
    if skill_creation_requires_api_research(skill_key, user_query)
        && enabled_tool_keys
            .iter()
            .any(|key| *key == "research-skill-api")
    {
        let call = ToolCall {
            tool_name: "research-skill-api".to_string(),
            arguments: serde_json::json!({
                "query": build_skill_api_research_query(user_query),
                "limit": 5,
            }),
        };
        runtime.push_progress_text(&format!(
            "[进行中] {}{}\n",
            agentic_tool_display_name(&call.tool_name),
            agentic_tool_call_detail(&call)
        ))?;
        let result = match runtime.execute_tool_call(call).await {
            Ok(result) => result,
            Err(error) => ToolResult {
                tool_name: "research-skill-api".to_string(),
                success: false,
                content: String::new(),
                error: Some(error.to_string()),
                metadata: serde_json::json!({
                    "skill_key": skill_key,
                    "agentic_loop": true,
                    "api_research": true,
                }),
            },
        };
        runtime.push_progress_text(&format!(
            "[{}] {}{}\n",
            if result.success { "完成" } else { "失败" },
            agentic_tool_display_name(&result.tool_name),
            agentic_tool_result_detail(&result)
        ))?;
        results.push(result.clone());
        loop_messages.push(crate::skill::build_tool_result_message(vec![result]));
        loop_messages.push(ModelMessage::text(
            ModelRole::System,
            "上方是本次 Skill 创建的 API/参数预调研结果。若 Skill 依赖外部 API，必须把可验证结论写入 `references/api-research.md`，并据此编写脚本和测试用例；如果结果不足以确认参数格式，必须在 Skill 中明确待配置/待验证项，不得编造 API 细节。".to_string(),
        ));
    }

    let mut no_call_retries = 0usize;
    let mut pending_script_retest: Option<ToolCall> = None;
    let mut pending_script_retest_ready = false;
    for step_index in 0..AGENTIC_SKILL_MAX_STEPS {
        let had_pending_retest_before_step = pending_script_retest.is_some();
        let forced_tool_calls = if pending_script_retest_ready {
            pending_script_retest.clone().map(|call| {
                pending_script_retest_ready = false;
                let _ = runtime.push_progress_text("[自动推进] 失败脚本已更新，重新测试脚本\n");
                vec![call]
            })
        } else if pending_script_retest.is_none()
            && !has_successful_skill_registration(&results)
            && skill_creation_needs_excel_sales_template(user_query)
            && has_successful_agentic_tool(&results, "init-skill-workspace")
            && !has_successful_script_write(&results)
            && enabled_tool_keys
                .iter()
                .any(|key| *key == "generate-excel-sales-report-script")
        {
            latest_skill_workspace_id(&results).map(|workspace_id| {
                vec![ToolCall {
                    tool_name: "generate-excel-sales-report-script".to_string(),
                    arguments: serde_json::json!({
                        "workspace_id": workspace_id,
                        "script_path": "scripts/generate_sales_report.py",
                    }),
                }]
            })
        } else if pending_script_retest.is_none()
            && !has_successful_skill_registration(&results)
            && has_successful_script_test(&results)
            && !has_successful_skill_validation(&results)
            && enabled_tool_keys.iter().any(|key| *key == "validate-skill")
        {
            latest_skill_workspace_id(&results).map(|workspace_id| {
                vec![ToolCall {
                    tool_name: "validate-skill".to_string(),
                    arguments: serde_json::json!({ "workspace_id": workspace_id }),
                }]
            })
        } else if pending_script_retest.is_none()
            && !has_successful_skill_registration(&results)
            && has_successful_skill_validation(&results)
            && enabled_tool_keys.iter().any(|key| *key == "register-skill")
        {
            latest_skill_workspace_id(&results).map(|workspace_id| {
                vec![ToolCall {
                    tool_name: "register-skill".to_string(),
                    arguments: serde_json::json!({ "workspace_id": workspace_id }),
                }]
            })
        } else {
            None
        };

        let tool_calls = if let Some(tool_calls) = forced_tool_calls {
            tool_calls
        } else {
            let mut step_messages = loop_messages.clone();
            step_messages.push(ModelMessage::text(
                ModelRole::User,
                format!(
                    "第 {} 轮：请根据用户需求和已有工具结果，输出下一批工具调用 JSON。用户需求：{}",
                    step_index + 1,
                    user_query.trim()
                ),
            ));

            let selection_text = runtime.select_tool_call_text(step_messages).await?;

            let mut parsed_tool_calls =
                crate::skill::parse_tool_calls_from_response(&selection_text)
                    .into_iter()
                    .map(normalize_agentic_tool_call)
                    .filter(|call| enabled_tool_keys.iter().any(|key| *key == call.tool_name))
                    .take(AGENTIC_SKILL_MAX_CALLS_PER_STEP)
                    .collect::<Vec<_>>();

            if parsed_tool_calls.is_empty() {
                if !results
                    .iter()
                    .any(|result| result.tool_name == "init-skill-workspace" && result.success)
                    && enabled_tool_keys
                        .iter()
                        .any(|key| *key == "init-skill-workspace")
                {
                    parsed_tool_calls.push(ToolCall {
                        tool_name: "init-skill-workspace".to_string(),
                        arguments: serde_json::json!({
                            "description": user_query.trim(),
                        }),
                    });
                } else if no_call_retries < AGENTIC_SKILL_NO_CALL_MAX_RETRIES
                    && !has_successful_skill_registration(&results)
                {
                    no_call_retries += 1;
                    let next_step_hint = if let Some(failed_write) =
                        latest_failed_write_needing_fix(&results)
                    {
                        let path = result_metadata_str(failed_write, "path").unwrap_or("未知文件");
                        format!(
                            "上一轮写入 `{}` 失败，当前 Skill 不能继续测试或注册。下一轮必须调用 write-skill-file 重新写入 `{}` 的完整修复后内容。失败详情如下：\n{}",
                            path,
                            path,
                            failed_write.content.trim()
                        )
                    } else if has_successful_agentic_tool(&results, "init-skill-workspace")
                        && !has_successful_skill_entry_write(&results)
                    {
                        "已经完成 Skill 目录初始化，但还没有写入 SKILL.md。下一轮必须调用 write-skill-file 写入 SKILL.md；如果这是 Excel、文档、文件处理或数据分析类 Skill，还必须写入 scripts/*.py 或 scripts/*.js 脚本。只写 requirements.txt 不算完成。".to_string()
                    } else if has_successful_skill_entry_write(&results)
                        && !has_successful_script_write(&results)
                        && !has_successful_script_test(&results)
                    {
                        "已经写入 SKILL.md，但还没有写入任何 scripts/*.py、scripts/*.js 或 scripts/*.mjs 脚本。下一轮必须先调用 write-skill-file 写入关键脚本，然后才能调用 test-skill-script。".to_string()
                    } else if has_successful_script_write(&results)
                        && !has_successful_agentic_tool(&results, "test-skill-script")
                    {
                        "已经写入 Skill 文件，但还没有测试脚本。下一轮必须调用 test-skill-script 测试关键脚本。".to_string()
                    } else if has_successful_script_test(&results)
                        && !has_successful_skill_validation(&results)
                    {
                        "脚本已经测试通过。下一轮必须调用 validate-skill。".to_string()
                    } else if has_successful_skill_validation(&results) {
                        "Skill 已经校验通过。下一轮必须调用 register-skill。".to_string()
                    } else {
                        "必须继续执行真实工具调用，不能用文字模拟创建、测试或注册结果。".to_string()
                    };
                    runtime.push_progress_text(&format!(
                        "[等待] 模型未返回工具调用，正在要求继续 ({}/{})\n",
                        no_call_retries, AGENTIC_SKILL_NO_CALL_MAX_RETRIES
                    ))?;
                    loop_messages.push(ModelMessage::text(
                        ModelRole::System,
                        format!(
                            "上一轮没有返回可解析的工具调用 JSON，原始输出如下：\n{}\n\n{}\n请只输出 {{\"tool_calls\":[...]}}，工具名必须使用：research-skill-api、init-skill-workspace、write-skill-file、generate-http-script、read-skill-file、list-skill-files、test-skill-script、validate-skill、register-skill。",
                            selection_text,
                            next_step_hint
                        ),
                    ));
                    continue;
                } else {
                    break;
                }
            }
            parsed_tool_calls
        };
        no_call_retries = 0;

        let mut step_results = Vec::new();
        let mut stop_after_step = false;
        for call in tool_calls {
            let call = runtime.prepare_tool_call(call);
            let executed_call = call.clone();
            let tool_name = call.tool_name.clone();
            runtime.push_progress_text(&format!(
                "[进行中] {}{}\n",
                agentic_tool_display_name(&executed_call.tool_name),
                agentic_tool_call_detail(&executed_call)
            ))?;
            let result = match runtime.execute_tool_call(call).await {
                Ok(result) => result,
                Err(error) => ToolResult {
                    tool_name,
                    success: false,
                    content: String::new(),
                    error: Some(error.to_string()),
                    metadata: serde_json::json!({
                        "skill_key": skill_key,
                        "agentic_loop": true,
                    }),
                },
            };
            runtime.push_progress_text(&format!(
                "[{}] {}{}\n",
                if result.success { "完成" } else { "失败" },
                agentic_tool_display_name(&result.tool_name),
                agentic_tool_result_detail(&result)
            ))?;
            if executed_call.tool_name == "test-skill-script" {
                if result.success {
                    if pending_script_retest
                        .as_ref()
                        .map(|pending| pending_retest_matches_result(pending, &result))
                        .unwrap_or(false)
                    {
                        pending_script_retest = None;
                        pending_script_retest_ready = false;
                    }
                } else {
                    pending_script_retest = Some(executed_call.clone());
                    pending_script_retest_ready = false;
                    let failed_count =
                        failed_script_test_count_for_call(&results, &executed_call) + 1;
                    if failed_count >= AGENTIC_SKILL_SCRIPT_TEST_MAX_FAILURES_PER_SCRIPT {
                        pending_script_retest = None;
                        pending_script_retest_ready = false;
                        stop_after_step = true;
                        runtime.push_progress_text(&format!(
                            "[失败] 同一脚本测试失败已达上限 ({}/{})，停止重试\n",
                            failed_count, AGENTIC_SKILL_SCRIPT_TEST_MAX_FAILURES_PER_SCRIPT
                        ))?;
                    }
                }
            }
            step_results.push(result.clone());
            results.push(result);
        }

        let registered = step_results.iter().any(is_successful_skill_registration);
        let failed_file_writes = step_results
            .iter()
            .filter(|result| {
                matches!(
                    result.tool_name.as_str(),
                    "write-skill-file" | "generate-http-script"
                ) && !result.success
            })
            .cloned()
            .collect::<Vec<_>>();
        let failed_script_tests = step_results
            .iter()
            .filter(|result| result.tool_name == "test-skill-script" && !result.success)
            .cloned()
            .collect::<Vec<_>>();
        loop_messages.push(crate::skill::build_tool_result_message(step_results));
        if had_pending_retest_before_step {
            if let Some(pending_call) = pending_script_retest.as_ref() {
                if results
                    .iter()
                    .rev()
                    .take(AGENTIC_SKILL_MAX_CALLS_PER_STEP)
                    .any(|result| write_result_matches_script_call(result, pending_call))
                {
                    pending_script_retest_ready = true;
                    loop_messages.push(ModelMessage::text(
                        ModelRole::System,
                        "检测到失败脚本已被重新写入。下一步将自动重新执行同一个 test-skill-script，确认脚本真的修好后再继续校验和注册。".to_string(),
                    ));
                }
            }
        }
        if !failed_file_writes.is_empty() && !registered {
            let failure_details = failed_file_writes
                .iter()
                .map(|result| {
                    format!(
                        "工具 `{}` 写入失败：{}\n{}",
                        result.tool_name,
                        result.error.as_deref().unwrap_or("未知错误"),
                        result.content.trim()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            loop_messages.push(ModelMessage::text(
                ModelRole::System,
                format!(
                    "文件写入失败，不能继续测试、校验或注册 Skill。下一轮必须调用 write-skill-file 重新写入失败文件的完整修复后内容；如果失败文件是 Python 脚本，必须修复缩进、函数定义、if/for/try/with 后的代码块和语法错误，确保 py_compile 可通过。\n\n{}",
                    failure_details
                ),
            ));
        }
        if !failed_script_tests.is_empty() && !registered {
            let missing_script_failures = failed_script_tests
                .iter()
                .filter(|result| {
                    result
                        .error
                        .as_deref()
                        .unwrap_or("")
                        .contains("脚本文件不存在")
                        || result.content.contains("脚本文件不存在")
                })
                .cloned()
                .collect::<Vec<_>>();
            let failure_details = failed_script_tests
                .iter()
                .map(|result| {
                    format!(
                        "工具 `{}` 失败：{}\n{}",
                        result.tool_name,
                        result.error.as_deref().unwrap_or("未知错误"),
                        result.content.trim()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            let instruction = if missing_script_failures.is_empty() {
                "脚本测试失败，不能注册 Skill，也不能重复提交同一个坏脚本。下一轮必须先调用 read-skill-file 读取失败脚本，再调用 write-skill-file 写入完整修复后的文件，随后重新调用 test-skill-script。重点检查语法、缩进、空格、依赖、脚本路径和命令行参数。"
            } else {
                "脚本测试失败，因为目标脚本文件还不存在。下一轮必须先调用 write-skill-file 写入完整脚本文件；如果这是 HTTP API 类 Skill，则调用 generate-http-script 生成 scripts/*.py。脚本文件存在并通过语法检查后，才能重新调用 test-skill-script。"
            };
            loop_messages.push(ModelMessage::text(
                ModelRole::System,
                format!("{}\n\n{}", instruction, failure_details),
            ));
        }
        if stop_after_step {
            break;
        }
        if registered {
            break;
        }
    }

    if pending_script_retest.is_none()
        && !has_successful_skill_registration(&results)
        && enabled_tool_keys.iter().any(|key| *key == "register-skill")
    {
        if let Some(workspace_id) = latest_skill_workspace_id(&results) {
            if has_successful_script_test(&results)
                && !has_successful_skill_validation(&results)
                && enabled_tool_keys.iter().any(|key| *key == "validate-skill")
            {
                let call = ToolCall {
                    tool_name: "validate-skill".to_string(),
                    arguments: serde_json::json!({ "workspace_id": workspace_id.clone() }),
                };
                runtime.push_progress_text(&format!(
                    "[进行中] {}{}\n",
                    agentic_tool_display_name(&call.tool_name),
                    agentic_tool_call_detail(&call)
                ))?;
                let tool_name = call.tool_name.clone();
                let prepared_call = runtime.prepare_tool_call(call);
                let result = match runtime.execute_tool_call(prepared_call).await {
                    Ok(result) => result,
                    Err(error) => ToolResult {
                        tool_name,
                        success: false,
                        content: String::new(),
                        error: Some(error.to_string()),
                        metadata: serde_json::json!({
                            "skill_key": skill_key,
                            "agentic_loop": true,
                            "auto_finalize": true,
                        }),
                    },
                };
                runtime.push_progress_text(&format!(
                    "[{}] {}{}\n",
                    if result.success { "完成" } else { "失败" },
                    agentic_tool_display_name(&result.tool_name),
                    agentic_tool_result_detail(&result)
                ))?;
                results.push(result);
            }

            if has_successful_skill_validation(&results)
                && !has_successful_skill_registration(&results)
            {
                let call = ToolCall {
                    tool_name: "register-skill".to_string(),
                    arguments: serde_json::json!({ "workspace_id": workspace_id }),
                };
                runtime.push_progress_text(&format!(
                    "[进行中] {}{}\n",
                    agentic_tool_display_name(&call.tool_name),
                    agentic_tool_call_detail(&call)
                ))?;
                let tool_name = call.tool_name.clone();
                let prepared_call = runtime.prepare_tool_call(call);
                let result = match runtime.execute_tool_call(prepared_call).await {
                    Ok(result) => result,
                    Err(error) => ToolResult {
                        tool_name,
                        success: false,
                        content: String::new(),
                        error: Some(error.to_string()),
                        metadata: serde_json::json!({
                            "skill_key": skill_key,
                            "agentic_loop": true,
                            "auto_finalize": true,
                        }),
                    },
                };
                runtime.push_progress_text(&format!(
                    "[{}] {}{}\n",
                    if result.success { "完成" } else { "失败" },
                    agentic_tool_display_name(&result.tool_name),
                    agentic_tool_result_detail(&result)
                ))?;
                results.push(result);
            }
        }
    }

    Ok(results)
}

pub fn should_use_agentic_skill_loop(skill_key: &str, tools: &[SkillToolDefinition]) -> bool {
    skill_key.trim().eq_ignore_ascii_case("skill-creator")
        || tools.iter().any(|tool| {
            matches!(
                tool.handler_name.as_str(),
                "skill_workspace_init"
                    | "skill_fs_write"
                    | "skill_fs_read"
                    | "skill_fs_list"
                    | "skill_workspace_test_script"
                    | "skill_validate"
                    | "skill_register"
            )
        })
}

pub fn is_successful_skill_registration(result: &ToolResult) -> bool {
    if !result.success || result.tool_name != "register-skill" {
        return false;
    }
    result
        .metadata
        .get("registered")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

pub fn has_successful_skill_registration(results: &[ToolResult]) -> bool {
    results.iter().any(is_successful_skill_registration)
}

pub fn is_successful_skill_validation(result: &ToolResult) -> bool {
    result.success && result.tool_name == "validate-skill"
}

pub fn has_successful_skill_validation(results: &[ToolResult]) -> bool {
    results.iter().any(is_successful_skill_validation)
}

pub fn has_successful_script_test(results: &[ToolResult]) -> bool {
    results
        .iter()
        .any(|result| result.tool_name == "test-skill-script" && result.success)
}

pub fn skill_creation_needs_excel_sales_template(user_query: &str) -> bool {
    let normalized = user_query.trim().to_ascii_lowercase();
    (normalized.contains("excel") || normalized.contains("xlsx") || normalized.contains("表格"))
        && (normalized.contains("销售") || normalized.contains("sales"))
        && (normalized.contains("分析")
            || normalized.contains("报告")
            || normalized.contains("图表"))
}

pub fn result_metadata_str<'a>(result: &'a ToolResult, key: &str) -> Option<&'a str> {
    result
        .metadata
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn tool_call_argument_str<'a>(call: &'a ToolCall, key: &str) -> Option<&'a str> {
    call.arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn normalize_skill_relative_path(path: &str) -> String {
    path.trim().replace('\\', "/")
}

pub fn write_result_matches_script_call(result: &ToolResult, call: &ToolCall) -> bool {
    if !matches!(
        result.tool_name.as_str(),
        "write-skill-file" | "generate-http-script"
    ) || !result.success
    {
        return false;
    }
    let Some(written_path) = result_metadata_str(result, "path") else {
        return false;
    };
    let Some(script_path) = tool_call_argument_str(call, "script_path") else {
        return false;
    };
    normalize_skill_relative_path(written_path) == normalize_skill_relative_path(script_path)
}

pub fn pending_retest_matches_result(call: &ToolCall, result: &ToolResult) -> bool {
    let Some(call_workspace_id) = tool_call_argument_str(call, "workspace_id") else {
        return false;
    };
    let Some(result_workspace_id) = result_metadata_str(result, "workspace_id") else {
        return false;
    };
    if call_workspace_id != result_workspace_id {
        return false;
    }

    let Some(call_script_path) = tool_call_argument_str(call, "script_path") else {
        return false;
    };
    let Some(result_script_path) = result_metadata_str(result, "script_path") else {
        return false;
    };
    normalize_skill_relative_path(call_script_path)
        == normalize_skill_relative_path(result_script_path)
}

pub fn failed_script_test_count_for_call(results: &[ToolResult], call: &ToolCall) -> usize {
    results
        .iter()
        .filter(|result| result.tool_name == "test-skill-script" && !result.success)
        .filter(|result| pending_retest_matches_result(call, result))
        .count()
}

pub fn latest_skill_workspace_id(results: &[ToolResult]) -> Option<String> {
    results
        .iter()
        .rev()
        .find_map(|result| result_metadata_str(result, "workspace_id").map(ToString::to_string))
}

pub fn normalize_agentic_tool_call(mut call: ToolCall) -> ToolCall {
    let normalized = call.tool_name.trim().to_ascii_lowercase().replace('_', "-");
    call.tool_name = match normalized.as_str() {
        "web-search" | "research-api" | "research-skill" | "research-skill-api" => {
            "research-skill-api"
        }
        "init-skill" | "init-skill-directory" | "init-skill-workspace" | "skill-workspace-init" => {
            "init-skill-workspace"
        }
        "write-file" | "write-skill" | "write-skill-file" | "skill-fs-write" => "write-skill-file",
        "generate-http-script"
        | "generate-http-get-script"
        | "http-script"
        | "skill-http-script-template" => "generate-http-script",
        "generate-excel-sales-report-script"
        | "excel-sales-report-script"
        | "generate-excel-script" => "generate-excel-sales-report-script",
        "read-file" | "read-skill" | "read-skill-file" | "skill-fs-read" => "read-skill-file",
        "list-files" | "list-skill" | "list-skill-files" | "skill-fs-list" => "list-skill-files",
        "test-script" | "test-skill" | "test-skill-script" | "skill-workspace-test-script" => {
            "test-skill-script"
        }
        "validate" | "validate-skill" | "skill-validate" => "validate-skill",
        "register" | "register-skill" | "skill-register" => "register-skill",
        _ => call.tool_name.trim(),
    }
    .to_string();

    if call.tool_name == "write-skill-file" {
        if let Some(object) = call.arguments.as_object_mut() {
            if !object.contains_key("path") {
                if let Some(value) = object
                    .get("file_path")
                    .or_else(|| object.get("relative_path"))
                    .or_else(|| object.get("filename"))
                    .cloned()
                {
                    object.insert("path".to_string(), value);
                }
            }
        }
    }
    call
}

pub fn has_successful_agentic_tool(results: &[ToolResult], tool_name: &str) -> bool {
    results
        .iter()
        .any(|result| result.tool_name == tool_name && result.success)
}

pub fn has_successful_skill_entry_write(results: &[ToolResult]) -> bool {
    latest_successful_write_for_path(results, "SKILL.md").is_some()
}

pub fn has_successful_script_write(results: &[ToolResult]) -> bool {
    results.iter().any(|result| {
        matches!(
            result.tool_name.as_str(),
            "write-skill-file" | "generate-http-script"
        ) && result.success
            && result_metadata_str(result, "path")
                .map(normalize_skill_relative_path)
                .is_some_and(|path| {
                    path.starts_with("scripts/")
                        && matches!(
                            path.rsplit('.').next().unwrap_or_default(),
                            "py" | "js" | "mjs"
                        )
                })
    })
}

pub fn latest_successful_write_for_path<'a>(
    results: &'a [ToolResult],
    target_path: &str,
) -> Option<&'a ToolResult> {
    let normalized_target = normalize_skill_relative_path(target_path);
    results.iter().rev().find(|result| {
        matches!(
            result.tool_name.as_str(),
            "write-skill-file" | "generate-http-script"
        ) && result.success
            && result_metadata_str(result, "path")
                .map(normalize_skill_relative_path)
                .is_some_and(|path| path == normalized_target)
    })
}

pub fn latest_failed_write_needing_fix(results: &[ToolResult]) -> Option<&ToolResult> {
    let failed = results.iter().rev().find(|result| {
        matches!(
            result.tool_name.as_str(),
            "write-skill-file" | "generate-http-script"
        ) && !result.success
    })?;
    let failed_path = result_metadata_str(failed, "path")?;
    let later_success = latest_successful_write_for_path(results, failed_path)?;
    let failed_index = results
        .iter()
        .position(|result| std::ptr::eq(result, failed))?;
    let success_index = results
        .iter()
        .position(|result| std::ptr::eq(result, later_success))?;
    if success_index > failed_index {
        None
    } else {
        Some(failed)
    }
}

pub fn agentic_tool_display_name(tool_name: &str) -> &'static str {
    match tool_name {
        "web_search" => "调研 API 和参数",
        "research-skill-api" => "调研 API 和参数",
        "init-skill-workspace" => "准备 Skill 目录",
        "write-skill-file" => "写入 Skill 文件",
        "generate-http-script" => "生成 HTTP 请求脚本",
        "generate-excel-sales-report-script" => "生成 Excel 销售分析脚本",
        "read-skill-file" => "读取 Skill 文件",
        "list-skill-files" => "检查 Skill 文件",
        "test-skill-script" => "测试脚本",
        "validate-skill" => "校验 Skill 结构",
        "register-skill" => "注册 Skill",
        _ => "执行 Skill 创建工具",
    }
}

pub fn agentic_tool_call_detail(call: &ToolCall) -> String {
    let mut details = Vec::new();
    for key in ["workspace_id", "path", "script_path", "skill_key", "method"] {
        if let Some(value) = tool_call_argument_str(call, key) {
            details.push(format!("{}={}", key, value));
        }
    }
    if details.is_empty() {
        String::new()
    } else {
        format!(" ({})", details.join(", "))
    }
}

pub fn agentic_tool_result_detail(result: &ToolResult) -> String {
    let mut details = Vec::new();
    for key in ["workspace_id", "path", "script_path", "skill_key"] {
        if let Some(value) = result_metadata_str(result, key) {
            details.push(format!("{}={}", key, value));
        }
    }
    if let Some(error) = result
        .error
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        details.push(format!("error={}", error));
    }
    if !result.success {
        if let Ok(value) = serde_json::from_str::<Value>(&result.content) {
            let stderr = value
                .get("stderr")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let stdout = value
                .get("stdout")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if let Some(output) = stderr.or(stdout) {
                let excerpt = output
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" | ");
                if !excerpt.is_empty() {
                    let excerpt = excerpt.chars().take(240).collect::<String>();
                    details.push(format!("detail={}", excerpt));
                }
            }
        }
    }
    if details.is_empty() {
        String::new()
    } else {
        format!(" ({})", details.join(", "))
    }
}

pub fn skill_creation_requires_api_research(skill_key: &str, user_query: &str) -> bool {
    if !skill_key.trim().eq_ignore_ascii_case("skill-creator") {
        return false;
    }
    let normalized = user_query.trim().to_ascii_lowercase();
    [
        "api",
        "http",
        "接口",
        "实时",
        "联网",
        "查询",
        "搜索",
        "新闻",
        "热点",
        "天气",
        "时间",
        "几点",
        "赛事",
        "股票",
        "汇率",
        "网页",
        "网站",
        "二维码",
        "qr",
    ]
    .iter()
    .any(|keyword| normalized.contains(keyword))
}

pub fn build_skill_api_research_query(user_query: &str) -> String {
    format!(
        "{} API docs parameters parameter locations path query header body exact value format sample values example request response error authentication",
        user_query.trim()
    )
}

pub fn build_agentic_skill_incomplete_reply(results: &[ToolResult]) -> String {
    if results.is_empty() {
        return "Skill 创建尚未完成：本轮没有产生任何真实工具调用，因此没有创建 Skill 目录、写入文件或注册 Skill。请重新发起创建请求；系统会要求创建器输出严格的工具调用 JSON，不能用文字模拟注册结果。".to_string();
    }

    let details = results
        .iter()
        .rev()
        .take(6)
        .map(|result| {
            let status = if result.success { "成功" } else { "失败" };
            let error = result.error.as_deref().unwrap_or("").trim();
            let workspace_id = result_metadata_str(result, "workspace_id")
                .map(|value| format!("；workspace_id: `{}`", value))
                .unwrap_or_default();
            let mut line = if error.is_empty() {
                format!("- `{}`：{}{}", result.tool_name, status, workspace_id)
            } else {
                format!(
                    "- `{}`：{}，{}{}",
                    result.tool_name, status, error, workspace_id
                )
            };
            if !result.success {
                let content_excerpt = result.content.trim().chars().take(700).collect::<String>();
                if !content_excerpt.is_empty() {
                    line.push_str("\n  失败详情摘录：");
                    line.push_str(&content_excerpt);
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "Skill 创建尚未完成：没有检测到真实的 `register-skill` 成功结果，所以当前 Skill 还没有注册到列表中。\n\n已执行的最近步骤：\n{}\n\n请继续创建或重新发起创建请求；只有工具结果中出现 `register-skill` 成功，才算真正保存并启用。",
        details
    )
}
