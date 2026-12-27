fn main() {
    connectrpc_build::Config::new()
        .files(&[
            "../../proto/dev/getinkling/v1/library.proto",
            "../../proto/dev/getinkling/v1/capture.proto",
            "../../proto/dev/getinkling/v1/agent.proto",
            "../../proto/dev/getinkling/v1/signal.proto",
        ])
        .includes(&["../../proto"])
        .include_file("_connectrpc.rs")
        .emit_descriptor_set("inkling_v1.binpb")
        .compile()
        .expect("compile dev.getinkling.v1 protos");
}
