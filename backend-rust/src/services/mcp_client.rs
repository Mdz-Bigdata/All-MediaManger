use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

pub struct MCPClient;

impl MCPClient {
    pub fn new() -> Self {
        Self
    }

    pub async fn list_tools_from_config(
        &self,
        mcp_configs: &[(String, String, String)],
    ) -> Vec<Value> {
        let mut all_tools = Vec::new();

        for (_name, install_type, config_json) in mcp_configs {
            match install_type.as_str() {
                "npm" | "json" => {
                    if let Ok(config) = serde_json::from_str::<Value>(config_json) {
                        if let Some(servers) = config.get("mcpServers").and_then(|v| v.as_object())
                        {
                            for (server_name, server_config) in servers {
                                let tools = self
                                    .discover_tools(server_name, server_config)
                                    .await
                                    .unwrap_or_default();
                                all_tools.extend(tools);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        all_tools
    }

    async fn discover_tools(
        &self,
        server_name: &str,
        config: &Value,
    ) -> Result<Vec<Value>, String> {
        let command = config.get("command").and_then(|v| v.as_str()).unwrap_or("npx");
        let args = config
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        self.run_list_tools_stdio(server_name, command, &args).await
    }

    async fn run_list_tools_stdio(
        &self,
        server_name: &str,
        command: &str,
        args: &[String],
    ) -> Result<Vec<Value>, String> {
        let mut child = Command::new(command)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to start MCP server '{}': {}", server_name, e))?;

        let init_request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "All-MediaManager", "version": "1.0.0"}
            }
        });

        let tools_request = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        });

        if let Some(mut stdin) = child.stdin.take() {
            let init_msg = format!(
                "Content-Length: {}\r\n\r\n{}",
                init_request.to_string().len(),
                init_request.to_string()
            );
            let _ = stdin.write_all(init_msg.as_bytes()).await;
            let _ = stdin.flush().await;

            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

            let tools_msg = format!(
                "Content-Length: {}\r\n\r\n{}",
                tools_request.to_string().len(),
                tools_request.to_string()
            );
            let _ = stdin.write_all(tools_msg.as_bytes()).await;
            let _ = stdin.flush().await;
        }

        let tools = if let Some(stdout) = child.stdout.take() {
            let mut reader = BufReader::new(stdout);
            let mut tools = Vec::new();

            let _ = tokio::time::timeout(tokio::time::Duration::from_secs(10), async {
                loop {
                    let mut header_line = String::new();
                    match reader.read_line(&mut header_line).await {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }

                    let content_length = if header_line.starts_with("Content-Length:") {
                        header_line
                            .split(':')
                            .nth(1)
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    } else {
                        continue;
                    };

                    let mut empty_line = String::new();
                    match reader.read_line(&mut empty_line).await {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }

                    if let Some(len) = content_length {
                        let mut buf = vec![0u8; len];
                        if reader.read_exact(&mut buf).await.is_ok() {
                            let body = String::from_utf8_lossy(&buf);
                            if let Ok(resp) = serde_json::from_str::<Value>(&body) {
                                if resp.get("id").and_then(|v| v.as_i64()) == Some(2) {
                                    if let Some(tool_list) =
                                        resp.pointer("/result/tools").and_then(|v| v.as_array())
                                    {
                                        for tool in tool_list {
                                            let tool_name = tool
                                                .get("name")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("unknown");
                                            let tool_desc = tool
                                                .get("description")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("");
                                            let input_schema =
                                                tool.get("inputSchema").cloned().unwrap_or(json!({}));
                                            tools.push(json!({
                                                "name": format!("mcp__{}__{}", server_name, tool_name),
                                                "description": tool_desc,
                                                "inputSchema": input_schema,
                                                "mcp_server": server_name,
                                                "original_name": tool_name,
                                            }));
                                        }
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
            })
            .await;

            tools
        } else {
            vec![]
        };

        let _ = child.kill().await;
        Ok(tools)
    }

    pub async fn execute_tool(
        &self,
        mcp_configs: &[(String, String, String)],
        server_name: &str,
        tool_name: &str,
        arguments: &Value,
    ) -> Result<String, String> {
        for (_config_name, _install_type, config_json) in mcp_configs {
            if let Ok(config) = serde_json::from_str::<Value>(config_json) {
                if let Some(servers) = config.get("mcpServers").and_then(|v| v.as_object()) {
                    if let Some(server_config) = servers.get(server_name) {
                        let command = server_config
                            .get("command")
                            .and_then(|v| v.as_str())
                            .unwrap_or("npx");
                        let args = server_config
                            .get("args")
                            .and_then(|v| v.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_str().map(String::from))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();

                        return self
                            .run_tool_stdio(server_name, command, &args, tool_name, arguments)
                            .await;
                    }
                }
            }
        }

        Err(format!("MCP server '{}' not found", server_name))
    }

    async fn run_tool_stdio(
        &self,
        server_name: &str,
        command: &str,
        args: &[String],
        tool_name: &str,
        arguments: &Value,
    ) -> Result<String, String> {
        let mut child = Command::new(command)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to start MCP server '{}': {}", server_name, e))?;

        let init_request = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "All-MediaManager", "version": "1.0.0"}
            }
        });

        let call_request = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": tool_name,
                "arguments": arguments,
            }
        });

        if let Some(mut stdin) = child.stdin.take() {
            let init_msg = format!(
                "Content-Length: {}\r\n\r\n{}",
                init_request.to_string().len(),
                init_request.to_string()
            );
            let _ = stdin.write_all(init_msg.as_bytes()).await;
            let _ = stdin.flush().await;

            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

            let call_msg = format!(
                "Content-Length: {}\r\n\r\n{}",
                call_request.to_string().len(),
                call_request.to_string()
            );
            let _ = stdin.write_all(call_msg.as_bytes()).await;
            let _ = stdin.flush().await;
        }

        let tool_result = if let Some(stdout) = child.stdout.take() {
            let mut reader = BufReader::new(stdout);
            let mut found_result: Option<Value> = None;

            let _ = tokio::time::timeout(tokio::time::Duration::from_secs(30), async {
                loop {
                    let mut header_line = String::new();
                    match reader.read_line(&mut header_line).await {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }

                    let content_length = if header_line.starts_with("Content-Length:") {
                        header_line
                            .split(':')
                            .nth(1)
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    } else {
                        continue;
                    };

                    let mut empty_line = String::new();
                    match reader.read_line(&mut empty_line).await {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }

                    if let Some(len) = content_length {
                        let mut buf = vec![0u8; len];
                        if reader.read_exact(&mut buf).await.is_ok() {
                            let body = String::from_utf8_lossy(&buf);
                            if let Ok(resp) = serde_json::from_str::<Value>(&body) {
                                if resp.get("id").and_then(|v| v.as_i64()) == Some(3) {
                                    if let Some(content) = resp.pointer("/result/content") {
                                        found_result = Some(content.clone());
                                        break;
                                    }
                                    if let Some(error) = resp.get("error") {
                                        found_result = Some(error.clone());
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            })
            .await;

            match found_result {
                Some(Value::Array(arr)) => {
                    let texts: Vec<String> = arr
                        .iter()
                        .filter_map(|item| {
                            if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                                item.get("text").and_then(|v| v.as_str()).map(String::from)
                            } else {
                                None
                            }
                        })
                        .collect();
                    texts.join("\n")
                }
                Some(v) => v.to_string(),
                None => "No response from MCP tool".to_string(),
            }
        } else {
            "Failed to read MCP server output".to_string()
        };

        let _ = child.kill().await;
        Ok(tool_result)
    }
}
