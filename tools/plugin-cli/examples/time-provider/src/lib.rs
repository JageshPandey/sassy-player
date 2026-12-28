//! Pure computation. The host supplies only the validated tool input and language.
use sassy_plugin_sdk::{
    PlaybackContext, ToolResult, ViewEvent, ViewRequest, ViewResponse, export_plugin, export_view,
};
use serde_json::json;

fn invoke(index: u32, _: PlaybackContext) -> Option<u32> {
    (index == 0).then_some(0)
}

fn render(request: ViewRequest) -> ViewResponse {
    let mut view = ViewResponse::default();
    if let ViewEvent::Tool { request: call } = request.event {
        view.result = Some(
            if call.tool == "format"
                && let Some(ms) = call.input["milliseconds"].as_u64()
            {
                let seconds = ms / 1000;
                let time = format!("{:02}:{:02}", seconds / 60, seconds % 60);
                ToolResult::Succeeded {
                    output: json!({ "time": time }),
                }
            } else {
                ToolResult::Failed {
                    message: "Expected a nonnegative integer.".into(),
                }
            },
        );
    } else {
        view.label("Open Time conversion, enter milliseconds and click Convert.");
    }
    view
}
export_plugin!(invoke);
export_view!(render);

#[test]
fn example_returns_the_declared_result_without_host_actions() {
    let result = render(ViewRequest {
        event: ViewEvent::Tool {
            request: sassy_plugin_sdk::ToolRequest {
                tool: "format".into(),
                input: json!({"milliseconds": 83000}),
            },
        },
        ..Default::default()
    });
    assert_eq!(
        result.result,
        Some(ToolResult::Succeeded {
            output: json!({"time":"01:23"})
        })
    );
    assert!(result.command.is_none() && result.save.is_none());
}
