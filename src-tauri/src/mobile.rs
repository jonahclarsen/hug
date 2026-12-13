use jni::{
    EnvUnowned, JavaVM,
    errors::ThrowRuntimeExAndDefault,
    jni_sig,
    objects::{Global, JClass, JString, JValue},
    strings::JNIString,
};
use std::sync::OnceLock;

static BRIDGE: OnceLock<Global<JClass<'static>>> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_jonahclarsen_hug_HugBridge_initialize<'local>(
    mut env: EnvUnowned<'local>,
    class: JClass<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let _ = BRIDGE.set(env.new_global_ref(class)?);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

pub fn call(action: &str, data: &str) -> Result<String, String> {
    let class = BRIDGE.get().ok_or("Android is still starting.")?;
    let vm = JavaVM::singleton().map_err(|e| e.to_string())?;
    vm.attach_current_thread(|env| -> jni::errors::Result<String> {
        let action = env.new_string(action)?;
        let data = env.new_string(data)?;
        let value = env
            .call_static_method(
                class,
                JNIString::from("action"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&action), JValue::Object(&data)],
            )?
            .l()?;
        env.cast_local::<JString>(value)?.try_to_string(env)
    })
    .map_err(|_| "Android could not complete the request.".into())
}
