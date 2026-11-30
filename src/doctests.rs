//! Compile-time checks that run as doc tests (`cargo test`), with no X-Plane needed.
//!
//! Only compiled when rustdoc collects doc tests (`cfg(doctest)`), so none of this is part of the
//! library or its documentation.

/// Handle types whose `Drop` frees something must not be `Clone`.
///
/// Each of these `Drop` impls unloads, destroys, unregisters or frees a resource. A derived
/// `Clone` copies the raw handle, so every copy would free the same resource again when dropped
/// (a double unload, double destroy or double free).
///
/// Each `compile_fail` test below passes only while its type is *not* `Clone`. The first test is
/// the control: the same check compiles for a type that is `Clone`, so the others fail for the
/// right reason and not because of a typo in a path.
///
/// ```
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_scenery::ProbeType>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_scenery::ObjectRef>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_scenery::ProbeRef>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_instance::Instance>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRef>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefInt>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefFloat>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefDouble>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefIntArray>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefFloatArray>();
/// ```
///
/// ```compile_fail
/// fn assert_clone<T: Clone>() {}
/// assert_clone::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefByteArray>();
/// ```
pub struct DropTypesAreNotClone;

/// X-Plane handle types must not be `Send`.
///
/// X-Plane may only be called on its main thread, and these handles call it (and their closures
/// may hold `Rc`s). Without `Send`, the compiler stops them reaching another thread. The plugin
/// struct doesn't need them to be `Send`: `#[xplm_plugin]` keeps it in a thread-local on the main
/// thread.
///
/// Each `compile_fail` test passes only while its type is *not* `Send`. The first test is the
/// control: the same check compiles for a type that is `Send`.
///
/// ```
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_scenery::ProbeType>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_processing::FlightLoop>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_instance::Instance>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_scenery::ObjectRef>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_menus::Menu>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_utilities::Command>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_utilities::CommandHandler>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_camera::CameraControlHandle>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefInt>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefFloat>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefDouble>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefIntArray>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefFloatArray>();
/// ```
///
/// ```compile_fail
/// fn assert_send<T: Send>() {}
/// assert_send::<xplm_oxide::wrappers::xplmwrap_data_access::DataRefByteArray>();
/// ```
pub struct HandleTypesAreNotSend;
