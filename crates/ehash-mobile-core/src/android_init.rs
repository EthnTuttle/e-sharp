use std::path::PathBuf;
use std::sync::OnceLock;

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// Get or initialize the shared Tokio runtime.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to create Tokio runtime")
    })
}

/// Return the data directory for persistent Iroh state.
///
/// On Android this is set via `EHASH_DATA_DIR` (pointing to `context.filesDir`).
/// On other platforms it falls back to `$HOME/.ehash-iroh` or `/tmp/.ehash-iroh`.
pub(crate) fn data_dir() -> PathBuf {
    std::env::var("EHASH_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".ehash-iroh")
        })
}

// --- Android-specific JNI initialization ---

#[cfg(target_os = "android")]
mod jni_init {
    use jni::sys::{jint, JavaVM, JNI_VERSION_1_6};
    use jni::JNIEnv;
    use jni::objects::{JClass, JObject};
    use std::ffi::c_void;

    /// Called by the JVM when `System.loadLibrary("ehash_mobile_core")` is invoked.
    #[no_mangle]
    pub unsafe extern "system" fn JNI_OnLoad(_vm: *mut JavaVM, _reserved: *mut c_void) -> jint {
        super::runtime();
        JNI_VERSION_1_6
    }

    /// JNI function called from Kotlin to pass the Application context.
    /// Creates a global ref (leaked for app lifetime) so ndk-context can use it later.
    #[no_mangle]
    pub unsafe extern "system" fn Java_com_pioneerhash_ehash_core_NativeInit_nativeInitContext(
        mut env: JNIEnv,
        _class: JClass,
        context: JObject,
    ) {
        let vm = env.get_java_vm().expect("Failed to get JavaVM");
        let vm_ptr = vm.get_java_vm_pointer() as *mut c_void;

        let global_context = env.new_global_ref(context)
            .expect("Failed to create global ref for context");
        let context_ptr = global_context.as_raw() as *mut c_void;

        // Leak the global ref — it must live for the entire process lifetime
        std::mem::forget(global_context);

        ndk_context::initialize_android_context(vm_ptr, context_ptr);
    }
}
