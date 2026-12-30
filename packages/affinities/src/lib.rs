mod utils;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    fn alert(s: &str);
}

#[wasm_bindgen]
pub fn greet(msg: &str, affinity_count: usize) {
    let msg = msg.to_ascii_uppercase();
    alert(&format!(
        "Hello! {msg} {affinity_count} affinities, elected from Wasm!"
    ));
}
