# xplm-oxide-macro

The `#[xplm_plugin]` attribute macro for [xplm-oxide](https://crates.io/crates/xplm-oxide), safe Rust wrappers for the X-Plane 12 plugin SDK.

**Don't depend on this crate directly.** `xplm-oxide` re-exports the macro (it's in `xplm_oxide::prelude`), and the code the macro generates uses `xplm-oxide`'s types.

```rust
use xplm_oxide::prelude::*;

#[xplm_plugin(
    name = "My Plugin",
    signature = "com.example.my_plugin",
    description = "Says hello"
)]
#[derive(Default)]
struct MyPlugin;

impl Plugin for MyPlugin {
    fn plugin_start(&mut self) {
        log!("my_plugin: started\n");
    }
    fn plugin_stop(&mut self) {}
    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
```

The macro turns the struct into an X-Plane plugin: it stores the plugin, and generates the five entry points X-Plane calls (`XPluginStart`, `XPluginStop`, `XPluginEnable`, `XPluginDisable` and `XPluginReceiveMessage`). The strings are checked at compile time: the signature must be reverse-DNS, none may contain a NUL, each fits in 255 bytes, and the name isn't empty.

See the [xplm-oxide README](https://github.com/inner-marker/xplm-oxide#readme) and its [API documentation](https://docs.rs/xplm-oxide) for how to write a plugin.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
