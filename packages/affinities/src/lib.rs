mod utils;

use gloo_utils::format::JsValueSerdeExt;
use serde::Serialize;
use serde_json::to_string;
use wasm_bindgen::JsError;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

#[derive(Serialize, Debug)]
pub struct SearchQuery {
    query: String,
    limit: usize,
}

#[wasm_bindgen]
pub fn greet(msg: &str, affinity_count: usize) {
    let msg = msg.to_ascii_uppercase();
    let window = web_sys::window().unwrap();
    window
        .alert_with_message(&format!(
            "Hello! {msg} {affinity_count} affinities, elected from Wasm!"
        ))
        .unwrap();
}

#[wasm_bindgen]
pub async fn search(query: &str) -> Result<JsValue, JsError> {
    utils::create_execution_context();

    let opts = RequestInit::new();

    let body = SearchQuery {
        query: query.to_string(),
        limit: 10,
    };
    let body = to_string(&body).map_err(|_| JsError::new("failed to serialize body"))?;
    opts.set_body(JsValue::from(&body).as_ref());

    let headers = Headers::new().map_err(|_| JsError::new("failed to new up headers"))?;
    headers
        .set("Content-Type", "application/json")
        .map_err(|_| JsError::new("failed to set content type"))?;
    opts.set_headers(&headers);

    opts.set_method("POST");
    opts.set_mode(RequestMode::Cors);

    let url = format!("http://localhost:6060/rpc/search");
    let request = Request::new_with_str_and_init(&url, &opts)
        .map_err(|_| JsError::new("failed to new up request"))?;

    let window = web_sys::window().unwrap();
    let resp_value = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|_| JsError::new("failed to fetch"))?;

    assert!(resp_value.is_instance_of::<Response>());
    let resp: Response = resp_value
        .dyn_into()
        .map_err(|_| JsError::new("failed to cast to Response"))?;

    let json = resp
        .json()
        .map_err(|_| JsError::new("failed to get json"))?;
    let json = JsFuture::from(json)
        .await
        .map_err(|_| JsError::new("failed to parse json"))?;

    Ok(json)
}
