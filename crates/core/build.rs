// Compiles the telemetry .proto files (from the SDK, copied in ../../proto) into a descriptor set,
// so frames can be turned into JSON with their proto field and enum names.
use prost::Message;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../proto");
    let files = ["sc/game/telemetry/v1/api.proto", "sc/game/telemetry/v1/types.proto"];
    for f in &files {
        println!("cargo:rerun-if-changed={}", root.join(f).display());
    }
    let set = protox::compile(files, [&root]).expect("telemetry protos compile");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("telemetry.fds");
    std::fs::write(out, set.encode_to_vec()).unwrap();
}
