// bindgen IN.wasm OUTDIR: makes ninedarter.js and ninedarter_bg.wasm. The version has to be the one of wasm-bindgen in ../Cargo.lock.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut b = wasm_bindgen_cli_support::Bindgen::new();
    b.input_path(&a[1]).typescript(false).remove_name_section(true).remove_producers_section(true);
    if let Err(e) = b.web(true).and_then(|b| b.generate(&a[2])) { eprintln!("{e:?}"); std::process::exit(1) }
}
