pub mod protocol;
pub mod tools;

use include_dir::Dir;
use protocol::{JsonRpcRequest, JsonRpcResponse, ToolCallResult, ToolDefinition};
use serde::Serialize;
use serde_json::Value;
use std::io::{self, BufRead, Write};

#[derive(Serialize)]
struct EmptyCapabilities {}

#[derive(Serialize)]
struct ServerCapabilities {
    tools: EmptyCapabilities,
}

#[derive(Serialize)]
struct ServerInfo<'a> {
    name: &'static str,
    version: &'a str,
}

#[derive(Serialize)]
struct InitializeResult<'a> {
    #[serde(rename = "protocolVersion")]
    protocol_version: &'static str,
    capabilities: ServerCapabilities,
    #[serde(rename = "serverInfo")]
    server_info: ServerInfo<'a>,
}

#[derive(Serialize)]
struct ToolsListResult {
    tools: Vec<ToolDefinition>,
}

pub fn run_mcp_server(skill_dir: &'static Dir<'static>, version: &str) -> io::Result<()> {
    eprintln!(
        "🦀 Starting rust-shapeshift MCP Server v{} over stdio...",
        version
    );

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut stdin_reader = stdin.lock();
    let mut stdout_writer = stdout.lock();

    let mut line = String::new();
    while stdin_reader.read_line(&mut line)? > 0 {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            line.clear();
            continue;
        }

        let request: Result<JsonRpcRequest, _> = serde_json::from_str(trimmed);
        match request {
            Ok(req) => {
                if let Some(resp) = handle_request(req, skill_dir, version) {
                    let out_json = serde_json::to_string(&resp)
                        .unwrap_or_else(|_| "{\"jsonrpc\":\"2.0\",\"error\":{\"code\":-32603,\"message\":\"Internal error\"}}".to_string());
                    writeln!(stdout_writer, "{}", out_json)?;
                    stdout_writer.flush()?;
                }
            }
            Err(e) => {
                let err_resp = JsonRpcResponse::error(None, -32700, format!("Parse error: {e}"));
                let out_json = serde_json::to_string(&err_resp)
                    .unwrap_or_else(|_| "{\"jsonrpc\":\"2.0\",\"error\":{\"code\":-32700,\"message\":\"Parse error\"}}".to_string());
                writeln!(stdout_writer, "{}", out_json)?;
                stdout_writer.flush()?;
            }
        }

        line.clear();
    }

    eprintln!("🔌 Stdio stream closed. Shutting down MCP server.");
    Ok(())
}

fn handle_request(req: JsonRpcRequest, skill_dir: &Dir, version: &str) -> Option<JsonRpcResponse> {
    let method = req.method.as_str();

    match method {
        "initialize" => Some(JsonRpcResponse::success_typed(
            req.id,
            InitializeResult {
                protocol_version: "2024-11-05",
                capabilities: ServerCapabilities {
                    tools: EmptyCapabilities {},
                },
                server_info: ServerInfo {
                    name: "rust-shapeshift",
                    version,
                },
            },
        )),

        "notifications/initialized" => {
            // Notification: client acknowledging initialization. No response needed.
            None
        }

        "ping" => Some(JsonRpcResponse::success_typed(req.id, EmptyCapabilities {})),

        "tools/list" => Some(JsonRpcResponse::success_typed(
            req.id,
            ToolsListResult {
                tools: tools::get_tool_definitions(),
            },
        )),

        "tools/call" => {
            let params = req.params.unwrap_or(Value::Null);
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let arguments = params.get("arguments").unwrap_or(&Value::Null);

            let tool_result = tools::execute_tool(tool_name, arguments, skill_dir);
            let resp = match serde_json::to_value(&tool_result) {
                Ok(val) => JsonRpcResponse::success(req.id, val),
                Err(e) => JsonRpcResponse::success_typed(
                    req.id,
                    ToolCallResult::error(format!("Failed to serialize tool result: {e}")),
                ),
            };
            Some(resp)
        }

        _ => {
            // Return method not found if an ID is present (not a notification)
            if req.id.is_some() {
                Some(JsonRpcResponse::error(
                    req.id,
                    -32601,
                    format!("Method not found: '{}'", req.method),
                ))
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use include_dir::include_dir;
    use serde_json::json;

    static TEST_SKILL_DIR: Dir = include_dir!("$CARGO_MANIFEST_DIR/skills/rust-shapeshift");

    #[test]
    fn test_mcp_initialize_and_notifications() {
        let init_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "initialize".to_string(),
            params: None,
        };
        let resp = handle_request(init_req, &TEST_SKILL_DIR, env!("CARGO_PKG_VERSION")).unwrap();
        let result = resp.result.unwrap();
        assert_eq!(result["serverInfo"]["name"], "rust-shapeshift");
        assert_eq!(result["protocolVersion"], "2024-11-05");

        let notif_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: None,
            method: "notifications/initialized".to_string(),
            params: None,
        };
        assert!(handle_request(notif_req, &TEST_SKILL_DIR, env!("CARGO_PKG_VERSION")).is_none());
    }

    #[test]
    fn test_mcp_tools_list_call_and_unknown_method() {
        let list_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/list".to_string(),
            params: None,
        };
        let list_resp =
            handle_request(list_req, &TEST_SKILL_DIR, env!("CARGO_PKG_VERSION")).unwrap();
        let tools = list_resp.result.unwrap()["tools"].as_array().unwrap().len();
        assert_eq!(tools, 16);

        let call_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(3)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "tune_allocator_env",
                "arguments": {}
            })),
        };
        let call_resp =
            handle_request(call_req, &TEST_SKILL_DIR, env!("CARGO_PKG_VERSION")).unwrap();
        let text = call_resp.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.contains("diagnostic_questions"));

        let slop_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(4)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "detect_anti_slop",
                "arguments": {
                    "code_snippet": "pub fn f(x: Option<u8>) -> u8 { x.unwrap() }"
                }
            })),
        };
        let slop_resp =
            handle_request(slop_req, &TEST_SKILL_DIR, env!("CARGO_PKG_VERSION")).unwrap();
        let slop_text = slop_resp.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(slop_text.contains("unwrap_expect_count"));

        let bad_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(5)),
            method: "unknown/method".to_string(),
            params: None,
        };
        let bad_resp = handle_request(bad_req, &TEST_SKILL_DIR, env!("CARGO_PKG_VERSION")).unwrap();
        assert_eq!(bad_resp.error.unwrap().code, -32601);
    }
}
