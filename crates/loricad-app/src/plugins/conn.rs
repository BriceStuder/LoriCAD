//! A plugin's `plugin.*` requests, answered on its connection's own thread:
//! none of them needs the UI thread, because a command's thread does the
//! asking and the drawing (see `call.rs`).

use std::sync::Arc;
use std::time::Duration;

use loricad_api::plugin_data_ops::{self as data_ops, DrawingGetArgs, DrawingSetArgs, FindArgs};
use loricad_api::plugin_ops::{
    self as ops, AddArgs, EditArgs, ExtGetArgs, ExtSetArgs, FinishArgs, FormArgs, NextCallArgs,
    PanelRemoveArgs, PanelSetArgs, PromptArgs, RegisterArgs, RibbonVisibleArgs, SayArgs,
    StatusRemoveArgs, StatusSetArgs, SubscribeArgs, ENTITIES_MAX, NEXT_CALL_WAIT_MAX_MS,
};
use loricad_api::{ApiError, ErrorCode, Request, Response};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::call_data::ExtChange;
use super::hub::Hub;
use super::port::{Next, Port, What};

fn arguments<T: DeserializeOwned>(request: &Request) -> Result<T, ApiError> {
    serde_json::from_value(request.arguments.clone()).map_err(|e| {
        ApiError::new(
            ErrorCode::InvalidArguments,
            format!("The arguments could not be read: {e}"),
        )
    })
}

/// Answer one `plugin.*` request from the plugin that owns `port`.
pub fn handle(port: &Arc<Port>, hub: &Hub, request: &Request) -> Response {
    match run(port, hub, request) {
        Ok(result) => Response::success(&request.request_id, result),
        Err(error) => Response::failure(&request.request_id, error),
    }
}

fn may_write(port: &Port) -> Result<(), ApiError> {
    if port.can_write {
        return Ok(());
    }
    Err(ApiError::new(
        ErrorCode::ScopeDenied,
        "This plugin did not ask to change drawings (permissions.write in plugin.toml).",
    ))
}

fn run(port: &Arc<Port>, hub: &Hub, request: &Request) -> Result<Value, ApiError> {
    match request.operation.as_str() {
        ops::REGISTER_COMMAND => {
            let args: RegisterArgs = arguments(request)?;
            let name = hub.register(port, &args.name, &args.label)?;
            Ok(json!({ "name": name }))
        }
        ops::NEXT_CALL => {
            let args: NextCallArgs = arguments(request)?;
            let wait = args.wait_ms.unwrap_or(NEXT_CALL_WAIT_MAX_MS);
            let wait = Duration::from_millis(wait.min(NEXT_CALL_WAIT_MAX_MS));
            Ok(match port.next(wait) {
                Some(Next::Call(call)) => {
                    json!({ "call": { "call_id": call.call_id, "command": call.command } })
                }
                Some(Next::Event(event)) => {
                    json!({ "call": null, "event": { "name": event.name, "data": event.data } })
                }
                None => json!({ "call": null }),
            })
        }
        ops::PANEL_SET => {
            let args: PanelSetArgs = arguments(request)?;
            hub.panel_set(port, args)?;
            Ok(json!({}))
        }
        ops::RIBBON_VISIBLE => {
            let args: RibbonVisibleArgs = arguments(request)?;
            hub.ribbon_visible(port, &args.tab, args.visible)?;
            Ok(json!({}))
        }
        ops::PANEL_SHOW => {
            let args: PanelRemoveArgs = arguments(request)?;
            hub.panel_show(port, &args.panel);
            Ok(json!({}))
        }
        ops::PANEL_REMOVE => {
            let args: PanelRemoveArgs = arguments(request)?;
            hub.panel_remove(port, &args.panel);
            Ok(json!({}))
        }
        ops::STATUS_SET => {
            let args: StatusSetArgs = arguments(request)?;
            hub.status_set(port, args)?;
            Ok(json!({}))
        }
        ops::STATUS_REMOVE => {
            let args: StatusRemoveArgs = arguments(request)?;
            hub.status_remove(port, &args.item);
            Ok(json!({}))
        }
        ops::SUBSCRIBE => {
            let args: SubscribeArgs = arguments(request)?;
            hub.subscribe(port, &args.events)?;
            Ok(json!({ "events": args.events }))
        }
        ops::PROMPT => {
            let args: PromptArgs = arguments(request)?;
            data_ops::kinds_of(&args.kinds)?;
            port.step(args.call_id, What::Prompt(args))
        }
        ops::ADD => {
            let args: AddArgs = arguments(request)?;
            may_write(port)?;
            if args.entities.len() > ENTITIES_MAX {
                return Err(ApiError::new(
                    ErrorCode::PayloadTooLarge,
                    format!("A command may add at most {ENTITIES_MAX} entities."),
                ));
            }
            port.step(args.call_id, What::Add(args.entities))
        }
        ops::EDIT => {
            let args: EditArgs = arguments(request)?;
            may_write(port)?;
            if args.operations.len() > ENTITIES_MAX {
                return Err(ApiError::new(
                    ErrorCode::PayloadTooLarge,
                    format!("A command may make at most {ENTITIES_MAX} edits."),
                ));
            }
            port.step(args.call_id, What::Edit(args.operations))
        }
        ops::EXT_GET => {
            let args: ExtGetArgs = arguments(request)?;
            let target = args.target()?;
            port.step(args.call_id, What::ExtGet(target))
        }
        ops::EXT_SET => {
            let args: ExtSetArgs = arguments(request)?;
            may_write(port)?;
            let target = args.target()?;
            data_ops::check_type(args.object_type.as_deref())?;
            if let Some(refs) = &args.refs {
                data_ops::check_refs(refs)?;
            }
            let change = ExtChange {
                value: args.value,
                object_type: args.object_type,
                refs: args.refs,
            };
            port.step(args.call_id, What::ExtSet(target, change))
        }
        data_ops::FIND => {
            let args: FindArgs = arguments(request)?;
            data_ops::check_type(args.object_type.as_deref())?;
            port.step(args.call_id, What::Find(args.object_type, args.offset))
        }
        data_ops::DRAWING_GET => {
            let args: DrawingGetArgs = arguments(request)?;
            port.step(args.call_id, What::DrawingGet)
        }
        data_ops::DRAWING_SET => {
            let args: DrawingSetArgs = arguments(request)?;
            may_write(port)?;
            port.step(args.call_id, What::DrawingSet(args.value))
        }
        ops::FORM => {
            let args: FormArgs = arguments(request)?;
            let args = super::form::check(args)?;
            port.step(args.call_id, What::Form(args))
        }
        ops::SAY => {
            let args: SayArgs = arguments(request)?;
            port.step(args.call_id, What::Say(args.text))
        }
        ops::FINISH => {
            let args: FinishArgs = arguments(request)?;
            port.step(args.call_id, What::Finish(args.error))
        }
        _ => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "Unknown plugin operation.",
        )),
    }
}
