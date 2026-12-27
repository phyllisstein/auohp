mod utils;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    fn alert(s: &str);
}

#[wasm_bindgen]
pub fn greet(msg: &str) {
    let msg = msg.to_uppercase();
    alert(&format!("Hello! {msg} affinities from Wasm!"));
}
